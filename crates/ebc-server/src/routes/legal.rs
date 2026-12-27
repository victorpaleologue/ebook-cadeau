//! The legal pages: the privacy notice (`GET /confidentialite`), the terms
//! (`GET /conditions`) and the notice form (`GET|POST /signaler`). No JavaScript, no
//! cookie, no account. Texts: [`crate::legal`].

use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use ebc_model::{GiftCode, Locale};
use maud::html as markup;
use serde::Deserialize;

use super::{Visitor, html, with_retry_after};
use crate::audit::AuditEvent;
use crate::codes;
use crate::legal::{L, l, lf};
use crate::mail;
use crate::pages::{Chrome, error_box, layout};
use crate::rate::Verdict;
use crate::service::CodeLookup;
use crate::state::AppState;
use crate::store::NoticeRecord;
use crate::text::{S, s, sf};

/// Notices kept at the same time; beyond, the form refers to the contact address.
const MAX_NOTICES: usize = 5_000;
/// Acknowledgements mailed to one address per 24 hours.
const MAX_LETTERS_PER_ADDRESS: usize = 3;

/// Query of the pages: `lang` (one of the seven), `p` (a partner id).
#[derive(Debug, Default, Deserialize)]
pub(crate) struct LegalQuery {
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    p: Option<String>,
}

fn locale_of(visitor: &Visitor, lang: Option<&str>) -> Locale {
    lang.and_then(Locale::from_tag).unwrap_or_else(|| visitor.locale())
}

/// `GET /confidentialite?lang=&p=`: who holds what about the recipient, why, how long.
pub(crate) async fn privacy(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<LegalQuery>,
) -> Response {
    let locale = locale_of(&visitor, query.lang.as_deref());
    let partner = query.p.as_deref().and_then(|id| state.config.partner(id));
    let who = match partner {
        Some(partner) => lf(locale, L::PrivacyWho, &[("partner", partner.display_name())]),
        None => l(locale, L::PrivacyWhoUnknown).to_owned(),
    };
    let contact = partner
        .and_then(|p| p.customer_contact.as_deref())
        .or(state.config.contact_email.as_deref())
        .unwrap_or("—");
    let days = |secs: i64| (secs / 86_400).to_string();
    let durations = lf(
        locale,
        L::PrivacyHowLong,
        &[
            ("claimed", &days(state.config.retention_after_claim_secs)),
            ("unclaimed", &days(state.config.retention_unclaimed_secs)),
        ],
    );
    let title = l(locale, L::PrivacyTitle);
    let page = layout(
        visitor.chrome(&state, locale, None),
        title,
        markup! {
            h1 { (title) }
            div id="privacy" {
                p id="privacy-controller" { (who) }
                h2 { (l(locale, L::PrivacySourceHead)) }
                p { (l(locale, L::PrivacySource)) }
                p { (l(locale, L::PrivacyNotKept)) }
                h2 { (l(locale, L::PrivacyWhyHead)) }
                p { (l(locale, L::PrivacyWhy)) }
                h2 { (l(locale, L::PrivacyHowLongHead)) }
                p { (durations) }
                h2 { (l(locale, L::PrivacyRightsHead)) }
                p id="privacy-contact" { (lf(locale, L::PrivacyRights, &[("contact", contact)])) }
            }
        },
    );
    html(StatusCode::OK, page, None)
}

/// `GET /conditions?lang=`: the operator, the terms, how content is moderated.
pub(crate) async fn terms(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<LegalQuery>,
) -> Response {
    let locale = locale_of(&visitor, query.lang.as_deref());
    let title = l(locale, L::TermsTitle);
    let operator = match state.config.operator.as_deref() {
        Some(operator) => lf(locale, L::TermsOperator, &[("operator", operator)]),
        None => l(locale, L::TermsNoOperator).to_owned(),
    };
    let page = layout(
        visitor.chrome(&state, locale, None),
        title,
        markup! {
            h1 { (title) }
            div id="terms" {
                p id="operator" { (operator) }
                p { (l(locale, L::TermsWhat)) }
                p { (l(locale, L::TermsUse)) }
                p { (l(locale, L::TermsModeration)) " "
                    a href=(format!("/signaler?lang={}", locale.code())) { (l(locale, L::NoticeTitle)) } }
                @if let Some(email) = state.config.contact_email.as_deref() {
                    p { (lf(locale, L::TermsContact, &[("email", email)])) }
                }
                p { a href=(format!("/confidentialite?lang={}", locale.code())) { (l(locale, L::PrivacyTitle)) } }
            }
        },
    );
    html(StatusCode::OK, page, None)
}

/// Fields of the notice form.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct NoticeForm {
    #[serde(default)]
    lang: Option<String>,
    #[serde(default)]
    location: String,
    #[serde(default)]
    explanation: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    good_faith: Option<String>,
}

fn form_page(chrome: Chrome<'_>, form: &NoticeForm, errors: &[String]) -> String {
    let locale = chrome.locale;
    let title = l(locale, L::NoticeTitle);
    layout(
        chrome,
        title,
        markup! {
            h1 { (title) }
            (error_box(errors))
            p { (l(locale, L::NoticeIntro)) }
            form id="notice-form" method="post" action="/signaler" {
                input type="hidden" name="lang" value=(locale.code());
                label for="notice-location" { (l(locale, L::NoticeLocation)) }
                input id="notice-location" name="location" type="text" maxlength="500"
                    value=(form.location) autocomplete="off";
                p.note { (l(locale, L::NoticeCodeNote)) }
                label for="notice-explanation" { (l(locale, L::NoticeWhy)) }
                textarea id="notice-explanation" name="explanation" rows="8" maxlength="5000" {
                    (form.explanation)
                }
                label for="notice-name" { (l(locale, L::NoticeName)) }
                input id="notice-name" name="name" type="text" maxlength="200" value=(form.name);
                label for="notice-email" { (l(locale, L::NoticeEmail)) }
                input id="notice-email" name="email" type="email" maxlength="254" value=(form.email);
                p.note { (l(locale, L::NoticeOptional)) }
                label for="notice-good-faith" {
                    input id="notice-good-faith" name="good_faith" type="checkbox" value="1";
                    " " (l(locale, L::NoticeGoodFaith))
                }
                button id="notice-send" type="submit" { (l(locale, L::NoticeSend)) }
            }
        },
    )
}

/// `GET /signaler?lang=`.
pub(crate) async fn notice_form(
    State(state): State<AppState>,
    visitor: Visitor,
    Query(query): Query<LegalQuery>,
) -> Response {
    let locale = locale_of(&visitor, query.lang.as_deref());
    let chrome = visitor.chrome(&state, locale, None);
    html(StatusCode::OK, form_page(chrome, &NoticeForm::default(), &[]), None)
}

/// One field, trimmed, without control characters but line breaks; `None` when empty, or
/// longer than `max` characters.
fn field(text: &str, max: usize) -> Option<String> {
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect::<String>()
        .trim()
        .to_owned();
    (!text.is_empty() && text.chars().count() <= max).then_some(text)
}

/// The gift a typed code stands for. A wrong code counts like one typed on the home page,
/// and the answer to the visitor is the same either way: the form tests no code.
fn gift_of(state: &AppState, visitor: &Visitor, location: &str) -> Option<String> {
    let code = GiftCode::parse_typed(location).ok()?;
    let now = state.now();
    if state.code_limiter.check(&visitor.client, now).is_blocked() {
        return None;
    }
    match state.lookup_code(&code) {
        CodeLookup::Gift(gift) => Some(gift.id),
        _ => {
            let _ = state.code_limiter.record_failure(&visitor.client, now);
            None
        }
    }
}

/// `POST /signaler`: keeps the notice — gift codes masked — acknowledges it on the page and
/// by mail, and tells the operator.
pub(crate) async fn notice_submit(
    State(state): State<AppState>,
    visitor: Visitor,
    posted: Result<Form<NoticeForm>, FormRejection>,
) -> Response {
    let form = posted.map(|Form(form)| form).unwrap_or_default();
    let locale = locale_of(&visitor, form.lang.as_deref());
    let chrome = visitor.chrome(&state, locale, None);
    let now = state.now();
    let refuse = |status: StatusCode, text: &str| {
        html(status, form_page(chrome, &form, &[text.to_owned()]), None)
    };
    if let Verdict::Blocked { retry_after_secs, .. } =
        state.notice_limiter.check(&visitor.client, now)
    {
        let minutes = retry_after_secs.div_ceil(60).to_string();
        let text = sf(locale, S::WaitMinutes, &[("minutes", &minutes)]);
        return with_retry_after(refuse(StatusCode::TOO_MANY_REQUESTS, &text), retry_after_secs);
    }
    let email = field(&form.email, 254);
    let address = email.as_deref().and_then(|e| e.parse::<lettre::Address>().ok());
    let complete = (field(&form.location, 500), field(&form.explanation, 5_000));
    let (Some(location), Some(explanation)) = complete else {
        return refuse(StatusCode::BAD_REQUEST, l(locale, L::NoticeIncomplete));
    };
    if form.good_faith.as_deref() != Some("1") || (email.is_some() && address.is_none()) {
        return refuse(StatusCode::BAD_REQUEST, l(locale, L::NoticeIncomplete));
    }
    if state.notice_limiter.record_failure(&visitor.client, now).is_blocked() {
        return refuse(StatusCode::TOO_MANY_REQUESTS, s(locale, S::TryAgain));
    }
    let Ok(token) = codes::random_hex(state.entropy.as_ref(), 8) else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, s(locale, S::TryAgain));
    };
    let notice = NoticeRecord {
        id: format!("n_{token}"),
        at: now,
        gift_id: gift_of(&state, &visitor, &location),
        location: codes::mask_codes(&location),
        explanation: codes::mask_codes(&explanation),
        name: field(&form.name, 200).map(|name| codes::mask_codes(&name)),
        email: address.as_ref().map(ToString::to_string),
    };
    let reference = notice.id.clone();
    let stored = state.db.update(|db| {
        if db.notices.len() >= MAX_NOTICES {
            return None;
        }
        let letters = db
            .notices
            .values()
            .filter(|n| n.email == notice.email && now.saturating_sub(n.at) < 86_400)
            .count();
        db.log(AuditEvent {
            gift: notice.gift_id.clone(),
            detail: Some(notice.id.clone()),
            ..AuditEvent::new("notice.received", now)
        });
        db.notices.insert(notice.id.clone(), notice.clone());
        Some(letters)
    });
    let letters = match stored {
        Ok(Some(letters)) => letters,
        Ok(None) | Err(_) => {
            return refuse(StatusCode::SERVICE_UNAVAILABLE, s(locale, S::TryAgain));
        }
    };
    tracing::warn!(%reference, "a notice was received: `ebc-server notices` shows it");
    let received = lf(locale, L::NoticeReceived, &[("reference", &reference)]);
    let subject = l(locale, L::NoticeTitle);
    if let Some(address) = address.filter(|_| letters < MAX_LETTERS_PER_ADDRESS) {
        post_letter(&state, address, format!("{subject} — {reference}"), received.clone());
    }
    if let Some(operator) =
        state.config.contact_email.as_deref().and_then(|e| e.parse::<lettre::Address>().ok())
    {
        let text = format!(
            "A notice was received ({reference}). Its content is not in this mail; read it on the \
             server with:\n\n    ebc-server notices\n"
        );
        post_letter(&state, operator, format!("Notice {reference}"), text);
    }
    let page = layout(
        chrome,
        subject,
        markup! {
            h1 { (subject) }
            p id="notice-received" { (received) }
        },
    );
    html(StatusCode::OK, page, None)
}

/// Mails a text of ours in the background, when mail is configured.
fn post_letter(state: &AppState, to: lettre::Address, subject: String, text: String) {
    let state = state.clone();
    let Ok(message_token) = codes::random_hex(state.entropy.as_ref(), 16) else { return };
    tokio::spawn(async move {
        let Some(smtp_url) = state.config.smtp_url.as_deref() else { return };
        let letter = mail::Letter {
            smtp_url,
            from: &state.config.send_from,
            to,
            subject,
            text,
            now_unix: state.now(),
            message_token,
        };
        let timeout = std::time::Duration::from_millis(state.config.outbound_timeout_ms.max(1));
        if let Err(error) = mail::send_letter(letter, timeout).await {
            // Only the kind: SMTP texts may quote the address.
            tracing::warn!(kind = error.kind(), "a letter about a notice did not leave");
        }
    });
}
