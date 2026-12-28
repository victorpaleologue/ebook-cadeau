//! The redemption pages (`docs/api.md` §2): home, help, the gift page and its actions,
//! pairing. No JavaScript, no cookie; every answer is a page or a `303`.

use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use ebc_i18n::{Msg, t};
use ebc_model::{CodeError, Delivery, GiftCode, GiftStatus, Locale, PairCode};
use serde::Deserialize;

use super::{Visitor, html, see_other, with_retry_after};
use crate::config::Partner;
use crate::device::DeviceClass;
use crate::mail;
use crate::names::ascii_file_name;
use crate::pages::{self, Chrome, GiftView, SendView};
use crate::rate::Verdict;
use crate::sends::{Budgets, Refusal, Sending};
use crate::service::{ClaimError, ClaimKind, CodeLookup};
use crate::state::AppState;
use crate::store::GiftRecord;
use crate::text::{S, s, sf};

/// Longest typed code echoed back into the form.
const MAX_ECHO_CHARS: usize = 64;

/// Query parameters of the pages.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct PageQuery {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    device: Option<String>,
}

/// Fields of the forms the pages post. All optional: a missing or unreadable body is
/// treated as an empty form.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct ActionForm {
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    opds: Option<String>,
    #[serde(default)]
    device_email: Option<String>,
    #[serde(default)]
    p: Option<String>,
}

type PostedForm = Result<Form<ActionForm>, FormRejection>;

fn form_of(posted: PostedForm) -> ActionForm {
    posted.map(|Form(form)| form).unwrap_or_default()
}

/// "Try again in n min." for a `Retry-After` in seconds.
fn wait_text(locale: Locale, retry_after_secs: u64) -> String {
    sf(locale, S::WaitMinutes, &[("minutes", &retry_after_secs.div_ceil(60).max(1).to_string())])
}

/// The `429` page.
fn too_many(chrome: Chrome<'_>, retry_after_secs: u64, pair: bool) -> Response {
    let errors = [
        t(chrome.locale, Msg::ErrorTooManyAttempts).to_owned(),
        wait_text(chrome.locale, retry_after_secs),
    ];
    let page =
        if pair { pages::pair_form(chrome, &errors) } else { pages::home(chrome, &errors, None) };
    with_retry_after(html(StatusCode::TOO_MANY_REQUESTS, page, None), retry_after_secs)
}

/// The lines of the `404` page for an unknown code, given the attempts left.
fn unknown_lines(locale: Locale, first: &str, remaining: Option<u32>) -> Vec<String> {
    let mut lines = vec![first.to_owned()];
    if let Some(left) = remaining {
        lines.push(sf(locale, S::AttemptsLeft, &[("count", &left.to_string())]));
        if left == 0 {
            lines.push(wait_text(locale, crate::rate::WINDOW_SECS.unsigned_abs()));
        }
    }
    lines
}

/// Parses what a recipient typed or pasted: a code, or a whole claim URL (with or without
/// its scheme). The same rule as the web app's code field ([`GiftCode::parse_typed`]).
fn parse_code(raw: &str) -> Result<GiftCode, CodeError> {
    GiftCode::parse_typed(raw)
}

/// The `400` page for a mistyped code: not an attempt, says so.
fn typo(chrome: Chrome<'_>, error: &CodeError, raw: &str) -> Response {
    let locale = chrome.locale;
    let first = match error {
        CodeError::Check => t(locale, Msg::ErrorCodeTypo),
        _ => s(locale, S::CodeFormat),
    };
    let echo: String = raw.chars().filter(|c| !c.is_control()).take(MAX_ECHO_CHARS).collect();
    let errors = [first.to_owned(), s(locale, S::NotCounted).to_owned()];
    html(StatusCode::BAD_REQUEST, pages::home(chrome, &errors, Some(&echo)), None)
}

/// Finds the gift a typed code stands for, or the page that says why there is none:
/// `429` when the client is out of attempts (nothing is looked up), `400` for a typo (not
/// counted), `410` for a voided, cancelled or expired code, `404` for an unknown one
/// (counted, with the attempts left).
fn resolve(
    state: &AppState,
    visitor: &Visitor,
    raw: &str,
    device: Option<&str>,
) -> Result<(GiftRecord, GiftCode), Box<Response>> {
    let now = state.now();
    let chrome = visitor.chrome(state, visitor.locale(), device);
    if let Verdict::Blocked { retry_after_secs, .. } =
        state.code_limiter.check(&visitor.client, now)
    {
        return Err(Box::new(too_many(chrome, retry_after_secs, false)));
    }
    let code = parse_code(raw).map_err(|error| Box::new(typo(chrome, &error, raw)))?;
    let gone = |chrome: Chrome<'_>, text: &str| {
        let title = t(chrome.locale, Msg::RedeemTitle);
        Box::new(html(
            StatusCode::GONE,
            pages::message(chrome, title, &[text.to_owned()], None),
            None,
        ))
    };
    match state.lookup_code(&code) {
        CodeLookup::Gift(gift) => {
            let chrome = visitor.chrome(state, gift.locale, device);
            match gift.status_at(now) {
                GiftStatus::Cancelled => Err(gone(chrome, t(chrome.locale, Msg::ErrorGiftRevoked))),
                GiftStatus::Expired => Err(gone(chrome, t(chrome.locale, Msg::ErrorGiftExpired))),
                GiftStatus::Reissued => Err(gone(chrome, s(chrome.locale, S::Reissued))),
                // The partner serves its cards itself — but not one it has suspended.
                _ if state.is_suspended(&gift) => Ok((*gift, code)),
                _ => match state.successor_of(&gift, &code) {
                    Some(url) => Err(Box::new(see_other(url.as_str()))),
                    None => Ok((*gift, code)),
                },
            }
        }
        CodeLookup::Voided => Err(gone(chrome, s(chrome.locale, S::Reissued))),
        CodeLookup::Unknown => match state.code_limiter.record_failure(&visitor.client, now) {
            Verdict::Blocked { retry_after_secs, .. } => {
                Err(Box::new(too_many(chrome, retry_after_secs, false)))
            }
            Verdict::Allowed { remaining } => {
                let lines = unknown_lines(
                    chrome.locale,
                    t(chrome.locale, Msg::ErrorCodeUnknown),
                    remaining,
                );
                Err(Box::new(html(StatusCode::NOT_FOUND, pages::home(chrome, &lines, None), None)))
            }
        },
    }
}

/// The origin (`scheme://host[:port]`) of a URL.
fn origin_of(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    Some(match parsed.port() {
        Some(port) => format!("{}://{host}:{port}", parsed.scheme()),
        None => format!("{}://{host}", parsed.scheme()),
    })
}

/// The `form-action` sources for the download hosts of `partners`: a form that claims a
/// `partner_file` ends, through redirects, on the partner's download link, and browsers
/// check every hop of a form's redirect chain against `form-action`. Each
/// `redirect_hosts` entry becomes `https://host[:port]` (in development also `http`, and
/// any port when the entry names none, as the allow-list then does); entries that are not
/// a plain host name or IPv4 address (with an optional port) are left out.
pub(crate) fn download_sources<'a>(
    partners: impl IntoIterator<Item = &'a Partner>,
    development: bool,
) -> String {
    let mut sources: Vec<String> = Vec::new();
    for partner in partners {
        for entry in &partner.redirect_hosts {
            let entry = entry.trim().to_ascii_lowercase();
            let (host, port) = match entry.rsplit_once(':') {
                Some((host, port))
                    if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    (host.to_owned(), format!(":{port}"))
                }
                _ => (entry.clone(), if development { ":*".to_owned() } else { String::new() }),
            };
            let plain = !host.is_empty()
                && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
            if !plain {
                continue;
            }
            let schemes: &[&str] = if development { &["http", "https"] } else { &["https"] };
            for scheme in schemes {
                let source = format!("{scheme}://{host}{port}");
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
        }
    }
    sources.join(" ")
}

/// The `form-action` sources of the pair form (`/e`): the gift is not known before the
/// code is typed, so the download hosts of every partner.
fn pair_sources(state: &AppState) -> Option<String> {
    let partners = &state.config.partners;
    Some(download_sources(partners, state.config.dev_mode)).filter(|s| !s.is_empty())
}

/// The `form-action` sources of the code form: a typed code may lead, through redirects,
/// to a partner that serves its cards itself (`successor_url`).
fn home_sources(state: &AppState) -> Option<String> {
    let successors = state.config.partners.iter().filter(|p| p.successor_url.is_some());
    Some(download_sources(successors, state.config.dev_mode)).filter(|s| !s.is_empty())
}

/// Whether this gift may be sent to a device: mail is configured, the partner may use it
/// and the gift does not exclude it.
fn may_send(state: &AppState, gift: &GiftRecord) -> bool {
    state.config.smtp_url.is_some()
        && !state.config.send_domains.is_empty()
        && gift.allow_send
        && state.partner_of(gift).is_some_and(|p| p.policy.send_to_device)
}

/// What to say when the partner of `gift` does not deliver: plainly, with its name and its
/// customer service.
pub(crate) fn unavailable_text(state: &AppState, gift: &GiftRecord, locale: Locale) -> String {
    let partner = state.partner_of(gift);
    pages::partner_unavailable(
        locale,
        partner.map_or("", |p| p.display_name()),
        partner.and_then(|p| p.customer_contact.as_deref()),
    )
}

/// Renders the gift page with `status`.
fn gift_response(
    state: &AppState,
    visitor: &Visitor,
    gift: &GiftRecord,
    code: &GiftCode,
    device: Option<&str>,
    status: StatusCode,
    notices: &[String],
) -> Response {
    let now = state.now();
    let chrome = visitor.chrome(state, gift.locale, device);
    let partner = state.partner_of(gift);
    let store_origin = match &gift.delivery {
        Delivery::ResellerRedirect { url } => {
            let development = state.config.dev_mode;
            partner.filter(|p| p.allows_url(url, development)).and_then(|_| origin_of(url))
        }
        _ => None,
    };
    let form_action = match &gift.delivery {
        Delivery::ResellerRedirect { .. } => store_origin.clone(),
        Delivery::PartnerFile { .. } => {
            let development = state.config.dev_mode;
            partner.map(|p| download_sources([p], development)).filter(|s| !s.is_empty())
        }
        Delivery::ResellerLicence { .. } => None,
    };
    let send = may_send(state, gift).then(|| SendView {
        from: &state.config.send_from,
        domains: state
            .config
            .send_domains
            .iter()
            .map(|d| format!("@{d}"))
            .collect::<Vec<_>>()
            .join(", "),
    });
    let view = GiftView {
        chrome,
        gift,
        code,
        status: gift.status_at(now),
        revealed: gift.is_revealed_at(now),
        store_name: partner.map_or("", |p| p.display_name()),
        store_home: store_origin.as_ref().map(|origin| format!("{origin}/")),
        send,
        suspended: state.is_suspended(gift),
        unavailable: partner.is_none_or(|p| p.policy.unavailable),
        failing: state.partner_is_failing(gift),
        contact: partner.and_then(|p| p.customer_contact.as_deref()),
        partner_id: partner.map(|p| p.id.as_str()),
        notices,
    };
    html(status, pages::gift(&view), form_action.as_deref())
}

/// Why a gift that is gone is gone.
fn gone_text(locale: Locale, status: GiftStatus) -> String {
    match status {
        GiftStatus::Expired => t(locale, Msg::ErrorGiftExpired),
        GiftStatus::Reissued => s(locale, S::Reissued),
        _ => t(locale, Msg::ErrorGiftRevoked),
    }
    .to_owned()
}

/// The page for a claim that could not go ahead.
fn claim_failed(
    state: &AppState,
    visitor: &Visitor,
    gift_id: &str,
    code: &GiftCode,
    device: Option<&str>,
    error: &ClaimError,
) -> Response {
    let Some(gift) = state.gift(gift_id) else {
        let chrome = visitor.chrome(state, visitor.locale(), device);
        let page = pages::message(
            chrome,
            t(chrome.locale, Msg::RedeemTitle),
            &[t(chrome.locale, Msg::ErrorGiftRevoked).to_owned()],
            None,
        );
        return html(StatusCode::GONE, page, None);
    };
    let locale = gift.locale;
    let chrome = visitor.chrome(state, locale, device);
    let mut notices = Vec::new();
    match error {
        ClaimError::Gone(status) => {
            let title = t(locale, Msg::RedeemTitle);
            let page = pages::message(chrome, title, &[gone_text(locale, *status)], None);
            return html(StatusCode::GONE, page, None);
        }
        // The page itself says why: the reveal date, that the limit is reached, that the
        // gift is suspended or its partner unavailable.
        ClaimError::NotRevealed
        | ClaimError::Exhausted
        | ClaimError::Suspended
        | ClaimError::PartnerUnavailable => {}
        ClaimError::StoreUnavailable => notices.push(unavailable_text(state, &gift, locale)),
        ClaimError::TooManyFailures(seconds) => {
            notices.push(unavailable_text(state, &gift, locale));
            notices.push(wait_text(locale, *seconds));
        }
        ClaimError::TooManyPresses(seconds) => notices.push(wait_text(locale, *seconds)),
        ClaimError::NotAvailable => notices.push(s(locale, S::NotAvailable).to_owned()),
        ClaimError::TooLargeToSend => notices.push(s(locale, S::SendTooLarge).to_owned()),
        ClaimError::SendLimit => notices.push(s(locale, S::SendLimit).to_owned()),
        ClaimError::LinksSpent => notices.push(s(locale, S::SessionExpired).to_owned()),
        ClaimError::Busy | ClaimError::Storage => notices.push(s(locale, S::TryAgain).to_owned()),
        ClaimError::Internal => notices.push(t(locale, Msg::ErrorGeneric).to_owned()),
    }
    let response = gift_response(state, visitor, &gift, code, device, error.status(), &notices);
    match error.retry_after() {
        Some(seconds) => with_retry_after(response, seconds),
        None => response,
    }
}

/// `GET /`.
pub(crate) async fn home(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<PageQuery>,
) -> Response {
    let chrome = visitor.chrome(&state, visitor.locale(), query.device.as_deref());
    html(StatusCode::OK, pages::home(chrome, &[], None), home_sources(&state).as_deref())
}

/// `GET /aide`.
pub(crate) async fn help(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<PageQuery>,
) -> Response {
    let chrome = visitor.chrome(&state, visitor.locale(), query.device.as_deref());
    html(StatusCode::OK, pages::help(chrome), None)
}

/// `GET /k?code=…`: normalises the typed code and redirects to its gift page.
pub(crate) async fn code_query(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<PageQuery>,
) -> Response {
    let chrome = visitor.chrome(&state, visitor.locale(), query.device.as_deref());
    let raw = query.code.as_deref().map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return see_other(&chrome_link(chrome, "/"));
    }
    if let Verdict::Blocked { retry_after_secs, .. } =
        state.code_limiter.check(&visitor.client, state.now())
    {
        return too_many(chrome, retry_after_secs, false);
    }
    match parse_code(raw) {
        Ok(code) => see_other(&chrome_link(chrome, &format!("/k/{}", code.compact()))),
        Err(error) => typo(chrome, &error, raw),
    }
}

/// `path` with the explicitly chosen device, if any.
fn chrome_link(chrome: Chrome<'_>, path: &str) -> String {
    match chrome.chosen.and_then(DeviceClass::choice) {
        Some(choice) => format!("{path}?device={choice}"),
        None => path.to_owned(),
    }
}

/// `GET /k/{code}` (and `/K/{code}`): the gift page.
pub(crate) async fn gift_page(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(raw): Path<String>,
    Query(query): Query<PageQuery>,
) -> Response {
    let device = query.device.as_deref();
    match resolve(&state, &visitor, &raw, device) {
        Ok((gift, code)) => {
            gift_response(&state, &visitor, &gift, &code, device, StatusCode::OK, &[])
        }
        Err(page) => *page,
    }
}

/// `POST /k/{code}/download`: mints a download session and redirects to the file (or,
/// with `opds=1`, to the OPDS feed of the session).
pub(crate) async fn download(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(raw): Path<String>,
    posted: PostedForm,
) -> Response {
    let form = form_of(posted);
    let device = form.device.as_deref();
    let (gift, code) = match resolve(&state, &visitor, &raw, device) {
        Ok(found) => found,
        Err(page) => return *page,
    };
    if !matches!(gift.delivery, Delivery::PartnerFile { .. }) {
        return claim_failed(&state, &visitor, &gift.id, &code, device, &ClaimError::NotAvailable);
    }
    let chrome = visitor.chrome(&state, gift.locale, device);
    match state.open_session(&gift, chrome.device).await {
        Ok(ticket) if form.opds.as_deref() == Some("1") => {
            see_other(&format!("/o/{}/catalog.xml", ticket.token))
        }
        Ok(ticket) => see_other(&ticket.download_path()),
        Err(error) => claim_failed(&state, &visitor, &gift.id, &code, device, &error),
    }
}

/// `POST /k/{code}/redeem`: to the store with signed parameters (`reseller_redirect`), or
/// to a download session serving the licence (`reseller_licence`).
pub(crate) async fn redeem(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(raw): Path<String>,
    posted: PostedForm,
) -> Response {
    let form = form_of(posted);
    let device = form.device.as_deref();
    let (gift, code) = match resolve(&state, &visitor, &raw, device) {
        Ok(found) => found,
        Err(page) => return *page,
    };
    let outcome = match &gift.delivery {
        Delivery::ResellerRedirect { .. } => {
            let chrome = visitor.chrome(&state, gift.locale, device);
            state
                .admit_press(&gift, &visitor.client)
                .and_then(|()| state.redeem_redirect(&gift, chrome.device))
                .map(|url| url.to_string())
        }
        Delivery::ResellerLicence { .. } => {
            let chrome = visitor.chrome(&state, gift.locale, device);
            state.open_session(&gift, chrome.device).await.map(|ticket| ticket.download_path())
        }
        Delivery::PartnerFile { .. } => Err(ClaimError::NotAvailable),
    };
    match outcome {
        Ok(location) => see_other(&location),
        Err(error) => claim_failed(&state, &visitor, &gift.id, &code, device, &error),
    }
}

/// `POST /k/{code}/pair`: creates the pair code and shows it.
pub(crate) async fn pair(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(raw): Path<String>,
    posted: PostedForm,
) -> Response {
    let form = form_of(posted);
    let device = form.device.as_deref();
    let (gift, code) = match resolve(&state, &visitor, &raw, device) {
        Ok(found) => found,
        Err(page) => return *page,
    };
    match state.admit_press(&gift, &visitor.client).and_then(|()| state.create_pair(&gift)) {
        Ok((pair, expires_at)) => {
            let chrome = visitor.chrome(&state, gift.locale, device);
            let page = pages::pair_created(
                chrome,
                &code,
                &pair.grouped(),
                expires_at,
                state.config.pair_ttl_secs,
            );
            html(StatusCode::OK, page, None)
        }
        Err(error) => claim_failed(&state, &visitor, &gift.id, &code, device, &error),
    }
}

/// `GET /e`: the pair-code form, on the e-reader.
pub(crate) async fn pair_form(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<PageQuery>,
) -> Response {
    let chrome = visitor.chrome(&state, visitor.locale(), query.device.as_deref());
    html(StatusCode::OK, pages::pair_form(chrome, &[]), pair_sources(&state).as_deref())
}

/// `POST /e`: validates the pair code and redirects to the file. Wrong codes count
/// against the per-client and the global failure budgets.
pub(crate) async fn pair_submit(
    State(state): State<AppState>,
    visitor: Visitor,
    posted: PostedForm,
) -> Response {
    let form = form_of(posted);
    let device = form.device.as_deref();
    let chrome = visitor.chrome(&state, visitor.locale(), device);
    let locale = chrome.locale;
    let now = state.now();
    let sources = pair_sources(&state);
    let html = |status, body| html(status, body, sources.as_deref());
    if let Verdict::Blocked { retry_after_secs, .. } =
        state.code_limiter.check(&visitor.client, now)
    {
        return too_many(chrome, retry_after_secs, true);
    }
    let Ok(code) = PairCode::parse(form.p.as_deref().unwrap_or("")) else {
        let errors = [s(locale, S::PairFormat).to_owned(), s(locale, S::NotCounted).to_owned()];
        return html(StatusCode::BAD_REQUEST, pages::pair_form(chrome, &errors));
    };
    // Pair codes are 6 letters (about 26 bits) against 47.5 bits for gift codes: while
    // the global budget is spent, nobody's pair code is looked up, not even from a
    // network that never failed (the gift code typed on the e-reader still works).
    if let Some(retry_after_secs) = state.code_limiter.global_exhausted(now) {
        return too_many(chrome, retry_after_secs, true);
    }
    let gift = match state.take_pair(&code) {
        Ok(Some(gift)) => gift,
        Ok(None) => {
            return match state.code_limiter.record_failure(&visitor.client, now) {
                Verdict::Blocked { retry_after_secs, .. } => {
                    too_many(chrome, retry_after_secs, true)
                }
                Verdict::Allowed { remaining } => {
                    let lines = unknown_lines(locale, s(locale, S::PairUnknown), remaining);
                    html(StatusCode::NOT_FOUND, pages::pair_form(chrome, &lines))
                }
            };
        }
        Err(error) => {
            tracing::error!(%error, "pair code lookup failed");
            let errors = [t(locale, Msg::ErrorGeneric).to_owned()];
            return html(StatusCode::INTERNAL_SERVER_ERROR, pages::pair_form(chrome, &errors));
        }
    };
    match state.open_session(&gift, chrome.device).await {
        Ok(ticket) => see_other(&ticket.download_path()),
        Err(error) => {
            let text = match error {
                ClaimError::StoreUnavailable
                | ClaimError::PartnerUnavailable
                | ClaimError::TooManyFailures(_) => unavailable_text(&state, &gift, locale),
                ClaimError::Suspended => s(locale, S::Suspended).to_owned(),
                ClaimError::Exhausted => s(locale, S::Exhausted).to_owned(),
                ClaimError::Busy | ClaimError::Storage => s(locale, S::TryAgain).to_owned(),
                ClaimError::Gone(status) => gone_text(locale, status),
                _ => t(locale, Msg::ErrorGeneric).to_owned(),
            };
            html(error.status(), pages::pair_form(chrome, &[text]))
        }
    }
}

/// `POST /k/{code}/send`: e-mails the partner's file to a device address. The file is
/// fetched from the partner's download link into memory (at most `EBC_SEND_MAX_MB`) and
/// never stored. Limits: [`crate::sends`].
pub(crate) async fn send(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(raw): Path<String>,
    posted: PostedForm,
) -> Response {
    let form = form_of(posted);
    let device = form.device.as_deref();
    let (gift, code) = match resolve(&state, &visitor, &raw, device) {
        Ok(found) => found,
        Err(page) => return *page,
    };
    let chrome = visitor.chrome(&state, gift.locale, device);
    let locale = chrome.locale;
    let title = t(locale, Msg::SendToEreaderCta);
    let result = |status: StatusCode, text: &str, ok: bool| {
        html(status, pages::send_result(chrome, &code, title, text, ok), None)
    };

    let (Some(smtp_url), Delivery::PartnerFile { .. }, true) =
        (&state.config.smtp_url, &gift.delivery, may_send(&state, &gift))
    else {
        return claim_failed(&state, &visitor, &gift.id, &code, device, &ClaimError::NotAvailable);
    };
    let Some(to) = mail::parse_device_address(
        form.device_email.as_deref().unwrap_or(""),
        &state.config.send_domains,
    ) else {
        let domains = state
            .config
            .send_domains
            .iter()
            .map(|d| format!("@{d}"))
            .collect::<Vec<_>>()
            .join(", ");
        return result(
            StatusCode::BAD_REQUEST,
            &sf(locale, S::SendBadAddress, &[("domains", &domains)]),
            false,
        );
    };
    let fail = |error: &ClaimError| claim_failed(&state, &visitor, &gift.id, &code, device, error);
    // The claim and the sending are reserved before anything is awaited: simultaneous
    // requests cannot all pass a limit. Both are handed back if the mail does not leave.
    let claim = match state.begin_claim(&gift) {
        Ok(claim) => claim,
        Err(error) => return fail(&error),
    };
    let now = state.now();
    if gift.sends.iter().filter(|at| now.saturating_sub(**at) < 86_400).count()
        >= crate::sends::PER_GIFT
    {
        return fail(&ClaimError::SendLimit);
    }
    let partner = state.partner_of(&gift);
    let admission = state.sends.admit(
        &Sending {
            address: to.as_ref(),
            gift: &gift.id,
            client: &visitor.client,
            partner: partner.map_or("", |p| p.id.as_str()),
        },
        Budgets {
            per_address: state.config.sends_per_address_per_day as usize,
            per_partner: partner.map_or(0, |p| p.policy.sends_per_day as usize),
            global: state.config.sends_global_per_day as usize,
        },
        now,
    );
    let admission = match admission {
        Ok(admission) => admission,
        Err(Refusal::Spent) => return fail(&ClaimError::SendLimit),
        Err(Refusal::Busy) => return fail(&ClaimError::Busy),
    };
    let (bytes, format) = match state.partner_file_bytes(&gift, claim.number).await {
        Ok(fetched) => fetched,
        Err(error) => {
            let text = match error {
                ClaimError::TooLargeToSend => s(locale, S::SendTooLarge).to_owned(),
                _ => unavailable_text(&state, &gift, locale),
            };
            return result(error.status(), &text, false);
        }
    };
    let file_name = ascii_file_name(&gift.book.title, format.as_str());
    let Ok(message_token) = crate::codes::random_hex(state.entropy.as_ref(), 16) else {
        return result(StatusCode::INTERNAL_SERVER_ERROR, t(locale, Msg::ErrorGeneric), false);
    };
    // Send-to-PocketBook only takes short ASCII names without commas; a Kindle shows the
    // title from the file itself. The URL name already has that shape.
    let subject =
        file_name.rsplit_once('.').map_or(file_name.as_str(), |(stem, _)| stem).to_owned();
    let outgoing = mail::Outgoing {
        smtp_url,
        from: &state.config.send_from,
        to,
        subject,
        text: sf(locale, S::MailBody, &[("title", &gift.book.title)]),
        attachment_name: file_name.clone(),
        media_type: format.media_type(),
        bytes,
        now_unix: state.now(),
        message_token,
    };
    // The mail cannot be called back: was the card stopped or replaced meanwhile?
    if let Err(error) = state.check_pending(&claim) {
        return fail(&error);
    }
    let timeout = std::time::Duration::from_millis(state.config.outbound_timeout_ms.max(1));
    if let Err(error) = mail::send(outgoing, timeout).await {
        // Only the kind of failure is logged: SMTP error texts may quote the address.
        tracing::warn!(gift = %gift.id, kind = error.kind(), "send-to-device failed");
        return result(StatusCode::BAD_GATEWAY, s(locale, S::SendFailed), false);
    }
    admission.delivered();
    if let Err(error) = state.complete_claim(claim, ClaimKind::Send, chrome.device, |_| {}) {
        // The book is on its way: say so. Only the count is missing.
        tracing::error!(gift = %gift.id, ?error, "a delivered sending was not counted");
    }
    result(StatusCode::OK, t(locale, Msg::SentConfirmation), true)
}
