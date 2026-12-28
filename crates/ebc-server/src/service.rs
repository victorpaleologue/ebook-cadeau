//! What the service does with gifts, independent of HTTP: creating, cancelling and
//! reissuing gifts, looking codes up, opening download sessions, pairing, redirecting to
//! a store, obtaining download links from partners. Handlers in [`crate::routes`]
//! translate the outcomes into pages and JSON.
//!
//! The service never stores a book: a `partner_file` gift's file is served by its
//! partner, which hands out a short-lived download link on each claim (`docs/api.md`
//! §4.5).

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::StatusCode;
use ebc_model::{
    BookMeta, Delivery, FileFormat, Gift, GiftCode, GiftId, GiftStatus, LicenceFormat, Locale,
    PairCode, PartnerFileLink,
};
use ebc_partner::{Evidence, LinkRequest, Purpose, Redirect, Request, Signer};
use serde::Deserialize;

use crate::audit::AuditEvent;
use crate::codes;
use crate::config::Partner;
use crate::device::DeviceClass;
use crate::error::ApiError;
use crate::names::{ascii_file_name, display_file_name};
use crate::outbound::{OutboundError, read_capped};
use crate::rate::Verdict;
use crate::state::AppState;
use crate::store::{BlobRef, Db, GiftRecord, PairRecord, SaleInfo, SessionRecord, StoreError};

/// Largest licence document accepted from a store: real `.lcpl` and `.acsm` files are a
/// few kilobytes. No book fits.
const MAX_LICENCE_BYTES: usize = 64 * 1024;
/// Largest JSON answer accepted from a partner's file endpoint.
const MAX_LINK_ANSWER_BYTES: usize = 64 * 1024;
/// A partner's download link is reused for a session while it has at least this many
/// seconds left.
const LINK_REUSE_MARGIN_SECS: i64 = 10;
/// Lifetime assumed for a download link whose partner gave no `expires_at`.
const LINK_DEFAULT_TTL_SECS: i64 = 60;
/// Consecutive failures of a partner's endpoint after which its gift pages say so before
/// anybody tries.
const FAILURES_BEFORE_NOTICE: u32 = 3;
/// How long such a series of failures is held against the partner.
const FAILURE_MEMORY_SECS: i64 = 3_600;
/// A second press within this time is the same one: people press twice.
const PRESS_MEMORY_SECS: i64 = 60;
/// Presses of the `redeem` and `pair` buttons of one gift in ten minutes…
const PRESSES_PER_GIFT: u32 = 30;
/// …and from one client network, whatever the gifts (a mobile operator's customers may
/// share one).
const PRESSES_PER_CLIENT: u32 = 120;
/// Longest validity that can be asked for with `valid_days`: about ten years.
const MAX_VALID_DAYS: u32 = 3_660;

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Io(detail) => Self::storage(detail),
            other => Self::internal(other),
        }
    }
}

impl From<crate::clock::EntropyError> for ApiError {
    fn from(error: crate::clock::EntropyError) -> Self {
        Self::internal(error)
    }
}

/// The `delivery` member of a gift creation request (`docs/api.md` §4.2).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum DeliveryRequest {
    /// The partner serves the file through short-lived download links.
    PartnerFile {
        /// `epub` or `pdf`.
        format: String,
        /// The partner's signed file endpoint.
        url: String,
    },
    /// The store adds the book to the recipient's account.
    ResellerRedirect {
        /// The store's activation URL.
        url: String,
    },
    /// The store issues a licence file.
    ResellerLicence {
        /// `lcpl`, `acsm`…
        format: String,
        /// Where the licence is fetched.
        url: String,
    },
}

/// The body of `POST /api/partner/v1/gifts`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GiftRequest {
    #[serde(default)]
    pub(crate) order_ref: Option<String>,
    pub(crate) book: BookMeta,
    #[serde(default)]
    pub(crate) giver_name: Option<String>,
    #[serde(default)]
    pub(crate) recipient_name: Option<String>,
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default)]
    pub(crate) locale: Option<String>,
    pub(crate) delivery: DeliveryRequest,
    /// The rights basis declared for the cover the partner will upload
    /// ([`crate::card::CoverRights`]); absent means `none`.
    #[serde(default)]
    pub(crate) cover_rights: Option<String>,
    #[serde(default)]
    pub(crate) reveal_at: Option<i64>,
    #[serde(default)]
    pub(crate) expires_at: Option<i64>,
    /// The same as a number of days from now, for partners who sell "valid five years".
    #[serde(default)]
    pub(crate) valid_days: Option<u32>,
    /// Credit of the cover (illustrator, photographer), printed on the card with it.
    #[serde(default)]
    pub(crate) cover_credit: Option<String>,
    /// Claims this gift allows, at most the partner's `max_claims` (its default).
    #[serde(default)]
    pub(crate) max_claims: Option<u32>,
    /// `false` refuses Send to Kindle for this gift; `true` is the default and changes
    /// nothing unless the partner may use it.
    #[serde(default)]
    pub(crate) send_to_device: Option<bool>,
    /// What the partner says about the sale, echoed in its lists.
    #[serde(flatten)]
    pub(crate) sale: SaleInfo,
}

impl GiftRequest {
    /// Parses a creation body: `400 invalid_json` for text that is not JSON, `422
    /// invalid_request` for JSON that does not fit (missing member, invalid ISBN…).
    ///
    /// Empty strings in `book` (`"isbn13": ""`, `"publisher": ""`) mean "not known", as
    /// stores serialise absent values that way; they are dropped rather than refused.
    pub(crate) fn parse(body: &[u8]) -> Result<Self, ApiError> {
        let mut value: serde_json::Value = serde_json::from_slice(body)
            .map_err(|error| ApiError::bad_request("invalid_json", error.to_string()))?;
        if let Some(book) = value.get_mut("book").and_then(serde_json::Value::as_object_mut) {
            book.retain(|key, member| {
                key == "title"
                    || !(member.is_null()
                        || member.as_str().is_some_and(|text| text.trim().is_empty()))
            });
        }
        serde_json::from_value(value)
            .map_err(|error| ApiError::unprocessable("invalid_request", error.to_string()))
    }
}

/// Parses a declared cover rights basis (`cover_rights` in a gift body or on the cover
/// upload): `Ok(None)` when nothing was declared, `422 invalid_cover_rights` for a value
/// that is not one of [`crate::card::CoverRights`].
pub(crate) fn parse_cover_rights(
    declared: Option<&str>,
) -> Result<Option<crate::card::CoverRights>, ApiError> {
    let Some(value) = declared.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    crate::card::CoverRights::parse(value).map(Some).ok_or_else(|| {
        ApiError::unprocessable(
            "invalid_cover_rights",
            "cover_rights must be one of none, print_licence, promo_all_media, \
             rights_holder_declared, public_domain",
        )
    })
}

/// Checks a cover credit: `None` for nothing, `422 invalid_cover_credit` for a text that
/// cannot be printed on one line.
pub(crate) fn parse_cover_credit(text: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(text) = text.map(str::trim).filter(|t| !t.is_empty()) else { return Ok(None) };
    if text.chars().count() > 200 || text.chars().any(char::is_control) {
        return Err(ApiError::unprocessable(
            "invalid_cover_credit",
            "cover_credit: at most 200 characters on one line",
        ));
    }
    Ok(Some(text.to_owned()))
}

/// A gift that was just created, with its code.
pub(crate) struct CreatedGift {
    pub(crate) record: GiftRecord,
    pub(crate) code: GiftCode,
}

/// What a code typed by a recipient turned out to be.
pub(crate) enum CodeLookup {
    /// A gift (whatever its status).
    Gift(Box<GiftRecord>),
    /// A code voided by a reissue.
    Voided,
    /// Well-formed, never issued.
    Unknown,
}

/// Why a claim cannot go ahead.
#[derive(Debug)]
pub(crate) enum ClaimError {
    /// Cancelled or expired (`410`).
    Gone(GiftStatus),
    /// Before the reveal date (`403`).
    NotRevealed,
    /// Suspended by the partner, or its ISBN is blocked (`403`).
    Suspended,
    /// The claim limit is reached (`410`).
    Exhausted,
    /// The remaining claims are being used right now (`503`).
    Busy,
    /// The session already got its two download links (`410`).
    LinksSpent,
    /// The action does not exist for this kind of gift, or the gift is already in an
    /// account (`409`).
    NotAvailable,
    /// The partner did not deliver (`502`).
    StoreUnavailable,
    /// The partner is marked as unavailable: it was not asked (`503`).
    PartnerUnavailable,
    /// The button was pressed too often (`429`, with the seconds to wait).
    TooManyPresses(u64),
    /// Too many failed claims of this gift: the partner is not asked again for a while
    /// (`429`, with the seconds to wait).
    TooManyFailures(u64),
    /// The partner's file is larger than a device e-mail may carry (`EBC_SEND_MAX_MB`,
    /// `502`).
    TooLargeToSend,
    /// Too many sendings today: for the gift, the address, the network, the partner or
    /// the service (`429`).
    SendLimit,
    /// The service cannot store the claim (`503`): it did not happen.
    Storage,
    /// Something broke on our side (`500`).
    Internal,
}

impl From<StoreError> for ClaimError {
    fn from(error: StoreError) -> Self {
        match error {
            // Already logged by `Database::update`.
            StoreError::Io(_) => Self::Storage,
            other => Self::internal(other),
        }
    }
}

impl ClaimError {
    pub(crate) fn internal(detail: impl std::fmt::Display) -> Self {
        tracing::error!(%detail, "claim failed");
        Self::Internal
    }

    /// The HTTP status of the page that reports this error.
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::Gone(_) | Self::Exhausted | Self::LinksSpent => StatusCode::GONE,
            Self::NotRevealed | Self::Suspended => StatusCode::FORBIDDEN,
            Self::NotAvailable => StatusCode::CONFLICT,
            Self::StoreUnavailable | Self::TooLargeToSend => StatusCode::BAD_GATEWAY,
            Self::SendLimit | Self::TooManyPresses(_) | Self::TooManyFailures(_) => {
                StatusCode::TOO_MANY_REQUESTS
            }
            Self::Busy | Self::PartnerUnavailable | Self::Storage => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Seconds after which it is worth trying again, when that is known.
    pub(crate) fn retry_after(&self) -> Option<u64> {
        match self {
            Self::TooManyFailures(seconds) | Self::TooManyPresses(seconds) => Some(*seconds),
            Self::Busy => Some(10),
            Self::Storage => Some(30),
            _ => None,
        }
    }
}

/// How a claim is made: the event it leaves in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClaimKind {
    /// A download session.
    Session,
    /// A file mailed to a device.
    Send,
    /// A browser sent to the store.
    Redirect,
}

impl ClaimKind {
    const fn event(self) -> &'static str {
        match self {
            Self::Session => "gift.claimed",
            Self::Send => "gift.sent",
            Self::Redirect => "gift.redirected",
        }
    }
}

/// A place reserved for a claim while the partner is being asked. Dropped without
/// [`AppState::complete_claim`], the claim never happened.
pub(crate) struct PendingClaim<'a> {
    state: &'a AppState,
    gift_id: String,
    /// The code the claim was made with: replaced meanwhile, the claim is void.
    code_hash: String,
    /// The number of the claim, given to the partner as `ebc_claim`.
    pub(crate) number: u32,
    held: bool,
}

impl PendingClaim<'_> {
    fn release(&mut self, pending: &mut std::collections::HashMap<String, (u32, u32)>) {
        if !std::mem::take(&mut self.held) {
            return;
        }
        if let Some(entry) = pending.get_mut(&self.gift_id) {
            entry.0 = entry.0.saturating_sub(1);
            if entry.0 == 0 {
                pending.remove(&self.gift_id);
            }
        }
    }
}

impl Drop for PendingClaim<'_> {
    fn drop(&mut self) {
        if self.held {
            let state = self.state;
            let mut pending =
                state.pending_claims.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            self.release(&mut pending);
        }
    }
}

/// Why a partner's endpoint gave nothing.
enum PartnerFault {
    /// It refused this gift (`4xx`).
    Refused,
    /// It did not answer, or not with what was asked for.
    Failed,
    /// It was not its fault.
    Ours(ClaimError),
}

impl From<PartnerFault> for ClaimError {
    fn from(fault: PartnerFault) -> Self {
        match fault {
            PartnerFault::Refused | PartnerFault::Failed => Self::StoreUnavailable,
            PartnerFault::Ours(error) => error,
        }
    }
}

/// The fault behind an unwanted status.
fn fault_of(status: reqwest::StatusCode) -> PartnerFault {
    if status.is_client_error() { PartnerFault::Refused } else { PartnerFault::Failed }
}

/// A download link a partner handed out, kept in memory for its session
/// ([`crate::state::Inner::partner_links`]).
#[derive(Debug, Clone)]
pub(crate) struct CachedLink {
    /// Where the device is redirected.
    pub(crate) url: reqwest::Url,
    /// When the link stops working (the partner's `expires_at`, or a default).
    pub(crate) expires_at: i64,
}

/// A partner's answer, checked: the download URL parsed, the rest as given.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedLink {
    url: reqwest::Url,
    link: PartnerFileLink,
}

/// A freshly minted download session.
pub(crate) struct Ticket {
    /// The URL token (128 random bits, hexadecimal).
    pub(crate) token: String,
    /// The file name that completes the URL.
    pub(crate) file_name: String,
}

impl Ticket {
    /// `/d/{session}/{file-name}`.
    pub(crate) fn download_path(&self) -> String {
        format!("/d/{}/{}", self.token, self.file_name)
    }
}

/// The file a session will serve.
struct Payload {
    size_bytes: u64,
    media_type: String,
    file_name: String,
    display_name: String,
    /// The bytes of a licence, held in memory with the session.
    licence: Option<Bytes>,
    /// The download link of a partner file, cached once the session exists.
    link: Option<ResolvedLink>,
}

/// `429 quota_exceeded`: one of the partner's quotas (its name in the registry).
pub(crate) fn quota(name: &str) -> ApiError {
    let mut error = ApiError::new(
        StatusCode::TOO_MANY_REQUESTS,
        "quota_exceeded",
        format!("the partner's {name} quota is spent; the operator can raise it"),
    )
    .with_extra("quota", name.into());
    error.retry_after = Some(3_600);
    error
}

fn unprocessable(code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::unprocessable(code, message)
}

/// Bounds the free-form parts of the book metadata (the whole body is already capped).
fn check_book(book: &BookMeta) -> Result<(), ApiError> {
    let bad_text =
        |text: &str, max: usize| text.chars().count() > max || text.chars().any(char::is_control);
    if book.title.trim().is_empty() || bad_text(&book.title, 300) {
        return Err(unprocessable(
            "invalid_book",
            "book.title must be 1 to 300 characters without control characters",
        ));
    }
    if book.contributors.len() > 20
        || book.contributors.iter().any(|c| c.name.trim().is_empty() || bad_text(&c.name, 200))
    {
        return Err(unprocessable(
            "invalid_book",
            "book.contributors: at most 20 names of 1 to 200 characters",
        ));
    }
    if book.publisher.as_deref().is_some_and(|p| bad_text(p, 200)) {
        return Err(unprocessable("invalid_book", "book.publisher is too long"));
    }
    Ok(())
}

/// Checks what a partner says about a sale.
fn check_sale(sale: &SaleInfo) -> Result<(), ApiError> {
    let letters = |text: &Option<String>, count: usize| {
        text.as_deref()
            .is_none_or(|t| t.len() == count && t.bytes().all(|b| b.is_ascii_uppercase()))
    };
    if !letters(&sale.currency, 3) || !letters(&sale.territory, 2) {
        return Err(unprocessable(
            "invalid_sale",
            "currency is an ISO 4217 code (EUR), territory an ISO 3166-1 alpha-2 code (FR)",
        ));
    }
    if sale.price_cents.is_some() != sale.currency.is_some() {
        return Err(unprocessable("invalid_sale", "price_cents and currency go together"));
    }
    Ok(())
}

/// Whether `bytes` are a licence document of the declared type, and not something else
/// passed off as one: an LCP licence is a JSON object with its mandatory members, an ACSM
/// an XML document whose root is `fulfillmentToken`.
fn is_licence(format: &LicenceFormat, bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else { return false };
    let text = text.trim_start_matches('\u{feff}').trim();
    match format {
        LicenceFormat::Lcpl => serde_json::from_str::<serde_json::Value>(text)
            .ok()
            .and_then(|value| value.as_object().cloned())
            .is_some_and(|licence| {
                ["id", "provider", "issued"]
                    .iter()
                    .all(|member| licence.get(*member).is_some_and(|v| v.is_string()))
                    && licence.get("encryption").is_some_and(|v| v.is_object())
                    && licence.get("links").is_some_and(|v| v.is_array())
            }),
        LicenceFormat::Acsm => {
            let body = match text.strip_prefix("<?xml") {
                Some(rest) => rest.split_once("?>").map_or("", |(_, body)| body).trim_start(),
                None => text,
            };
            body.starts_with("<fulfillmentToken") && body.ends_with("</fulfillmentToken>")
        }
        LicenceFormat::Other(_) => false,
    }
}

impl AppState {
    /// The partner record for an id stored on a gift.
    pub(crate) fn partner_of(&self, gift: &GiftRecord) -> Option<&Partner> {
        gift.partner.as_deref().and_then(|id| self.config.partner(id))
    }

    /// Writes a file to the store without blocking the async runtime.
    pub(crate) async fn put_blob(&self, sha256: &str, bytes: Bytes) -> Result<(), ApiError> {
        let store = std::sync::Arc::clone(self.db.store());
        let name = sha256.to_owned();
        tokio::task::spawn_blocking(move || store.put_blob(&name, &bytes))
            .await
            .map_err(ApiError::internal)?
            .map_err(ApiError::from)
    }

    /// Reads a whole stored file.
    pub(crate) async fn read_blob(&self, sha256: &str) -> Result<Option<Bytes>, StoreError> {
        let Some(blob) = self.db.store().open_blob(sha256)? else { return Ok(None) };
        tokio::task::spawn_blocking(move || blob.read_all())
            .await
            .map_err(|e| StoreError::Io(e.to_string()))?
            .map(Some)
    }

    /// Creates a gift (`POST /api/partner/v1/gifts`).
    pub(crate) fn create_gift(
        &self,
        request: GiftRequest,
        partner: &Partner,
        evidence: &Evidence,
    ) -> Result<CreatedGift, ApiError> {
        let now = self.now();
        if !partner.policy.new_gifts {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "new_gifts_stopped",
                "this partner no longer creates gifts; its existing gifts keep working",
            ));
        }
        check_book(&request.book)?;
        check_sale(&request.sale)?;
        let cover_credit = parse_cover_credit(request.cover_credit.as_deref())?;
        let expires_at = match (request.expires_at, request.valid_days) {
            (Some(_), Some(_)) => {
                return Err(unprocessable(
                    "invalid_validity",
                    "give expires_at or valid_days, not both",
                ));
            }
            (None, Some(days)) if (1..=MAX_VALID_DAYS).contains(&days) => {
                Some(now.saturating_add(i64::from(days) * 86_400))
            }
            (None, Some(_)) => {
                return Err(unprocessable(
                    "invalid_validity",
                    format!("valid_days must be 1 to {MAX_VALID_DAYS}"),
                ));
            }
            (at, None) => at,
        };
        let max_claims = request.max_claims.unwrap_or(partner.policy.max_claims);
        if !(1..=partner.policy.max_claims).contains(&max_claims) {
            return Err(unprocessable(
                "invalid_max_claims",
                format!("max_claims must be 1 to {} for this partner", partner.policy.max_claims),
            ));
        }
        let locale = match request.locale.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            Some(tag) => Locale::from_tag(tag).ok_or_else(|| {
                unprocessable("invalid_locale", "locale must be one of fr, en, de, es, it, nl, pt")
            })?,
            None => Locale::default(),
        };
        let order_ref = request
            .order_ref
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(str::to_owned);
        if order_ref.as_deref().is_some_and(|r| {
            r.chars().count() > 128 || r.chars().any(|c| c.is_control() || c.is_whitespace())
        }) {
            return Err(unprocessable(
                "invalid_order_ref",
                "order_ref: at most 128 characters without spaces",
            ));
        }
        let text = |value: &Option<String>| value.as_deref().and_then(Gift::normalise_text);
        let cover_rights = parse_cover_rights(request.cover_rights.as_deref())?.unwrap_or_default();

        // Every delivery URL points to the partner, on one of its redirect_hosts.
        let url = match &request.delivery {
            DeliveryRequest::PartnerFile { url, .. }
            | DeliveryRequest::ResellerRedirect { url }
            | DeliveryRequest::ResellerLicence { url, .. } => url,
        };
        if !partner.allows_url(url, self.config.dev_mode) {
            return Err(unprocessable(
                "redirect_host_not_allowed",
                "delivery.url must be an https URL on one of the partner's redirect_hosts",
            ));
        }
        let lane = match &request.delivery {
            DeliveryRequest::PartnerFile { .. } => (partner.policy.partner_file, "partner_file"),
            DeliveryRequest::ResellerLicence { .. } => {
                (partner.policy.reseller_licence, "reseller_licence")
            }
            DeliveryRequest::ResellerRedirect { .. } => (true, "reseller_redirect"),
        };
        if !lane.0 {
            return Err(unprocessable(
                "delivery_not_enabled",
                format!("{} delivery is not enabled for this partner", lane.1),
            ));
        }
        let delivery = match &request.delivery {
            DeliveryRequest::PartnerFile { format, url } => Delivery::PartnerFile {
                format: FileFormat::parse(format).ok_or_else(|| {
                    unprocessable("invalid_delivery", "delivery.format must be epub or pdf")
                })?,
                url: url.clone(),
            },
            DeliveryRequest::ResellerLicence { format, url } => Delivery::ResellerLicence {
                format: match LicenceFormat::from(format.as_str()) {
                    LicenceFormat::Other(_) => {
                        return Err(unprocessable(
                            "invalid_delivery",
                            "delivery.format must be lcpl or acsm",
                        ));
                    }
                    known => known,
                },
                url: url.clone(),
            },
            DeliveryRequest::ResellerRedirect { url } => {
                Delivery::ResellerRedirect { url: url.clone() }
            }
        };

        let mut id_bytes = [0u8; 16];
        self.entropy.fill(&mut id_bytes)?;
        let id = GiftId::from_random_bytes(&id_bytes).map_err(ApiError::internal)?;

        let isbn = request.book.isbn13.as_ref().map(ebc_isbn::Isbn13::to_plain);
        for _ in 0..8 {
            // Codes are derived from a stored nonce so that the card can be rendered
            // later (`card.pdf`).
            let secret = self.config.code_keys.current();
            let nonce = codes::random_hex(self.entropy.as_ref(), 16)?;
            let (code, counter) = codes::derive_gift_code(secret.as_bytes(), &nonce, 0)
                .ok_or_else(|| ApiError::internal("no gift code could be derived"))?;
            let model = Gift {
                id: id.clone(),
                code,
                book: request.book.clone(),
                giver_name: text(&request.giver_name),
                recipient_name: text(&request.recipient_name),
                message: text(&request.message),
                locale,
                created_unix: now,
                expires_unix: expires_at,
                reveal_unix: request.reveal_at,
                delivery: delivery.clone(),
            };
            model.validate().map_err(|e| unprocessable("invalid_gift", e.to_string()))?;
            let record = GiftRecord {
                id: id.as_str().to_owned(),
                code_hash: codes::gift_code_hash(secret.as_bytes(), &code),
                code_nonce: Some(nonce),
                code_counter: counter,
                code_key_id: secret.key_id(),
                partner: Some(partner.id.clone()),
                order_ref: order_ref.clone(),
                book: model.book,
                giver_name: model.giver_name,
                recipient_name: model.recipient_name,
                message: model.message,
                locale,
                delivery: model.delivery,
                cover_rights,
                cover_credit: cover_credit.clone(),
                status: GiftStatus::Created,
                created_at: now,
                expires_at,
                reveal_at: request.reveal_at,
                redeemed_at: None,
                last_claim_at: None,
                claims: 0,
                max_claims,
                total_claims: 0,
                last_claim: 0,
                reissues: 0,
                suspended_at: None,
                operator_suspended_at: None,
                cover_refused: false,
                allow_send: request.send_to_device.unwrap_or(true),
                sale: request.sale.clone(),
                created_by: Some(evidence.clone()),
                account_ref_hash: None,
                cover: None,
                card_pdf: None,
                card_pdf_at: None,
                print_orders: Vec::new(),
                sends: Vec::new(),
                ended_at: None,
                anonymised_at: None,
                personal_data_deleted_at: None,
            };
            let inserted = self.db.update(|db| -> Result<Option<GiftRecord>, ApiError> {
                if isbn
                    .as_deref()
                    .is_some_and(|isbn| self.block_in(db, &partner.id, isbn).is_some())
                {
                    return Err(unprocessable(
                        "isbn_blocked",
                        "no gift may be created for this ISBN",
                    ));
                }
                let today = db
                    .gifts
                    .values()
                    .filter(|gift| {
                        gift.partner.as_deref() == Some(partner.id.as_str())
                            && now.saturating_sub(gift.created_at) < 86_400
                    })
                    .count();
                if today >= partner.policy.gifts_per_day as usize {
                    return Err(quota("gifts_per_day"));
                }
                if db.codes.contains_key(&record.code_hash)
                    || db.voided.contains_key(&record.code_hash)
                {
                    return Ok(None);
                }
                db.codes.insert(record.code_hash.clone(), record.id.clone());
                db.gifts.insert(record.id.clone(), record.clone());
                db.log(AuditEvent {
                    detail: Some(record.delivery.type_name().to_owned()),
                    request: Some(evidence.clone()),
                    ..AuditEvent::of_gift("gift.created", now, &record)
                });
                Ok(Some(record))
            })??;
            if let Some(record) = inserted {
                return Ok(CreatedGift { record, code });
            }
        }
        Err(ApiError::internal("could not draw an unused gift code"))
    }

    /// Whether `isbn` is blocked for `partner`, by itself or by the operator, and whether
    /// existing gifts are suspended with it.
    fn block_in(&self, db: &Db, partner: &str, isbn: &str) -> Option<bool> {
        let own = db.block_for(partner, isbn).map(|block| block.urgent);
        let rules = self.blocklist.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        let operator = rules
            .iter()
            .filter(|rule| isbn.starts_with(&rule.prefix))
            .map(|rule| rule.urgent)
            .max();
        own.max(operator)
    }

    /// Whether `gift` is suspended: by its partner, or by an urgent block of its ISBN.
    pub(crate) fn suspended_in(&self, db: &Db, gift: &GiftRecord) -> bool {
        gift.suspended_at.is_some()
            || gift.operator_suspended_at.is_some()
            || gift.book.isbn13.as_ref().is_some_and(|isbn| {
                let partner = gift.partner.as_deref().unwrap_or("");
                self.block_in(db, partner, &isbn.to_plain()) == Some(true)
            })
    }

    /// Who suspends `gift`: `partner`, `operator` or `block` (an urgent one of its ISBN).
    /// Only the first is lifted by the partner's `resume`.
    pub(crate) fn suspended_by(&self, gift: &GiftRecord) -> Option<&'static str> {
        if gift.operator_suspended_at.is_some() {
            Some("operator")
        } else if gift.suspended_at.is_some() {
            Some("partner")
        } else {
            self.is_suspended(gift).then_some("block")
        }
    }

    /// [`suspended_in`](Self::suspended_in) on the current data.
    pub(crate) fn is_suspended(&self, gift: &GiftRecord) -> bool {
        self.db.view(|db| self.suspended_in(db, gift))
    }

    /// `gift` as it may be shown or printed now: names and message that have outlived
    /// their retention are left out, even if the maintenance has not deleted them yet.
    fn presentable(&self, mut gift: GiftRecord) -> GiftRecord {
        if gift.personal_data_due(self.now(), &self.config.purge_policy()) {
            (gift.giver_name, gift.recipient_name, gift.message) = (None, None, None);
        }
        gift
    }

    /// The gift with this id, if any.
    pub(crate) fn gift(&self, id: &str) -> Option<GiftRecord> {
        self.db.view(|db| db.gifts.get(id).cloned()).map(|gift| self.presentable(gift))
    }

    /// The clear code of a partner gift, re-derived from its nonce.
    pub(crate) fn derived_code(&self, gift: &GiftRecord) -> Option<GiftCode> {
        let nonce = gift.code_nonce.as_deref()?;
        let secret = self.config.code_keys.find(&gift.code_key_id)?.as_bytes();
        let (code, _) = codes::derive_gift_code(secret, nonce, gift.code_counter)?;
        (codes::gift_code_hash(secret, &code) == gift.code_hash).then_some(code)
    }

    /// Cancels a gift for good: the code stops working, sessions and pair codes are
    /// dropped, its cover and card PDF are deleted and the names and message are forgotten
    /// at once (the rest of the record is anonymised after `EBC_RETENTION_DAYS`).
    /// Idempotent. [`suspend_gift`](Self::suspend_gift) is the reversible way.
    pub(crate) fn cancel_gift(&self, id: &str, request: &Evidence) -> Result<GiftRecord, ApiError> {
        let now = self.now();
        let (record, newly) = self
            .db
            .update(|db| {
                let gift = db.gifts.get_mut(id)?;
                let newly = gift.status != GiftStatus::Cancelled;
                gift.status = GiftStatus::Cancelled;
                gift.ended_at.get_or_insert(now);
                gift.forget_personal_data();
                let files = gift.take_files();
                let record = gift.clone();
                db.released.extend(files);
                db.end_sessions(id);
                if newly {
                    db.log(AuditEvent {
                        request: Some(request.clone()),
                        detail: Some(format!("{} claims", record.total_claims)),
                        ..AuditEvent::of_gift("gift.cancelled", now, &record)
                    });
                }
                Some((record, newly))
            })?
            .ok_or_else(|| ApiError::not_found("no such gift"))?;
        if newly {
            self.emit(&record, "gift.cancelled");
        }
        Ok(record)
    }

    /// Suspends a gift, or lets it work again. Its page then says that the book cannot be
    /// handed over at the moment; open sessions end. Idempotent, and nothing is lost.
    pub(crate) fn suspend_gift(
        &self,
        id: &str,
        suspend: bool,
        request: &Evidence,
    ) -> Result<GiftRecord, ApiError> {
        let now = self.now();
        self.db.update(|db| {
            let gift = db.gifts.get_mut(id).ok_or_else(|| ApiError::not_found("no such gift"))?;
            if gift.status_at(now).is_gone() {
                return Err(ApiError::conflict("gift_gone", "the gift is cancelled or expired"));
            }
            if gift.suspended_at.is_some() == suspend {
                return Ok(gift.clone());
            }
            gift.suspended_at = suspend.then_some(now);
            let record = gift.clone();
            if suspend {
                db.end_sessions(id);
            }
            let event = if suspend { "gift.suspended" } else { "gift.resumed" };
            db.log(AuditEvent {
                request: Some(request.clone()),
                ..AuditEvent::of_gift(event, now, &record)
            });
            Ok(record)
        })?
    }

    /// Deletes the giver's and recipient's names and the message, and the uploaded card
    /// that shows them, at once (GDPR art. 17 and 21). The gift keeps working. Idempotent.
    pub(crate) fn forget_people(
        &self,
        id: &str,
        request: &Evidence,
    ) -> Result<GiftRecord, ApiError> {
        let now = self.now();
        self.db.update(|db| {
            let gift = db.gifts.get_mut(id).ok_or_else(|| ApiError::not_found("no such gift"))?;
            if gift.personal_data_deleted_at.is_some() {
                return Ok(gift.clone());
            }
            (gift.giver_name, gift.recipient_name, gift.message) = (None, None, None);
            gift.personal_data_deleted_at = Some(now);
            gift.card_pdf_at = None;
            let card = gift.card_pdf.take();
            let record = gift.clone();
            db.released.extend(card.map(|blob| blob.sha256));
            db.log(AuditEvent {
                request: Some(request.clone()),
                ..AuditEvent::of_gift("gift.forgotten", now, &record)
            });
            Ok(record)
        })?
    }

    /// Whether the code of `gift` may be replaced: also when its claims are used up.
    fn check_reissuable(&self, gift: &GiftRecord) -> Result<(), ApiError> {
        let status = gift.status_at(self.now());
        if !status.allows_claim() && status != GiftStatus::Exhausted {
            return Err(ApiError::conflict(
                "not_reissuable",
                "a cancelled, expired or fulfilled gift gets no new code",
            ));
        }
        if gift.reissues >= self.config.max_reissues {
            return Err(ApiError::conflict(
                "reissue_limit",
                format!(
                    "the code of a gift is replaced at most {} times",
                    self.config.max_reissues
                ),
            ));
        }
        Ok(())
    }

    /// Voids the code of a gift and issues a new one (lost card, or a code used up by
    /// strangers). Every session, link and pair code of the old code ends; the new code has
    /// all its claims.
    pub(crate) fn reissue_gift(
        &self,
        id: &str,
        request: &Evidence,
    ) -> Result<(GiftRecord, GiftCode), ApiError> {
        let now = self.now();
        let current = self.gift(id).ok_or_else(|| ApiError::not_found("no such gift"))?;
        self.check_reissuable(&current)?;
        for _ in 0..8 {
            let secret = self.config.code_keys.current();
            let nonce = codes::random_hex(self.entropy.as_ref(), 16)?;
            let (code, counter) = codes::derive_gift_code(secret.as_bytes(), &nonce, 0)
                .ok_or_else(|| ApiError::internal("no gift code could be derived"))?;
            let hash = codes::gift_code_hash(secret.as_bytes(), &code);
            let updated = self.db.update(|db| -> Result<Option<GiftRecord>, ApiError> {
                if db.codes.contains_key(&hash) || db.voided.contains_key(&hash) {
                    return Ok(None);
                }
                let gift =
                    db.gifts.get_mut(id).ok_or_else(|| ApiError::not_found("no such gift"))?;
                self.check_reissuable(gift)?;
                let old = std::mem::replace(&mut gift.code_hash, hash.clone());
                gift.code_nonce = Some(nonce);
                gift.code_counter = counter;
                gift.code_key_id = secret.key_id();
                gift.reissues += 1;
                gift.claims = 0;
                gift.status = if gift.redeemed_at.is_some() {
                    GiftStatus::Redeemed
                } else {
                    GiftStatus::Created
                };
                // An uploaded card carries the voided code.
                gift.card_pdf_at = None;
                let card = gift.card_pdf.take();
                let record = gift.clone();
                db.released.extend(card.map(|blob| blob.sha256));
                if !old.is_empty() {
                    db.codes.remove(&old);
                    db.voided.insert(old, now);
                }
                db.codes.insert(hash, record.id.clone());
                db.end_sessions(id);
                db.log(AuditEvent {
                    request: Some(request.clone()),
                    ..AuditEvent::of_gift("gift.reissued", now, &record)
                });
                Ok(Some(record))
            })??;
            if let Some(record) = updated {
                return Ok((record, code));
            }
        }
        Err(ApiError::internal("could not draw an unused gift code"))
    }

    /// Looks a well-formed code up, under the current code secret and the previous one.
    pub(crate) fn lookup_code(&self, code: &GiftCode) -> CodeLookup {
        let hashes: Vec<String> = self
            .config
            .code_keys
            .iter()
            .map(|secret| codes::gift_code_hash(secret.as_bytes(), code))
            .collect();
        self.db
            .view(|db| {
                hashes.iter().find_map(|hash| {
                    match db.codes.get(hash).and_then(|id| db.gifts.get(id)) {
                        Some(gift) => Some(CodeLookup::Gift(Box::new(gift.clone()))),
                        None => db.voided.contains_key(hash).then_some(CodeLookup::Voided),
                    }
                })
            })
            .map_or(CodeLookup::Unknown, |found| match found {
                CodeLookup::Gift(gift) => CodeLookup::Gift(Box::new(self.presentable(*gift))),
                other => other,
            })
    }

    /// Whether `gift` can be claimed now; the error says why not.
    pub(crate) fn check_claimable(&self, gift: &GiftRecord) -> Result<(), ClaimError> {
        let now = self.now();
        match gift.status_at(now) {
            status if status.is_gone() => Err(ClaimError::Gone(status)),
            GiftStatus::Exhausted => Err(ClaimError::Exhausted),
            GiftStatus::Fulfilled => Err(ClaimError::NotAvailable),
            _ if self.is_suspended(gift) => Err(ClaimError::Suspended),
            _ if !gift.is_revealed_at(now) => Err(ClaimError::NotRevealed),
            _ if self.partner_of(gift).is_some_and(|p| p.policy.unavailable) => {
                Err(ClaimError::PartnerUnavailable)
            }
            _ => Ok(()),
        }
    }

    /// Reserves a claim of `gift` before the partner is asked: the gift must be claimable
    /// and below its limit, claims being made at this moment included, and the partner
    /// must not have refused this gift over and over. The number is not used twice.
    pub(crate) fn begin_claim(&self, gift: &GiftRecord) -> Result<PendingClaim<'_>, ClaimError> {
        self.check_claimable(gift)?;
        if let Verdict::Blocked { retry_after_secs, .. } =
            self.claim_failures.check(&gift.id, self.now())
        {
            return Err(ClaimError::TooManyFailures(retry_after_secs));
        }
        let mut pending =
            self.pending_claims.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Read again under the lock: a claim may have completed since, or the code of the
        // visitor may have been replaced.
        let current = self
            .db
            .view(|db| db.gifts.get(&gift.id).cloned())
            .ok_or(ClaimError::Gone(GiftStatus::Cancelled))?;
        if current.code_hash != gift.code_hash {
            return Err(ClaimError::Gone(GiftStatus::Reissued));
        }
        let gift = current;
        let (running, highest) = pending.get(&gift.id).copied().unwrap_or((0, 0));
        let capped = !matches!(gift.delivery, Delivery::ResellerRedirect { .. });
        if capped && gift.claims.saturating_add(running) >= gift.max_claims {
            return Err(if gift.claims >= gift.max_claims {
                ClaimError::Exhausted
            } else {
                ClaimError::Busy
            });
        }
        let number = gift.last_claim.max(highest).saturating_add(1);
        pending.insert(gift.id.clone(), (running + 1, number));
        Ok(PendingClaim {
            state: self,
            gift_id: gift.id,
            code_hash: gift.code_hash,
            number,
            held: true,
        })
    }

    /// Whether `claim` can still be completed for `gift` at `now`: the gift was not
    /// cancelled, suspended, used up or given another code while the partner was asked.
    fn still_claimable(
        &self,
        db: &Db,
        claim: &PendingClaim<'_>,
        now: i64,
    ) -> Result<(), ClaimError> {
        let gift = db.gifts.get(&claim.gift_id).ok_or(ClaimError::Gone(GiftStatus::Cancelled))?;
        if gift.code_hash != claim.code_hash {
            return Err(ClaimError::Gone(GiftStatus::Reissued));
        }
        match gift.status_at(now) {
            status if status.is_gone() => Err(ClaimError::Gone(status)),
            GiftStatus::Exhausted => Err(ClaimError::Exhausted),
            GiftStatus::Fulfilled => Err(ClaimError::NotAvailable),
            _ if self.suspended_in(db, gift) => Err(ClaimError::Suspended),
            _ => Ok(()),
        }
    }

    /// The same check, for a claim whose effect cannot be taken back (a mail).
    pub(crate) fn check_pending(&self, claim: &PendingClaim<'_>) -> Result<(), ClaimError> {
        let now = self.now();
        self.db.view(|db| self.still_claimable(db, claim, now))
    }

    /// Counts a reserved claim and applies `change` in the same transaction; the status is
    /// checked again. Emits the webhooks.
    pub(crate) fn complete_claim(
        &self,
        mut claim: PendingClaim<'_>,
        kind: ClaimKind,
        device: DeviceClass,
        change: impl FnOnce(&mut Db),
    ) -> Result<GiftRecord, ClaimError> {
        let now = self.now();
        let mut pending =
            self.pending_claims.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let outcome = self.db.update(|db| -> Result<(GiftRecord, bool), ClaimError> {
            self.still_claimable(db, &claim, now)?;
            let gift =
                db.gifts.get_mut(&claim.gift_id).ok_or(ClaimError::Gone(GiftStatus::Cancelled))?;
            let first = gift.redeemed_at.is_none();
            gift.count_claim(claim.number, now);
            if kind == ClaimKind::Send {
                gift.sends.push(now);
            }
            let record = gift.clone();
            change(db);
            db.log(AuditEvent {
                claim: Some(claim.number),
                device: Some(device.as_str().to_owned()),
                detail: Some(record.delivery.type_name().to_owned()),
                ..AuditEvent::of_gift(kind.event(), now, &record)
            });
            Ok((record, first))
        });
        claim.release(&mut pending);
        drop(pending);
        let (record, first) = outcome??;
        if first {
            self.emit(&record, "gift.redeemed");
        }
        if kind != ClaimKind::Redirect {
            self.emit(&record, "gift.downloaded");
        }
        Ok(record)
    }

    /// Notes how the endpoint of the partner of `gift` answered. A refusal (`4xx`) counts
    /// against the gift: a refunded one says nothing about the others. A time-out, an error
    /// or an unusable answer counts against the partner too.
    fn note_partner_answer<T>(&self, gift: &GiftRecord, outcome: &Result<T, PartnerFault>) {
        let now = self.now();
        if outcome.is_err() {
            let _ = self.claim_failures.record_failure(&gift.id, now);
        }
        let Some(partner) = gift.partner.clone() else { return };
        let mut failures =
            self.partner_failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match outcome {
            Ok(_) => {
                failures.remove(&partner);
            }
            Err(PartnerFault::Failed) => {
                let entry = failures.entry(partner).or_insert((0, now));
                *entry = (entry.0.saturating_add(1), now);
            }
            Err(PartnerFault::Refused | PartnerFault::Ours(_)) => {}
        }
    }

    /// Whether the partner of `gift` is known not to deliver: marked so, or its endpoint
    /// failed several times in a row within the hour.
    pub(crate) fn partner_is_failing(&self, gift: &GiftRecord) -> bool {
        let Some(partner) = self.partner_of(gift) else { return true };
        partner.policy.unavailable
            || self
                .partner_failures
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&partner.id)
                .is_some_and(|(count, last)| {
                    *count >= FAILURES_BEFORE_NOTICE
                        && self.now().saturating_sub(*last) < FAILURE_MEMORY_SECS
                })
    }

    /// Where the card of `gift` leads when its partner serves its cards itself: the
    /// partner's `successor_url` with the code.
    pub(crate) fn successor_of(&self, gift: &GiftRecord, code: &GiftCode) -> Option<reqwest::Url> {
        let partner = self.partner_of(gift)?;
        let url = partner.successor_url.as_deref()?;
        if !partner.allows_url(url, self.config.dev_mode) {
            return None;
        }
        let mut target = reqwest::Url::parse(url).ok()?;
        target.query_pairs_mut().append_pair("ebc_code", &code.compact());
        Some(target)
    }

    /// The file a session for `gift` serves: a download link obtained from the partner
    /// right now, or a licence fetched from the store right now.
    async fn payload(&self, gift: &GiftRecord, claim: u32) -> Result<Payload, ClaimError> {
        match &gift.delivery {
            Delivery::PartnerFile { format, url } => {
                let resolved = self.request_partner_link(gift, url, *format, claim).await?;
                let extension = format.as_str();
                Ok(Payload {
                    size_bytes: resolved.link.size_bytes.unwrap_or(0),
                    media_type: format.media_type().to_owned(),
                    file_name: ascii_file_name(&gift.book.title, extension),
                    display_name: resolved
                        .link
                        .file_name
                        .clone()
                        .unwrap_or_else(|| display_file_name(&gift.book.title, extension)),
                    licence: None,
                    link: Some(resolved),
                })
            }
            Delivery::ResellerLicence { format, url } => {
                let licence = self.fetch_licence(gift, url, format, claim).await?;
                let extension = format.as_str();
                Ok(Payload {
                    size_bytes: licence.len() as u64,
                    media_type: format
                        .media_type()
                        .unwrap_or("application/octet-stream")
                        .to_owned(),
                    file_name: ascii_file_name(&gift.book.title, extension),
                    display_name: display_file_name(&gift.book.title, extension),
                    licence: Some(licence),
                    link: None,
                })
            }
            Delivery::ResellerRedirect { .. } => Err(ClaimError::NotAvailable),
        }
    }

    /// The activation page of a `reseller_redirect` gift with the signed parameters of
    /// `docs/api.md` §4.3. `None` when the partner is gone or no longer allows the stored
    /// URL: the target always comes from the gift and is checked again.
    pub(crate) fn activation_url(&self, gift: &GiftRecord, url: &str) -> Option<reqwest::Url> {
        let partner = self.partner_of(gift)?;
        if !partner.allows_url(url, self.config.dev_mode) {
            return None;
        }
        let redirect = Redirect {
            gift_id: gift.id.clone(),
            order_ref: gift.order_ref.clone().unwrap_or_default(),
            timestamp: self.now(),
        };
        redirect
            .signed_url(partner.keys.current(), &partner.id, &reqwest::Url::parse(url).ok()?)
            .ok()
    }

    /// Asks the partner's endpoint of `gift` for a link or a licence (`docs/api.md` §4.5):
    /// a `GET` with `ebc_gift`, `ebc_order` and `ebc_claim`, signed in its headers for this
    /// purpose, this host and this moment. Nothing about it is logged but the gift.
    async fn ask_partner(
        &self,
        gift: &GiftRecord,
        url: &str,
        purpose: Purpose,
        claim: u32,
    ) -> Result<reqwest::Response, PartnerFault> {
        let partner = self.partner_of(gift).ok_or(PartnerFault::Failed)?;
        if !partner.allows_url(url, self.config.dev_mode) {
            return Err(PartnerFault::Failed);
        }
        let mut target = reqwest::Url::parse(url).map_err(|_| PartnerFault::Failed)?;
        LinkRequest {
            gift_id: gift.id.clone(),
            order_ref: gift.order_ref.clone().unwrap_or_default(),
            claim,
        }
        .append_to(&mut target);
        let mut nonce = [0u8; 16];
        self.entropy.fill(&mut nonce).map_err(|e| PartnerFault::Ours(ClaimError::internal(e)))?;
        let signed_for = Request::target_of(&target);
        let request =
            Request::new(purpose, &partner.id, &signed_for, "GET", b"", self.now(), &nonce);
        let headers = Signer::Shared(partner.keys.current().clone())
            .sign(&request)
            .map_err(|e| PartnerFault::Ours(ClaimError::internal(e)))?;
        let failed = |error: OutboundError| {
            tracing::warn!(gift = %gift.id, partner = %partner.id, %error, "the partner did not answer");
            PartnerFault::Failed
        };
        let mut request = self
            .outbound
            .request(reqwest::Method::GET, target.as_str())
            .map_err(|error| failed(error.into()))?
            .header(
                reqwest::header::ACCEPT,
                if purpose == Purpose::LinkRequest { "application/json" } else { "*/*" },
            );
        for (name, value) in headers.pairs() {
            request = request.header(name, value);
        }
        request.send().await.map_err(|error| failed(error.into()))
    }

    /// Fetches the licence of a `reseller_licence` gift from the store. Only a licence
    /// document of the declared type, of at most 64 KiB, is accepted; it is held in memory
    /// for its session and never written to the disk.
    async fn fetch_licence(
        &self,
        gift: &GiftRecord,
        url: &str,
        format: &LicenceFormat,
        claim: u32,
    ) -> Result<Bytes, ClaimError> {
        let outcome = async {
            let mut response = self.ask_partner(gift, url, Purpose::LicenceRequest, claim).await?;
            if response.status() != reqwest::StatusCode::OK {
                tracing::warn!(gift = %gift.id, status = %response.status(), "the store refused the licence");
                return Err(fault_of(response.status()));
            }
            let body = read_capped(&mut response, MAX_LICENCE_BYTES).await.map_err(|error| {
                tracing::warn!(gift = %gift.id, %error, "no licence from the store");
                PartnerFault::Failed
            })?;
            if !is_licence(format, &body) {
                tracing::warn!(gift = %gift.id, "the store's answer is not a licence document");
                return Err(PartnerFault::Failed);
            }
            Ok(Bytes::from(body))
        }
        .await;
        self.note_partner_answer(gift, &outcome);
        Ok(outcome?)
    }

    /// Asks the partner of a `partner_file` gift for a download link (`docs/api.md`
    /// §4.5). The partner answers `200` with a [`PartnerFileLink`] as JSON, or `303` with
    /// the link in `Location`. The link must be valid and on one of the partner's
    /// `redirect_hosts`. No redirect is followed.
    async fn request_partner_link(
        &self,
        gift: &GiftRecord,
        url: &str,
        format: FileFormat,
        claim: u32,
    ) -> Result<ResolvedLink, ClaimError> {
        let outcome = self.resolve_partner_link(gift, url, format, claim).await;
        self.note_partner_answer(gift, &outcome);
        Ok(outcome?)
    }

    async fn resolve_partner_link(
        &self,
        gift: &GiftRecord,
        url: &str,
        format: FileFormat,
        claim: u32,
    ) -> Result<ResolvedLink, PartnerFault> {
        let partner = self.partner_of(gift).ok_or(PartnerFault::Failed)?;
        let unavailable = |reason: &str| {
            tracing::warn!(gift = %gift.id, partner = %partner.id, reason, "no download link from the partner");
            PartnerFault::Failed
        };
        let mut response = self.ask_partner(gift, url, Purpose::LinkRequest, claim).await?;
        let link = match response.status() {
            reqwest::StatusCode::SEE_OTHER => {
                let location = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| unavailable("303 without Location"))?;
                PartnerFileLink {
                    download_url: location.trim().to_owned(),
                    file_name: None,
                    media_type: None,
                    size_bytes: None,
                    sha256: None,
                    expires_at: None,
                }
            }
            status if status.is_success() => {
                let body = read_capped(&mut response, MAX_LINK_ANSWER_BYTES)
                    .await
                    .map_err(|_| unavailable("unreadable or too large an answer"))?;
                serde_json::from_slice::<PartnerFileLink>(&body)
                    .map_err(|_| unavailable("answer is not a download link"))?
            }
            status => {
                tracing::warn!(gift = %gift.id, %status, "the partner refused the file");
                return Err(fault_of(status));
            }
        };
        if let Err(error) = link.validate(format, self.now()) {
            tracing::warn!(gift = %gift.id, %error, "unusable download link from the partner");
            return Err(PartnerFault::Failed);
        }
        if !partner.allows_url(&link.download_url, self.config.dev_mode) {
            return Err(unavailable("download link outside the partner's redirect_hosts"));
        }
        let url = reqwest::Url::parse(&link.download_url)
            .map_err(|_| unavailable("download link is not a URL"))?;
        Ok(ResolvedLink { url, link })
    }

    /// Keeps a partner's download link for the session `key`, and forgets expired ones.
    fn cache_link(&self, key: &str, resolved: &ResolvedLink) {
        let now = self.now();
        let expires_at =
            resolved.link.expires_at.unwrap_or_else(|| now.saturating_add(LINK_DEFAULT_TTL_SECS));
        let mut links =
            self.partner_links.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        links.retain(|_, link| link.expires_at > now);
        links.insert(key.to_owned(), CachedLink { url: resolved.url.clone(), expires_at });
    }

    /// Drops the partner links and licences held for the sessions of a gift that ended.
    pub(crate) fn forget_links(&self, gift_id: &str) {
        // The keys are those of sessions: what no live session names is forgotten.
        let live = |key: &String| self.db.view(|db| db.sessions.contains_key(key));
        self.partner_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|key, _| live(key));
        self.licences
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|key, _| live(key));
        self.recent_pairs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(gift_id);
    }

    /// Where `GET /d/{session}/…` of a partner-file session sends the device: the link
    /// obtained for the session while it has [`LINK_REUSE_MARGIN_SECS`] left, else a
    /// fresh one from the partner.
    pub(crate) async fn partner_download(
        &self,
        key: &str,
        session: &SessionRecord,
    ) -> Result<reqwest::Url, ClaimError> {
        let now = self.now();
        // Before the link in hand too: a gift stopped a moment ago gives nothing.
        let gift = self.gift(&session.gift_id).ok_or(ClaimError::Gone(GiftStatus::Cancelled))?;
        if gift.status_at(now).is_gone() {
            return Err(ClaimError::Gone(gift.status_at(now)));
        }
        if self.is_suspended(&gift) {
            return Err(ClaimError::Suspended);
        }
        let cached = self
            .partner_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .filter(|link| link.expires_at.saturating_sub(now) >= LINK_REUSE_MARGIN_SECS)
            .map(|link| link.url.clone());
        if let Some(url) = cached {
            return Ok(url);
        }
        let Delivery::PartnerFile { format, url } = &gift.delivery else {
            return Err(ClaimError::NotAvailable);
        };
        if let Verdict::Blocked { retry_after_secs, .. } = self.claim_failures.check(&gift.id, now)
        {
            return Err(ClaimError::TooManyFailures(retry_after_secs));
        }
        // The link is counted before it is asked for, so that simultaneous requests cannot
        // get more than the session allows, and handed back when none came.
        let counted = self.db.update(|db| {
            let session = db.sessions.get_mut(key)?;
            (session.links < self.config.max_links_per_session).then(|| session.links += 1)
        })?;
        if counted.is_none() {
            return Err(ClaimError::LinksSpent);
        }
        match self.request_partner_link(&gift, url, *format, session.claim).await {
            Ok(resolved) => {
                self.cache_link(key, &resolved);
                Ok(resolved.url)
            }
            Err(error) => {
                self.db.update(|db| {
                    if let Some(session) = db.sessions.get_mut(key) {
                        session.links = session.links.saturating_sub(1);
                    }
                })?;
                Err(error)
            }
        }
    }

    /// The bytes of a `partner_file` gift, for a send-to-device e-mail: a fresh download
    /// link, then the file itself, in memory only, at most `EBC_SEND_MAX_MB`, checked
    /// against the size and SHA-256 the partner announced. Never written to disk.
    pub(crate) async fn partner_file_bytes(
        &self,
        gift: &GiftRecord,
        claim: u32,
    ) -> Result<(Vec<u8>, FileFormat), ClaimError> {
        let Delivery::PartnerFile { format, url } = &gift.delivery else {
            return Err(ClaimError::NotAvailable);
        };
        let resolved = self.request_partner_link(gift, url, *format, claim).await?;
        let limit = self.config.max_send_bytes;
        if resolved.link.size_bytes.is_some_and(|size| size > limit) {
            return Err(ClaimError::TooLargeToSend);
        }
        let failed = |reason: &str| {
            tracing::warn!(gift = %gift.id, reason, "the partner's file could not be fetched");
            ClaimError::StoreUnavailable
        };
        let mut response = match self
            .outbound
            .request(reqwest::Method::GET, resolved.url.as_str())
            .map_err(|_| failed("the link may not be fetched"))?
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => return Err(failed(&OutboundError::from(error).to_string())),
        };
        if response.status() != reqwest::StatusCode::OK {
            return Err(failed("the download link did not answer 200"));
        }
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let body = read_capped(&mut response, limit).await.map_err(|error| match error {
            OutboundError::TooLarge => ClaimError::TooLargeToSend,
            _ => failed("download cut off"),
        })?;
        if body.is_empty() {
            return Err(failed("empty file"));
        }
        if resolved.link.size_bytes.is_some_and(|size| size != body.len() as u64) {
            return Err(failed("size differs from the announced one"));
        }
        if resolved
            .link
            .sha256
            .as_deref()
            .is_some_and(|sha| !sha.eq_ignore_ascii_case(&codes::sha256_hex(&body)))
        {
            return Err(failed("SHA-256 differs from the announced one"));
        }
        Ok((body, *format))
    }

    /// Mints a download session for a `partner_file` or `reseller_licence` gift, `gift` as it
    /// was when the visitor's code was looked up.
    pub(crate) async fn open_session(
        &self,
        gift: &GiftRecord,
        device: DeviceClass,
    ) -> Result<Ticket, ClaimError> {
        let claim = self.begin_claim(gift)?;
        let payload = self.payload(gift, claim.number).await?;
        let token = codes::random_hex(self.entropy.as_ref(), 16).map_err(ClaimError::internal)?;
        let expires_at = self.now().saturating_add(self.config.session_ttl_secs);
        let session = SessionRecord {
            gift_id: gift.id.clone(),
            claim: claim.number,
            links: 1,
            file_name: payload.file_name.clone(),
            display_name: payload.display_name,
            media_type: payload.media_type,
            sha256: payload.licence.as_deref().map(codes::sha256_hex).unwrap_or_default(),
            size_bytes: payload.size_bytes,
            expires_at,
            device: device.as_str().to_owned(),
            partner_file: payload.link.is_some(),
        };
        let key = codes::token_hash(&token);
        // In memory before the session exists, so that the session never lacks them.
        if let Some(licence) = payload.licence {
            let mut licences =
                self.licences.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = self.now();
            licences.retain(|_, (_, until)| *until > now);
            licences.insert(key.clone(), (licence, expires_at));
        }
        if let Some(resolved) = &payload.link {
            self.cache_link(&key, resolved);
        }
        self.complete_claim(claim, ClaimKind::Session, device, |db| {
            db.sessions.insert(key, session);
        })?;
        Ok(Ticket { token, file_name: payload.file_name })
    }

    /// The licence of the session `key`, if the process still holds it.
    pub(crate) fn licence_of(&self, key: &str) -> Option<Bytes> {
        self.licences
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(key)
            .map(|(bytes, _)| bytes.clone())
    }

    /// Counts a press of a button that writes, per gift and per client network: whoever
    /// holds one card cannot keep the service busy.
    pub(crate) fn admit_press(&self, gift: &GiftRecord, client: &str) -> Result<(), ClaimError> {
        let now = self.now();
        let window = crate::rate::WINDOW_SECS;
        self.pace
            .admit(&format!("press-gift:{}", gift.id), PRESSES_PER_GIFT, window, now)
            .and_then(|()| {
                self.pace.admit(&format!("press:{client}"), PRESSES_PER_CLIENT, window, now)
            })
            .map_err(ClaimError::TooManyPresses)
    }

    /// Counts the press of `redeem` on a `reseller_redirect` gift and returns where to
    /// send the browser. Pressed again within [`PRESS_MEMORY_SECS`] it is the same claim: a
    /// fresh signature, but nothing counted, logged or written.
    pub(crate) fn redeem_redirect(
        &self,
        gift: &GiftRecord,
        device: DeviceClass,
    ) -> Result<reqwest::Url, ClaimError> {
        let Delivery::ResellerRedirect { url } = &gift.delivery else {
            return Err(ClaimError::NotAvailable);
        };
        let now = self.now();
        let recent = |entries: &HashMap<String, (String, i64)>| {
            entries.get(&gift.id).is_some_and(|(hash, at)| {
                *hash == gift.code_hash && (0..PRESS_MEMORY_SECS).contains(&(now - at))
            })
        };
        let lock =
            || self.recent_redirects.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let target = self.activation_url(gift, url).ok_or(ClaimError::StoreUnavailable)?;
        if recent(&lock()) {
            self.check_claimable(gift)?;
            return Ok(target);
        }
        let claim = self.begin_claim(gift)?;
        self.complete_claim(claim, ClaimKind::Redirect, device, |_| {})?;
        let mut entries = lock();
        entries.retain(|_, (_, at)| (0..PRESS_MEMORY_SECS).contains(&(now - *at)));
        entries.insert(gift.id.clone(), (gift.code_hash.clone(), now));
        Ok(target)
    }

    /// Creates the pair code of a gift, replacing any earlier one. Asked again within
    /// [`PRESS_MEMORY_SECS`], the same code is shown while nobody used it.
    pub(crate) fn create_pair(&self, gift: &GiftRecord) -> Result<(PairCode, i64), ClaimError> {
        if matches!(gift.delivery, Delivery::ResellerRedirect { .. }) {
            return Err(ClaimError::NotAvailable);
        }
        self.check_claimable(gift)?;
        let now = self.now();
        let lock = || self.recent_pairs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let hash_of = |code: &PairCode| {
            codes::pair_code_hash(self.config.code_keys.current().as_bytes(), code)
        };
        let recent = lock().get(&gift.id).copied();
        if let Some((code, expires_at, at)) = recent
            && (0..PRESS_MEMORY_SECS).contains(&(now - at))
            && self.db.view(|db| db.pairs.contains_key(&hash_of(&code)))
        {
            return Ok((code, expires_at));
        }
        let expires_at = now.saturating_add(self.config.pair_ttl_secs);
        for _ in 0..8 {
            let code =
                codes::random_pair_code(self.entropy.as_ref()).map_err(ClaimError::internal)?;
            let hash = hash_of(&code);
            let inserted = self.db.update(|db| {
                db.pairs.retain(|_, pair| pair.expires_at > now && pair.gift_id != gift.id);
                // The code of the card was replaced while the page was open.
                if db.gifts.get(&gift.id).is_none_or(|g| g.code_hash != gift.code_hash) {
                    return Err(ClaimError::Gone(GiftStatus::Reissued));
                }
                if db.pairs.contains_key(&hash) {
                    return Ok(false);
                }
                db.pairs.insert(hash, PairRecord { gift_id: gift.id.clone(), expires_at });
                Ok(true)
            })??;
            if inserted {
                let mut entries = lock();
                entries.retain(|_, (_, _, at)| (0..PRESS_MEMORY_SECS).contains(&(now - *at)));
                entries.insert(gift.id.clone(), (code, expires_at, now));
                return Ok((code, expires_at));
            }
        }
        Err(ClaimError::internal("could not draw an unused pair code"))
    }

    /// Consumes a pair code: the gift it stood for, once, if it is still valid. Read in the
    /// same transaction, so that a code replaced afterwards ends the claim.
    pub(crate) fn take_pair(&self, code: &PairCode) -> Result<Option<GiftRecord>, StoreError> {
        // A pair code lives 15 minutes: one issued just before a rotation of the code
        // secret is simply asked for again.
        let hash = codes::pair_code_hash(self.config.code_keys.current().as_bytes(), code);
        let now = self.now();
        if !self.db.view(|db| db.pairs.contains_key(&hash)) {
            return Ok(None);
        }
        let taken = self.db.update(|db| {
            let pair = db.pairs.remove(&hash).filter(|pair| pair.expires_at > now)?;
            db.gifts.get(&pair.gift_id).cloned()
        })?;
        Ok(taken.map(|gift| self.presentable(gift)))
    }

    /// Attaches a stored file (cover, card PDF) to a gift; the previous one is deleted.
    /// `declared`, when given with a cover, replaces the rights basis and the credit
    /// declared for it. Refused over the partner's storage quota, and for a cover it has
    /// withdrawn.
    pub(crate) async fn attach_blob(
        &self,
        gift_id: &str,
        blob: BlobRef,
        bytes: Bytes,
        cover: bool,
        declared: (Option<crate::card::CoverRights>, Option<String>),
    ) -> Result<(), ApiError> {
        let sha256 = blob.sha256.clone();
        let now = self.now();
        self.put_blob(&sha256, bytes.clone()).await?;
        let outcome = self.db.update(|db| -> Result<(), ApiError> {
            let missing = || ApiError::not_found("no such gift");
            let gift = db.gifts.get(gift_id).ok_or_else(missing)?;
            let partner = gift.partner.clone().unwrap_or_default();
            let isbn = gift.book.isbn13.as_ref().map(ebc_isbn::Isbn13::to_plain);
            let withdrawn = isbn.is_some_and(|isbn| db.cover_withdrawn(&partner, &isbn));
            if cover && (withdrawn || gift.cover_refused) {
                return Err(ApiError::conflict(
                    "cover_withdrawn",
                    "the cover of this book was withdrawn: the card stays typographic",
                ));
            }
            let replaced = if cover { &gift.cover } else { &gift.card_pdf };
            let held: u64 = db
                .gifts
                .values()
                .filter(|g| g.partner.as_deref() == Some(partner.as_str()))
                .flat_map(|g| g.cover.iter().chain(g.card_pdf.iter()))
                .map(|b| b.size_bytes)
                .sum::<u64>()
                .saturating_sub(replaced.as_ref().map_or(0, |b| b.size_bytes));
            let quota_bytes = self.config.partner(&partner).map_or(0, |p| p.policy.storage_bytes);
            if held.saturating_add(blob.size_bytes) > quota_bytes {
                return Err(quota("storage_mb"));
            }
            let gift = db.gifts.get_mut(gift_id).ok_or_else(missing)?;
            if cover {
                let (rights, credit) = declared;
                gift.cover_rights = rights.unwrap_or(gift.cover_rights);
                gift.cover_credit = credit.or(gift.cover_credit.take());
            } else {
                gift.card_pdf_at = Some(now);
            }
            let slot = if cover { &mut gift.cover } else { &mut gift.card_pdf };
            let previous = slot.replace(blob).map(|blob| blob.sha256);
            db.released.extend(previous);
            Ok(())
        });
        if !matches!(outcome, Ok(Ok(()))) {
            self.db.delete_unused_blobs(&[sha256]);
            return outcome?;
        }
        // Again, now that the gift protects the file (see `delete_unused_blobs`).
        self.put_blob(&sha256, bytes).await
    }
}
