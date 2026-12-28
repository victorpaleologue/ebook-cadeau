//! Partner API (`docs/api.md` §4): signed requests, idempotency keys, gifts, cover, card
//! rendering, print orders, cancellation, suspension, reissue and fulfilment. Every gift
//! is a partner's — a store, or a shelf service hosting files for their rights holders.
//!
//! # Authentication (§4.1)
//!
//! The signature is `ebc-partner`'s ([`Purpose::PartnerRequest`]), checked over the
//! request **as received** (method, original path and query, raw body) and for this
//! service's own host. The registry decides whether the partner signs with the shared
//! secret or with its Ed25519 key. The timestamp must be within 300 s of the server clock.
//! An unknown partner gets the same `401 bad_signature` as a wrong signature.
//!
//! Partner ids are not secret, so nothing expensive happens before the sender is known.
//! `X-EBC-Content-SHA256` announces the hash of the body, which the signature covers: the
//! signature is checked **before a byte of the body is read**, and the body against the
//! announced hash afterwards. Strangers therefore hold no memory of the service. Failed
//! authentications are budgeted per client network (`EBC_RATE_PARTNER_FAIL_PER_10MIN`):
//! beyond, they get `429`; a genuine request is answered whatever its neighbours do.
//! Genuine requests are limited per partner (`requests_per_minute`).
//!
//! # Replays
//!
//! Every request carries a nonce, good for one request. The nonce of a verified `POST` or
//! `PUT` is kept in the database until its timestamp has left the window: the very same
//! request again is answered with the response it got the first time — success or error —
//! and never acts twice; the same nonce with anything else is `401 replayed`. The
//! `Idempotency-Key` is an *additional* key that lets a partner retry with a fresh
//! signature. The nonces of `GET` and `HEAD` requests are kept in memory, for each partner
//! apart; a repeated one is `401 replayed`.

use std::future::Future;
use std::net::SocketAddr;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ebc_model::{Delivery, GiftCode, GiftStatus};
use ebc_partner::{Evidence, ProtocolError, Purpose, Received};
use serde::Deserialize;

use super::{
    MAX_JSON_BYTES, ReadBody, client_of, code_members, header_text, json, parse_json, read_body,
    status_json,
};
use crate::audit::AuditEvent;
use crate::card::{CardFormat, CardProfile, CardRenderError, CardRequest};
use crate::codes;
use crate::config::Partner;
use crate::error::ApiError;
use crate::names::{ascii_file_name, content_disposition};
use crate::rate::Verdict;
use crate::service::{CodeLookup, GiftRequest, quota};
use crate::state::AppState;
use crate::store::{BlobRef, BlockRecord, GiftRecord, IdempotencyRecord, IdempotentOutcome};

/// An authenticated partner request.
pub(super) struct Authed {
    pub(super) partner: Partner,
    pub(super) parts: Parts,
    pub(super) body: Bytes,
    /// SHA-256 of the body, hexadecimal.
    body_sha256: String,
    /// The verified request, for the log: who asked for what, with the signature.
    pub(super) evidence: Evidence,
    /// Keeps the body's share of the in-flight body budget until the request ends.
    _read: ReadBody,
}

fn refused(error: ProtocolError) -> ApiError {
    let message = match error {
        ProtocolError::Malformed => {
            "X-EBC-Partner, -Key, -Timestamp, -Nonce and -Signature are required (docs/api.md §4.1)"
        }
        ProtocolError::Stale => "X-EBC-Timestamp must be within 300 s of the server clock",
        ProtocolError::Replayed => "this nonce was already used: sign again with a new one",
        ProtocolError::WrongAlgorithm => {
            "this partner signs its requests with its registered Ed25519 key"
        }
        _ => "the request signature is wrong",
    };
    ApiError::unauthorized(error.code(), message)
}

/// Verifies the signature, then reads the body (at most `limit` bytes) and checks that it is
/// the one that was signed. Failures count against the client's partner budget.
pub(super) async fn authenticate(
    state: &AppState,
    request: Request,
    limit: usize,
) -> Result<Authed, ApiError> {
    let (parts, body) = request.into_parts();
    let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|info| info.0.ip());
    super::warn_about_proxy(state, &parts.headers, peer);
    let client = client_of(state, &parts.headers, peer);
    let now = state.now();
    let window = state.config.partner_clock_skew_secs;
    let verified = (|| {
        let received = Received::from_lookup(|name| header_text(&parts.headers, name))?;
        let partner = state.config.partner(&received.partner).ok_or(ProtocolError::UnknownKey)?;
        received.check_time(now, window)?;
        let sha256 = received.content_sha256.as_deref().ok_or(ProtocolError::Malformed)?;
        let path_and_query =
            parts.uri.path_and_query().map_or_else(|| parts.uri.path(), |pq| pq.as_str());
        let evidence = partner.request_verifier().verify(
            &received,
            Purpose::PartnerRequest,
            &state.config.audience(),
            parts.method.as_str(),
            path_and_query,
            sha256,
        )?;
        Ok((partner.clone(), evidence))
    })();
    let (partner, evidence) = verified.map_err(|error: ProtocolError| {
        if let Verdict::Blocked { retry_after_secs, .. } = state.partner_limiter.check(&client, now)
        {
            return ApiError::too_many(
                "too many failed partner authentications from this network",
                retry_after_secs,
            );
        }
        let _ = state.partner_limiter.record_failure(&client, now);
        refused(error)
    })?;
    state
        .pace
        .admit(&format!("partner:{}", partner.id), partner.policy.requests_per_minute, 60, now)
        .map_err(|seconds| {
            let mut error = quota("requests_per_minute");
            error.retry_after = Some(seconds);
            error
        })?;
    if matches!(parts.method, Method::GET | Method::HEAD) {
        let until = evidence.timestamp.saturating_add(window).saturating_add(1);
        if !use_nonce(state, &partner.id, &evidence.nonce, now, until) {
            let full = state.nonces.get(&partner.id).is_some_and(|nonces| nonces.is_full(now));
            return Err(if full {
                quota("requests_per_minute")
            } else {
                refused(ProtocolError::Replayed)
            });
        }
    }
    let read = read_body(state, &parts.headers, body, limit, &partner.id, &evidence.body_sha256)
        .await
        .inspect_err(|error| {
            // Somebody else's headers in front of another body, or none at all.
            if matches!(error.status, StatusCode::UNAUTHORIZED | StatusCode::REQUEST_TIMEOUT) {
                let _ = state.partner_limiter.record_failure(&client, now);
            }
        })?;
    let body_sha256 = evidence.body_sha256.clone();
    Ok(Authed { partner, body: read.bytes.clone(), body_sha256, evidence, parts, _read: read })
}

/// Uses a nonce of `partner` once, in memory. `false`: it was used, or there is no room.
fn use_nonce(state: &AppState, partner: &str, nonce: &str, now: i64, until: i64) -> bool {
    state.nonces.get(partner).is_some_and(|nonces| nonces.use_once(nonce, now, until))
}

/// Notes in the log that a partner read something that opens a gift: its code or its card.
/// After a leak of the partner's secret, this tells which codes went with it.
fn log_reading(
    state: &AppState,
    event: &str,
    gift: &GiftRecord,
    evidence: &Evidence,
) -> Result<(), ApiError> {
    let now = state.now();
    state.db.update(|db| {
        db.log(AuditEvent {
            request: Some(evidence.clone()),
            ..AuditEvent::of_gift(event, now, gift)
        });
    })?;
    Ok(())
}

/// What an idempotent handler produced.
pub(super) struct Outcome {
    status: StatusCode,
    body: serde_json::Value,
    /// Set when the body carries the gift's code: `(gift id, is a reissue)`. The body is
    /// then rebuilt on replay instead of being stored.
    code_of: Option<(String, bool)>,
}

impl Outcome {
    pub(super) fn ok(body: serde_json::Value) -> Self {
        Self::with(StatusCode::OK, body)
    }

    pub(super) fn with(status: StatusCode, body: serde_json::Value) -> Self {
        Self { status, body, code_of: None }
    }
}

/// Removes idempotency keys from the in-flight set when the request ends.
struct InFlight<'a>(&'a AppState, Vec<String>);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        let mut in_flight =
            self.0.in_flight.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for key in &self.1 {
            in_flight.remove(key);
        }
    }
}

/// The body of a creation (`reissue == false`) or reissue answer for `gift`.
fn code_body(state: &AppState, gift: &GiftRecord, reissue: bool) -> Option<serde_json::Value> {
    let code = state.derived_code(gift)?;
    let mut members = code_members(state, &code);
    if !reissue {
        members.insert("id".to_owned(), gift.id.clone().into());
        members.insert("status".to_owned(), gift.status_at(state.now()).as_str().into());
    }
    Some(serde_json::Value::Object(members))
}

/// Runs `work` at most once per nonce and per idempotency key (§4.1).
///
/// * The same request again — nonce and signature — gets the first answer, whatever it
///   was, until the timestamp leaves the window. The same nonce with another signature is
///   refused.
/// * The `Idempotency-Key`, when present, is an additional key: a request signed anew
///   with the same key and body gets the first *successful* answer, with a different
///   body `409 idempotency_conflict`. Failed requests are not remembered under it, so
///   they can be retried (signed again) once the cause is fixed.
pub(super) async fn idempotent<Fut>(
    state: &AppState,
    authed: &Authed,
    work: impl FnOnce() -> Fut,
) -> Response
where
    Fut: Future<Output = Result<Outcome, ApiError>>,
{
    let headers = &authed.parts.headers;
    let named = match header_text(headers, "idempotency-key") {
        Some(key) if key.len() <= 255 => Some(key),
        Some(_) => {
            return ApiError::bad_request(
                "invalid_idempotency_key",
                "Idempotency-Key: at most 255 characters",
            )
            .into_response();
        }
        None => None,
    };
    let scope =
        format!("{}\n{}\n{}", authed.partner.id, authed.parts.method, authed.parts.uri.path());
    let nonce_key = format!("{}\nnonce:{}", authed.partner.id, authed.evidence.nonce);
    let named_key = named.map(|key| format!("{scope}\nkey:{key}"));
    let body_sha256 = authed.body_sha256.clone();
    let now = state.now();
    let ttl = state.config.idempotency_ttl_secs;

    let replay = |record: &IdempotencyRecord| -> Response {
        if record.body_sha256 != body_sha256 {
            return ApiError::conflict(
                "idempotency_conflict",
                "this Idempotency-Key was used with a different body",
            )
            .into_response();
        }
        let (status, body) = match &record.outcome {
            IdempotentOutcome::Response { status, body } => (*status, body.clone()),
            IdempotentOutcome::GiftCode { status, gift_id, reissue } => {
                let found = state.gift(gift_id).and_then(|gift| {
                    let body = code_body(state, &gift, *reissue)?;
                    Some((gift, body))
                });
                match found {
                    Some((gift, body)) => {
                        // The code goes out once more.
                        let logged = log_reading(state, "gift.code_read", &gift, &authed.evidence);
                        if let Err(error) = logged {
                            return error.into_response();
                        }
                        (*status, body.to_string())
                    }
                    None => {
                        return ApiError::conflict(
                            "idempotency_conflict",
                            "the gift of the original request no longer exists",
                        )
                        .into_response();
                    }
                }
            }
        };
        let mut response =
            (StatusCode::from_u16(status).unwrap_or(StatusCode::OK), body).into_response();
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
        response.headers_mut().insert("idempotent-replayed", HeaderValue::from_static("true"));
        response
    };
    let remembered = || {
        let live = |key: &str| {
            state
                .db
                .view(|db| db.idempotency.get(key).cloned())
                .filter(|record| record.is_live(now, ttl))
        };
        live(&nonce_key).or_else(|| named_key.as_deref().and_then(live))
    };

    let signature = authed.evidence.signature.as_str();
    let misused = |record: &IdempotencyRecord| {
        record.signature.as_deref().is_some_and(|first| first != signature)
    };
    let answer = |record: &IdempotencyRecord| {
        if misused(record) {
            refused(ProtocolError::Replayed).into_response()
        } else {
            replay(record)
        }
    };
    // Nonces that could not be written to the database are remembered in memory.
    let forgotten = |nonces: &ebc_partner::NonceCache| nonces.contains(&authed.evidence.nonce, now);
    if state.nonces.get(&authed.partner.id).is_some_and(forgotten) {
        return refused(ProtocolError::Replayed).into_response();
    }
    if let Some(record) = remembered() {
        return answer(&record);
    }
    let keys: Vec<String> = std::iter::once(nonce_key.clone()).chain(named_key.clone()).collect();
    {
        let mut in_flight =
            state.in_flight.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if keys.iter().any(|key| in_flight.contains(key)) {
            return ApiError::conflict(
                "idempotency_in_progress",
                "a request with this signature or Idempotency-Key is being processed",
            )
            .into_response();
        }
        in_flight.extend(keys.iter().cloned());
    }
    let _guard = InFlight(state, keys);
    // A request with the same key may have finished between the two checks.
    if let Some(record) = remembered() {
        return answer(&record);
    }

    let result = work().await;
    let stored = match &result {
        Ok(Outcome { status, code_of: Some((gift_id, reissue)), .. }) => {
            IdempotentOutcome::GiftCode {
                status: status.as_u16(),
                gift_id: gift_id.clone(),
                reissue: *reissue,
            }
        }
        Ok(Outcome { status, body, code_of: None }) => {
            IdempotentOutcome::Response { status: status.as_u16(), body: body.to_string() }
        }
        Err(error) => IdempotentOutcome::Response {
            status: error.status.as_u16(),
            body: error.body().to_string(),
        },
    };
    // The signature is spent until its timestamp can no longer pass the window check.
    let skew = state.config.partner_clock_skew_secs.max(0);
    let nonce_until = now.saturating_add(skew.saturating_mul(2)).saturating_add(1);
    let record = |signature: Option<&str>, expires_at| IdempotencyRecord {
        body_sha256: body_sha256.clone(),
        signature: signature.map(str::to_owned),
        created_at: now,
        outcome: stored.clone(),
        expires_at,
    };
    let remember_named = result.is_ok();
    let saved = state.db.update(|db| {
        db.idempotency.insert(nonce_key.clone(), record(Some(signature), Some(nonce_until)));
        if let (true, Some(key)) = (remember_named, &named_key) {
            db.idempotency.insert(key.clone(), record(None, None));
        }
    });
    if let Err(error) = saved {
        // The request is not answered again, but it is refused, until the window is over.
        let _ = use_nonce(state, &authed.partner.id, &authed.evidence.nonce, now, nonce_until);
        tracing::error!(%error, "could not persist an idempotency record");
    }
    match result {
        Ok(outcome) => json(outcome.status, &outcome.body),
        Err(error) => error.into_response(),
    }
}

/// The gift `id` if it belongs to `partner`; `404` otherwise (other partners' gifts are
/// indistinguishable from missing ones).
pub(super) fn own_gift(
    state: &AppState,
    partner: &Partner,
    id: &str,
) -> Result<GiftRecord, ApiError> {
    state
        .gift(id)
        .filter(|gift| gift.partner.as_deref() == Some(partner.id.as_str()))
        .ok_or_else(|| ApiError::not_found("no such gift"))
}

/// `POST /api/partner/v1/gifts`.
pub(crate) async fn create(State(state): State<AppState>, request: Request) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let request = GiftRequest::parse(&authed.body)?;
        let created = state.create_gift(request, &authed.partner, &authed.evidence)?;
        let mut members = code_members(&state, &created.code);
        members.insert("id".to_owned(), created.record.id.clone().into());
        members.insert("status".to_owned(), "created".into());
        Ok(Outcome {
            status: StatusCode::CREATED,
            body: serde_json::Value::Object(members),
            code_of: Some((created.record.id, false)),
        })
    })
    .await
}

/// `GET /api/partner/v1/gifts/{id}`.
pub(crate) async fn status(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let gift = own_gift(&state, &authed.partner, &id)?;
    Ok(json(StatusCode::OK, &status_json(&state, &gift)))
}

/// Query of the cover upload.
#[derive(Debug, Deserialize)]
struct CoverQuery {
    #[serde(default)]
    cover_rights: Option<String>,
    #[serde(default)]
    cover_credit: Option<String>,
}

/// `PUT /api/partner/v1/gifts/{id}/cover[?cover_rights=…&cover_credit=…]`: the cover image
/// the partner may print, with the credit of its author. The optional `cover_rights` (part
/// of the signed path) declares the rights basis under which it may be printed; without it the basis declared at creation — or
/// `none` — stays, and a cover without a basis is never printed.
pub(crate) async fn put_cover(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, state.config.max_cover_bytes).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    // Through the nonce store too: a captured cover upload cannot be replayed later to
    // put back a cover the partner has replaced since.
    idempotent(&state, &authed, || async {
        let gift = own_gift(&state, &authed.partner, &id)?;
        if gift.status == GiftStatus::Cancelled {
            return Err(ApiError::conflict("gift_cancelled", "the gift is cancelled"));
        }
        let Query(query) = Query::<CoverQuery>::try_from_uri(&authed.parts.uri)
            .map_err(|e| ApiError::bad_request("invalid_parameter", e.to_string()))?;
        let declared = crate::service::parse_cover_rights(query.cover_rights.as_deref())?;
        let credit = crate::service::parse_cover_credit(query.cover_credit.as_deref())?;
        let media_type = crate::card::sniff_image(&authed.body).ok_or_else(|| {
            ApiError::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                "the cover must be a JPEG, PNG or WebP image",
            )
        })?;
        let blob = BlobRef {
            sha256: authed.body_sha256.clone(),
            size_bytes: authed.body.len() as u64,
            media_type: media_type.to_owned(),
        };
        let receipt = serde_json::json!({
            "sha256": blob.sha256, "size_bytes": blob.size_bytes, "media_type": blob.media_type,
            "cover_rights": declared.unwrap_or(gift.cover_rights).as_str(),
            "cover_credit": credit.as_ref().or(gift.cover_credit.as_ref()),
        });
        state.attach_blob(&id, blob, authed.body.clone(), true, (declared, credit)).await?;
        Ok(Outcome::ok(receipt))
    })
    .await
}

/// `PUT /api/partner/v1/gifts/{id}/card.pdf`: a card PDF the partner composed itself
/// (e.g. in the card designer), kept for a print order.
pub(crate) async fn put_card_pdf(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, state.config.max_card_pdf_bytes).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let gift = own_gift(&state, &authed.partner, &id)?;
        if gift.status_at(state.now()).is_gone() {
            return Err(ApiError::conflict("gift_gone", "the gift is cancelled or expired"));
        }
        if !authed.body.starts_with(b"%PDF-") {
            return Err(ApiError::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                "the body must be a PDF",
            ));
        }
        let blob = BlobRef {
            sha256: authed.body_sha256.clone(),
            size_bytes: authed.body.len() as u64,
            media_type: "application/pdf".to_owned(),
        };
        let receipt = serde_json::json!({ "sha256": blob.sha256, "size_bytes": blob.size_bytes });
        state.attach_blob(&id, blob, authed.body.clone(), false, (None, None)).await?;
        Ok(Outcome::ok(receipt))
    })
    .await
}

/// `POST /api/partner/v1/gifts/{id}/print-orders`: the uploaded card to the print
/// provider ([`super::print::place_print_order`]).
pub(crate) async fn print_order(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let gift = own_gift(&state, &authed.partner, &id)?;
        let receipt =
            super::print::place_print_order(&state, &authed.partner, &gift, &authed.body).await?;
        Ok(Outcome { status: StatusCode::CREATED, body: receipt, code_of: None })
    })
    .await
}

/// Response header of `card.pdf` listing the composer's warning codes.
pub(crate) const CARD_WARNINGS_HEADER: &str = "x-ebc-card-warnings";

/// Query of `card.pdf`.
#[derive(Debug, Deserialize)]
struct CardQuery {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    profile: Option<String>,
}

/// `GET /api/partner/v1/gifts/{id}/card.pdf?format=…&profile=…`: the print-ready card,
/// through the [`CardRenderer`](crate::card::CardRenderer) (the card composer with the
/// cargo feature `card`; `501` without a renderer).
pub(crate) async fn card_pdf(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let gift = own_gift(&state, &authed.partner, &id)?;
    let Query(query) = Query::<CardQuery>::try_from_uri(&authed.parts.uri)
        .map_err(|e| ApiError::bad_request("invalid_parameter", e.to_string()))?;
    let format =
        CardFormat::parse(query.format.as_deref().unwrap_or("poche")).ok_or_else(|| {
            ApiError::bad_request("invalid_parameter", "format must be poche, a6, digest or a5")
        })?;
    let profile =
        CardProfile::parse(query.profile.as_deref().unwrap_or("pro")).ok_or_else(|| {
            ApiError::bad_request(
                "invalid_parameter",
                "profile must be pro, home-a4 or home-letter",
            )
        })?;
    if gift.status == GiftStatus::Cancelled {
        return Err(ApiError::conflict("gift_cancelled", "the gift is cancelled"));
    }
    let code = state.derived_code(&gift).ok_or_else(|| {
        ApiError::conflict(
            "code_unavailable",
            "the code of this gift cannot be reproduced; reissue it",
        )
    })?;
    let cover = match &gift.cover {
        Some(cover) => state
            .read_blob(&cover.sha256)
            .await?
            .map(|bytes| (bytes.to_vec(), cover.media_type.clone())),
        None => None,
    };
    log_reading(&state, "gift.card_read", &gift, &authed.evidence)?;
    let card = CardRequest {
        gift_id: gift.id.clone(),
        book: gift.book.clone(),
        giver_name: gift.giver_name.clone(),
        recipient_name: gift.recipient_name.clone(),
        message: gift.message.clone(),
        locale: gift.locale,
        code,
        public_url: state.config.public_url.clone(),
        claim_url: ebc_model::claim_url(&state.config.public_url, &code),
        claim_url_qr: ebc_model::claim_url_qr(&state.config.public_url, &code),
        delivery_type: gift.delivery.type_name(),
        store_name: (!matches!(gift.delivery, Delivery::PartnerFile { .. }))
            .then(|| authed.partner.display_name().to_owned()),
        cover,
        cover_rights: gift.cover_rights,
        cover_credit: gift.cover_credit.clone(),
        expires_unix: gift.expires_at,
        format,
        profile,
        created_unix: gift.created_at,
    };
    let renderer = std::sync::Arc::clone(&state.card_renderer);
    let rendered = tokio::task::spawn_blocking(move || renderer.render_with_warnings(&card))
        .await
        .map_err(ApiError::internal)?;
    let rendered = rendered.map_err(|error| match error {
        CardRenderError::NotImplemented => {
            ApiError::new(StatusCode::NOT_IMPLEMENTED, "not_implemented", error.to_string())
        }
        CardRenderError::Unprocessable(_) => {
            ApiError::unprocessable("card_unprocessable", error.to_string())
        }
        CardRenderError::RightsRefused(_) => {
            ApiError::unprocessable("cover_rights_refused", error.to_string())
        }
        other => ApiError::internal(other),
    })?;
    let file_name = ascii_file_name(&format!("carte {}", gift.book.title), "pdf");
    let mut response = (StatusCode::OK, rendered.pdf).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    if let Ok(value) = HeaderValue::from_str(&content_disposition(&file_name, None)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    // The composer's warnings as stable codes, comma-separated (`docs/api.md` §4.2).
    // Only plain `snake_case` codes are sent; anything else a renderer reports is left out.
    let codes: Vec<&str> = rendered
        .warnings
        .iter()
        .map(String::as_str)
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 64
                && code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
        .take(32)
        .collect();
    if !codes.is_empty()
        && let Ok(value) = HeaderValue::from_str(&codes.join(", "))
    {
        headers.insert(HeaderName::from_static(CARD_WARNINGS_HEADER), value);
    }
    Ok(response)
}

/// `POST /api/partner/v1/gifts/{id}/cancel`: voids the code (refund path).
pub(crate) async fn cancel(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        own_gift(&state, &authed.partner, &id)?;
        let gift = state.cancel_gift(&id, &authed.evidence)?;
        Ok(Outcome::ok(status_json(&state, &gift)))
    })
    .await
}

/// `POST /api/partner/v1/gifts/{id}/reissue`: a new code; the previous one answers `410`.
pub(crate) async fn reissue(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        own_gift(&state, &authed.partner, &id)?;
        let (gift, code) = state.reissue_gift(&id, &authed.evidence)?;
        Ok(Outcome {
            status: StatusCode::OK,
            body: serde_json::Value::Object(code_members(&state, &code)),
            code_of: Some((gift.id, true)),
        })
    })
    .await
}

/// Body of the fulfilment confirmation.
#[derive(Debug, Deserialize)]
struct FulfilledRequest {
    account_ref: String,
}

/// `POST /api/partner/v1/gifts/{id}/fulfilled`: the store confirms the book is in an
/// account (§4.4). Confirming again with the same `account_ref` is fine; with another
/// one it is `409 already_fulfilled`. Only a hash of the reference is kept.
pub(crate) async fn fulfilled(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let confirmation: FulfilledRequest = parse_json(&authed.body)?;
        let account_ref = confirmation.account_ref.trim();
        if account_ref.is_empty() || account_ref.len() > 256 {
            return Err(ApiError::unprocessable(
                "invalid_request",
                "account_ref must be 1 to 256 characters",
            ));
        }
        let gift = own_gift(&state, &authed.partner, &id)?;
        if !matches!(gift.delivery, Delivery::ResellerRedirect { .. }) {
            return Err(ApiError::conflict(
                "wrong_delivery",
                "only reseller_redirect gifts are confirmed as fulfilled",
            ));
        }
        // Keyed: a store that sends an e-mail address must not find it guessable here.
        let label = format!("ebc:account-ref:v2:{}:{account_ref}", authed.partner.id);
        let hashes: Vec<String> = state
            .config
            .code_keys
            .iter()
            .map(|secret| codes::hex(&codes::hmac_sha256(secret.as_bytes(), label.as_bytes())))
            .collect();
        let now = state.now();
        let updated = state.db.update(|db| -> Result<GiftRecord, ApiError> {
            let gift = db.gifts.get_mut(&id).ok_or_else(|| ApiError::not_found("no such gift"))?;
            match (gift.status_at(now), gift.account_ref_hash.as_deref()) {
                (GiftStatus::Fulfilled, Some(existing)) if hashes.iter().any(|h| h == existing) => {
                }
                (GiftStatus::Fulfilled, _) => {
                    return Err(ApiError::conflict(
                        "already_fulfilled",
                        "this gift is already in another account",
                    ));
                }
                (GiftStatus::Created | GiftStatus::Redeemed, _) => {
                    gift.status = GiftStatus::Fulfilled;
                    gift.account_ref_hash = hashes.first().cloned();
                    gift.redeemed_at.get_or_insert(now);
                    gift.last_claim_at.get_or_insert(now);
                    let event = AuditEvent {
                        request: Some(authed.evidence.clone()),
                        ..AuditEvent::of_gift("gift.fulfilled", now, gift)
                    };
                    let gift = gift.clone();
                    db.log(event);
                    return Ok(gift);
                }
                (status, _) => {
                    return Err(ApiError::conflict(
                        "not_claimable",
                        format!("the gift is {status}"),
                    ));
                }
            }
            Ok(gift.clone())
        })??;
        Ok(Outcome::ok(status_json(&state, &updated)))
    })
    .await
}

/// `POST /api/partner/v1/gifts/{id}/suspend` and `…/resume`: a reversible stop.
pub(crate) async fn suspend(
    State(state): State<AppState>,
    Path((id, action)): Path<(String, String)>,
    request: Request,
) -> Response {
    let suspend = match action.as_str() {
        "suspend" => true,
        "resume" => false,
        "forget" => return forget(state, id, request).await,
        _ => return ApiError::not_found("no such endpoint").into_response(),
    };
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        own_gift(&state, &authed.partner, &id)?;
        let gift = state.suspend_gift(&id, suspend, &authed.evidence)?;
        Ok(Outcome::ok(status_json(&state, &gift)))
    })
    .await
}

/// `POST /api/partner/v1/gifts/{id}/forget`: deletes the names and the message; the gift
/// keeps working (a person objects, or asks for erasure).
async fn forget(state: AppState, id: String, request: Request) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        own_gift(&state, &authed.partner, &id)?;
        let gift = state.forget_people(&id, &authed.evidence)?;
        Ok(Outcome::ok(status_json(&state, &gift)))
    })
    .await
}

/// `GET /api/partner/v1/gifts/{id}/code`: the code again, for a partner that does not keep
/// it (it is computed, not stored).
pub(crate) async fn code(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let gift = own_gift(&state, &authed.partner, &id)?;
    if gift.status_at(state.now()).is_gone() {
        return Err(ApiError::conflict("gift_gone", "the gift is cancelled or expired"));
    }
    let code = state.derived_code(&gift).ok_or_else(|| {
        ApiError::conflict("code_unavailable", "the code cannot be reproduced; reissue the gift")
    })?;
    log_reading(&state, "gift.code_read", &gift, &authed.evidence)?;
    Ok(json(StatusCode::OK, &serde_json::Value::Object(code_members(&state, &code))))
}

/// Body of the look-up.
#[derive(Debug, Deserialize)]
struct LookupRequest {
    code: String,
}

/// `POST /api/partner/v1/lookup`: which of the partner's own gifts a typed code (or pasted
/// claim URL) stands for — so that a partner can handle a notice or a call without storing
/// codes. Unknown codes and other partners' answer the same `404`, and are limited.
pub(crate) async fn lookup(State(state): State<AppState>, request: Request) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let asked: LookupRequest = parse_json(&authed.body)?;
        let now = state.now();
        let partner = &authed.partner.id;
        if let Verdict::Blocked { retry_after_secs, .. } = state.lookup_limiter.check(partner, now)
        {
            return Err(ApiError::too_many("too many unknown codes", retry_after_secs));
        }
        let code = GiftCode::parse_typed(&asked.code)
            .map_err(|_| ApiError::unprocessable("invalid_code", "this is not a gift code"))?;
        match state.lookup_code(&code) {
            CodeLookup::Gift(gift) if gift.partner.as_deref() == Some(partner.as_str()) => {
                Ok(Outcome::ok(status_json(&state, &gift)))
            }
            _ => {
                let _ = state.lookup_limiter.record_failure(partner, now);
                Err(ApiError::not_found("no gift of this partner has this code"))
            }
        }
    })
    .await
}

/// Body of a new block.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockRequest {
    #[serde(default)]
    isbn: Option<String>,
    #[serde(default)]
    isbn_prefix: Option<String>,
    #[serde(default)]
    urgent: bool,
    #[serde(default)]
    reason: Option<String>,
}

/// Blocks a partner may have at the same time.
const MAX_BLOCKS: usize = 10_000;

fn block_json(block: &BlockRecord) -> serde_json::Value {
    let member = if block.prefix.len() == 13 { "isbn" } else { "isbn_prefix" };
    serde_json::json!({
        "id": block.id, member: block.prefix, "urgent": block.urgent,
        "reason": block.reason, "created_at": block.created_at,
    })
}

/// `POST /api/partner/v1/blocks`: no new gift for an ISBN or a publisher's prefix; with
/// `urgent`, its existing gifts are suspended as long as the block is there.
pub(crate) async fn add_block(State(state): State<AppState>, request: Request) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let asked: BlockRequest = parse_json(&authed.body)?;
        let (text, is_prefix) = match (&asked.isbn, &asked.isbn_prefix) {
            (Some(isbn), None) => (isbn, false),
            (None, Some(prefix)) => (prefix, true),
            _ => {
                return Err(ApiError::unprocessable(
                    "invalid_request",
                    "give either isbn or isbn_prefix",
                ));
            }
        };
        let prefix = crate::blocklist::parse_isbn_or_prefix(text, is_prefix)
            .map_err(|reason| ApiError::unprocessable("invalid_isbn", reason))?;
        let reason = asked.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
        if reason.is_some_and(|r| r.chars().count() > 500 || r.chars().any(char::is_control)) {
            return Err(ApiError::unprocessable(
                "invalid_request",
                "reason: at most 500 characters on one line",
            ));
        }
        let now = state.now();
        let block = BlockRecord {
            id: format!("b_{}", codes::random_hex(state.entropy.as_ref(), 8)?),
            partner: authed.partner.id.clone(),
            prefix,
            urgent: asked.urgent,
            reason: reason.map(str::to_owned),
            created_at: now,
        };
        let (block, suspended) = state.db.update(|db| {
            // The same block again only changes its urgency and its note.
            let same = db
                .blocks
                .values()
                .find(|b| b.partner == block.partner && b.prefix == block.prefix)
                .map(|b| b.id.clone());
            if same.is_none()
                && db.blocks.values().filter(|b| b.partner == block.partner).count() >= MAX_BLOCKS
            {
                return Err(quota("blocks"));
            }
            let block = BlockRecord { id: same.unwrap_or(block.id.clone()), ..block.clone() };
            db.blocks.insert(block.id.clone(), block.clone());
            let concerned: Vec<String> = db
                .gifts
                .values()
                .filter(|gift| {
                    gift.partner.as_deref() == Some(block.partner.as_str())
                        && gift
                            .book
                            .isbn13
                            .as_ref()
                            .is_some_and(|i| i.to_plain().starts_with(&block.prefix))
                        && !gift.status_at(now).is_gone()
                })
                .map(|gift| gift.id.clone())
                .collect();
            if block.urgent {
                for id in &concerned {
                    db.end_sessions(id);
                }
            }
            let urgent = if block.urgent { " urgent" } else { "" };
            db.log(AuditEvent {
                partner: Some(block.partner.clone()),
                isbn: Some(block.prefix.clone()),
                detail: Some(format!("{}{urgent}", block.id)),
                request: Some(authed.evidence.clone()),
                ..AuditEvent::new("block.added", now)
            });
            Ok((block, concerned.len()))
        })??;
        let mut body = block_json(&block);
        body["existing_gifts"] = suspended.into();
        Ok(Outcome::with(StatusCode::CREATED, body))
    })
    .await
}

/// `GET /api/partner/v1/blocks`.
pub(crate) async fn list_blocks(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let blocks: Vec<serde_json::Value> = state.db.view(|db| {
        db.blocks.values().filter(|b| b.partner == authed.partner.id).map(block_json).collect()
    });
    Ok(json(StatusCode::OK, &serde_json::json!({ "blocks": blocks })))
}

/// `POST /api/partner/v1/blocks/{id}/remove`: gifts can be created again, and suspended
/// ones work again.
pub(crate) async fn remove_block(
    State(state): State<AppState>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let now = state.now();
        let removed = state.db.update(|db| {
            if db.blocks.get(&id).is_none_or(|b| b.partner != authed.partner.id) {
                return None;
            }
            let block = db.blocks.remove(&id)?;
            db.log(AuditEvent {
                partner: Some(block.partner.clone()),
                isbn: Some(block.prefix.clone()),
                detail: Some(block.id.clone()),
                request: Some(authed.evidence.clone()),
                ..AuditEvent::new("block.removed", now)
            });
            Some(block)
        })?;
        let block = removed.ok_or_else(|| ApiError::not_found("no such block"))?;
        Ok(Outcome::ok(serde_json::json!({ "id": block.id, "removed": true })))
    })
    .await
}

/// Body of a cover withdrawal.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WithdrawalRequest {
    isbn: String,
    /// `true` lifts the withdrawal: covers may be sent again.
    #[serde(default)]
    lift: bool,
}

/// `POST /api/partner/v1/cover-withdrawals`: the cover of an ISBN may no longer be printed.
/// Stored images and uploaded cards of its gifts are deleted, cards rendered from now on
/// are typographic, and the image is refused until the withdrawal is lifted.
pub(crate) async fn withdraw_cover(State(state): State<AppState>, request: Request) -> Response {
    let authed = match authenticate(&state, request, MAX_JSON_BYTES).await {
        Ok(authed) => authed,
        Err(error) => return error.into_response(),
    };
    idempotent(&state, &authed, || async {
        let asked: WithdrawalRequest = parse_json(&authed.body)?;
        let isbn = crate::blocklist::parse_isbn_or_prefix(&asked.isbn, false)
            .map_err(|reason| ApiError::unprocessable("invalid_isbn", reason))?;
        let now = state.now();
        let partner = authed.partner.id.clone();
        let gifts = state.db.update(|db| {
            let gifts = if asked.lift {
                db.withdrawn_covers.retain(|w| w.partner != partner || w.isbn != isbn);
                0
            } else {
                db.withdraw_cover(&partner, &isbn, now)
            };
            let event = if asked.lift { "cover.restored" } else { "cover.withdrawn" };
            db.log(AuditEvent {
                partner: Some(partner.clone()),
                isbn: Some(isbn.clone()),
                request: Some(authed.evidence.clone()),
                ..AuditEvent::new(event, now)
            });
            gifts
        })?;
        Ok(Outcome::ok(serde_json::json!({
            "isbn": isbn, "withdrawn": !asked.lift, "gifts": gifts,
        })))
    })
    .await
}
