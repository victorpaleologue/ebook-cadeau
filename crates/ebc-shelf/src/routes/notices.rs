//! Notice and action: the public notice form (DSA art. 16) and the operator's pages
//! (uploads held for review, decisions, complaints, blocklist).

use axum::Form;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;

use super::{Visitor, bad_form, forbidden, not_found, page, see_other, server_error, too_many};
use crate::pages::{self, ModerationView, NoticeValues, NoticeView, OtherCopy};
use crate::service::{
    DecideError, Decision, NoticeError, NoticeForm, Uphold, is_undeliverable, other_copies,
};
use crate::state::AppState;
use crate::store::{AccountStatus, BlockKind, NoticeDecision};
use crate::text::{S, s, sf};

/// `GET /signaler`.
pub(crate) async fn notice_page(State(state): State<AppState>, visitor: Visitor) -> Response {
    page(StatusCode::OK, pages::notice_form(visitor.chrome(&state), &NoticeValues::default(), None))
}

#[derive(Debug, Deserialize)]
pub(crate) struct NoticeFields {
    #[serde(default)]
    category: String,
    #[serde(default)]
    location: String,
    #[serde(default)]
    explanation: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    exception: Option<String>,
    #[serde(default)]
    good_faith: Option<String>,
}

/// `POST /signaler`: no account needed; rate-limited per client network.
pub(crate) async fn notice(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(fields): Form<NoticeFields>,
) -> Response {
    let values = NoticeValues {
        category: fields.category.clone(),
        location: fields.location.chars().take(2_000).collect(),
        explanation: fields.explanation.chars().take(5_000).collect(),
        name: fields.name.chars().take(200).collect(),
        email: fields.email.chars().take(254).collect(),
    };
    let form = NoticeForm {
        category: fields.category,
        location: fields.location,
        explanation: fields.explanation,
        name: fields.name,
        email: fields.email,
        exception: fields.exception.as_deref() == Some("1"),
        good_faith: fields.good_faith.as_deref() == Some("1"),
    };
    match state.file_notice(form, visitor.locale, &visitor.client).await {
        Ok(id) => page(StatusCode::OK, pages::notice_received(visitor.chrome(&state), &id)),
        Err(NoticeError::Invalid) => page(
            StatusCode::UNPROCESSABLE_ENTITY,
            pages::notice_form(
                visitor.chrome(&state),
                &values,
                Some(s(visitor.locale, S::NoticeErr)),
            ),
        ),
        Err(NoticeError::CodeUnreadable) => page(
            StatusCode::SERVICE_UNAVAILABLE,
            pages::notice_form(
                visitor.chrome(&state),
                &values,
                Some(s(visitor.locale, S::ErrCodeUnreadable)),
            ),
        ),
        Err(NoticeError::Full) => {
            let email = state.config.contact_email.as_deref().unwrap_or("—");
            let error = sf(visitor.locale, S::ErrNoticeFull, &[("email", email)]);
            page(
                StatusCode::SERVICE_UNAVAILABLE,
                pages::notice_form(visitor.chrome(&state), &values, Some(&error)),
            )
        }
        Err(NoticeError::TooMany(wait)) => too_many(&state, &visitor, wait),
        Err(NoticeError::Internal) => server_error(&state, &visitor),
    }
}

/// Sends away whoever is not the operator.
fn operator_only(state: &AppState, visitor: &Visitor) -> Result<(), Box<Response>> {
    if visitor.account.is_none() {
        return Err(Box::new(see_other("/connexion")));
    }
    if !visitor.operator {
        return Err(Box::new(forbidden(state, visitor)));
    }
    Ok(())
}

/// The same for a form, whose token must be right too.
fn operator_form(
    state: &AppState,
    visitor: &Visitor,
    csrf: Option<&str>,
) -> Result<(), Box<Response>> {
    operator_only(state, visitor)?;
    if visitor.csrf_ok(csrf) { Ok(()) } else { Err(Box::new(bad_form(state, visitor))) }
}

fn render_moderation(
    state: &AppState,
    visitor: &Visitor,
    error: Option<&str>,
    status: StatusCode,
) -> Response {
    let html = state.read(|db| {
        let mut open: Vec<_> =
            db.notices.iter().filter(|n| matches!(n.decision, NoticeDecision::Open)).collect();
        // Those about a known book first: a flood of vague ones does not hide them.
        open.sort_by_key(|n| (n.book_id.is_none(), n.received_at));
        let mut decided: Vec<_> =
            db.notices.iter().filter(|n| !matches!(n.decision, NoticeDecision::Open)).collect();
        decided.sort_by_key(|n| std::cmp::Reverse(n.received_at));
        decided.truncate(200);
        let appeals = db
            .appeals
            .iter()
            .filter(|a| a.granted.is_none())
            .map(|a| (a, db.notices.iter().find(|n| n.id == a.notice_id)))
            .collect();
        let suspended = db
            .accounts
            .iter()
            .filter(|a| !matches!(a.status, AccountStatus::Active | AccountStatus::Closed { .. }))
            .collect();
        let view = ModerationView {
            reviews: db.books.iter().filter(|b| b.is_live() && !b.review.is_empty()).collect(),
            open,
            decided,
            appeals,
            blocklist: &db.blocklist,
            suspended,
            mails: db.outbox.len(),
            failed_mails: db.outbox.iter().filter(|m| is_undeliverable(m)).count(),
            core_waiting: db.gifts.iter().filter(|g| g.awaits_core()).count(),
            error,
        };
        pages::moderation(visitor.chrome(state), &view)
    });
    page(status, html)
}

/// `GET /moderation`.
pub(crate) async fn moderation(State(state): State<AppState>, visitor: Visitor) -> Response {
    if let Err(answer) = operator_only(&state, &visitor) {
        return *answer;
    }
    render_moderation(&state, &visitor, None, StatusCode::OK)
}

fn render_notice(
    state: &AppState,
    visitor: &Visitor,
    id: &str,
    error: Option<&str>,
    status: StatusCode,
) -> Response {
    let html = state.read(|db| {
        let notice = db.notices.iter().find(|n| n.id == id)?;
        let book_id = match &notice.decision {
            NoticeDecision::Upheld { book_id, .. } => Some(book_id.as_str()),
            _ => notice.book_id.as_deref(),
        };
        let book = book_id.and_then(|b| db.book(b));
        let others = book.map(|b| other_copies(db, b)).unwrap_or_default();
        let others = others
            .into_iter()
            .map(|other| OtherCopy {
                book: other,
                owner: db.account(&other.account_id),
                gifts: db.gifts.iter().filter(|g| g.book_id == other.id && g.is_live()).count(),
            })
            .collect();
        let view = NoticeView {
            notice,
            book,
            uploader: book.and_then(|b| db.account(&b.account_id)),
            others,
            error,
        };
        Some(pages::moderation_notice(visitor.chrome(state), &view))
    });
    match html {
        Some(html) => page(status, html),
        None => not_found(state, visitor),
    }
}

/// `GET /moderation/signalements/{id}`.
pub(crate) async fn moderation_notice(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
) -> Response {
    if let Err(answer) = operator_only(&state, &visitor) {
        return *answer;
    }
    render_notice(&state, &visitor, &id, None, StatusCode::OK)
}

/// A form whose fields may repeat (tick boxes).
#[derive(Debug, Default)]
struct Fields(Vec<(String, String)>);

impl Fields {
    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    fn text(&self, name: &str) -> String {
        self.get(name).unwrap_or("").to_owned()
    }

    fn ticked(&self, name: &str) -> bool {
        self.get(name) == Some("1")
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.0.iter().filter(|(n, _)| n == name).map(|(_, v)| v.clone()).collect()
    }
}

/// `POST /moderation/signalements/{id}`.
pub(crate) async fn decide(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let fields = Fields(fields);
    if let Err(answer) = operator_form(&state, &visitor, fields.get("csrf")) {
        return *answer;
    }
    let decision = match fields.get("decision") {
        Some("uphold") => {
            let typed = fields.text("book_id").trim().to_owned();
            let book_id = if typed.is_empty() {
                state
                    .read(|db| {
                        db.notices.iter().find(|n| n.id == id).and_then(|n| n.book_id.clone())
                    })
                    .unwrap_or_default()
            } else {
                typed
            };
            Some(Decision::Uphold(Uphold {
                book_id,
                statement: fields.text("statement"),
                false_declaration: fields.ticked("false_declaration"),
                also: fields.all("also"),
                block_isbns: fields.all("block_isbn"),
                erase_now: fields.ticked("erase_now"),
            }))
        }
        Some("reject") => Some(Decision::Reject { reason: fields.text("statement") }),
        _ => None,
    };
    let result = match decision {
        Some(decision) => state.decide_notice(&id, decision).await,
        None => Err(DecideError::Invalid),
    };
    match result {
        Ok(()) => see_other(&format!("/moderation/signalements/{id}")),
        Err(DecideError::Invalid) => render_notice(
            &state,
            &visitor,
            &id,
            Some(s(visitor.locale, S::ErrDecision)),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        Err(DecideError::Internal) => server_error(&state, &visitor),
    }
}

/// `POST /moderation/livres/{id}`: accepts or refuses an upload held for review.
pub(crate) async fn decide_review(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let fields = Fields(fields);
    if let Err(answer) = operator_form(&state, &visitor, fields.get("csrf")) {
        return *answer;
    }
    let result = match fields.get("decision") {
        Some("approve") => state.approve_review(&id, &fields.all("own_prefix")).await,
        Some("refuse") => {
            let statement = fields.text("statement");
            state.refuse_review(&id, &statement, fields.ticked("false_declaration")).await
        }
        _ => Err(DecideError::Invalid),
    };
    match result {
        Ok(()) => see_other(&format!("/livres/{id}")),
        Err(DecideError::Invalid) => {
            let error = s(visitor.locale, S::ErrDecision);
            render_moderation(&state, &visitor, Some(error), StatusCode::UNPROCESSABLE_ENTITY)
        }
        Err(DecideError::Internal) => server_error(&state, &visitor),
    }
}

/// `POST /moderation/blocage`: adds an ISBN or a publisher's prefix, removes an entry.
pub(crate) async fn edit_blocklist(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(fields): Form<Vec<(String, String)>>,
) -> Response {
    let fields = Fields(fields);
    if let Err(answer) = operator_form(&state, &visitor, fields.get("csrf")) {
        return *answer;
    }
    let value = fields.text("value");
    let result = match (fields.get("action"), fields.get("kind")) {
        (Some("add"), _) => {
            let digits = value.chars().filter(char::is_ascii_alphanumeric).count();
            let whole = matches!(digits, 10 | 13);
            let kind = if whole { BlockKind::Isbn } else { BlockKind::IsbnPrefix };
            state.edit_blocklist(kind, &value, true)
        }
        (_, Some("sha256")) => state.edit_blocklist(BlockKind::Sha256, &value, false),
        (_, Some("isbn")) => state.edit_blocklist(BlockKind::Isbn, &value, false),
        (_, Some("isbn_prefix")) => state.edit_blocklist(BlockKind::IsbnPrefix, &value, false),
        _ => Err(DecideError::Invalid),
    };
    match result {
        Ok(()) => see_other("/moderation"),
        Err(DecideError::Invalid) => {
            let error = s(visitor.locale, S::ErrBlock);
            render_moderation(&state, &visitor, Some(error), StatusCode::UNPROCESSABLE_ENTITY)
        }
        Err(DecideError::Internal) => server_error(&state, &visitor),
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct AppealDecision {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    grant: String,
    #[serde(default)]
    answer: String,
}

/// `POST /moderation/reclamations/{id}`.
pub(crate) async fn decide_appeal(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(fields): Form<AppealDecision>,
) -> Response {
    if let Err(answer) = operator_form(&state, &visitor, fields.csrf.as_deref()) {
        return *answer;
    }
    match state.decide_appeal(&id, fields.grant == "1", &fields.answer).await {
        Ok(()) => see_other("/moderation"),
        Err(DecideError::Invalid) => not_found(&state, &visitor),
        Err(DecideError::Internal) => server_error(&state, &visitor),
    }
}
