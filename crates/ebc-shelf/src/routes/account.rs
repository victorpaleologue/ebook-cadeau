//! The account pages, the decisions about it, and the public information pages.

use axum::Form;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use ebc_partner::ct_eq;
use serde::Deserialize;

use super::{Visitor, bad_form, forbidden, not_found, page, see_other, server_error};
use crate::pages;
use crate::service::{DecideError, can_complain, clean, complaint_deadline};
use crate::state::AppState;
use crate::store::{Identity, NoticeDecision, PartyKind};
use crate::text::{S, s};

/// `GET /`.
pub(crate) async fn home(State(state): State<AppState>, visitor: Visitor) -> Response {
    page(StatusCode::OK, pages::home(visitor.chrome(&state)))
}

/// `GET /conditions`.
pub(crate) async fn terms(State(state): State<AppState>, visitor: Visitor) -> Response {
    page(StatusCode::OK, pages::terms(visitor.chrome(&state)))
}

/// `GET /mentions-legales`.
pub(crate) async fn legal(State(state): State<AppState>, visitor: Visitor) -> Response {
    page(StatusCode::OK, pages::legal(visitor.chrome(&state)))
}

/// `GET /contact`.
pub(crate) async fn contact(State(state): State<AppState>, visitor: Visitor) -> Response {
    page(StatusCode::OK, pages::contact(visitor.chrome(&state)))
}

/// `GET /compte`.
pub(crate) async fn account(State(state): State<AppState>, visitor: Visitor) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    let (books, decisions, used) = state.read(|db| {
        let mut books: Vec<_> =
            db.books.iter().filter(|b| b.account_id == account.id).cloned().collect();
        books.sort_by_key(|b| std::cmp::Reverse(b.created_at));
        let decisions: Vec<_> = db
            .notices
            .iter()
            .filter(|n| n.affected_accounts().contains(&account.id.as_str()))
            .cloned()
            .collect();
        (books, decisions, db.used_bytes(Some(&account.id)))
    });
    page(StatusCode::OK, pages::account(visitor.chrome(&state), account, &books, &decisions, used))
}

/// `GET /compte/donnees.json`: everything the shelf holds about the account and its gifts
/// (GDPR arts 15 and 20), but the files, which are the holder's own, and the codes, which
/// the shelf does not have. Notifiers' names are not the account's data.
pub(crate) async fn export(State(state): State<AppState>, visitor: Visitor) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    let id = account.id.as_str();
    let document = state.read(|db| {
        let gifts: Vec<_> = db.gifts.iter().filter(|g| g.account_id == id).collect();
        let decisions: Vec<_> = db
            .notices
            .iter()
            .filter(|n| n.affected_accounts().contains(&id))
            .filter_map(|n| {
                // Who else is concerned is not this account's business.
                let NoticeDecision::Upheld { at, statement, false_declaration, erased, .. } =
                    &n.decision
                else {
                    return None;
                };
                Some(serde_json::json!({ "id": n.id, "received_at": n.received_at,
                    "category": n.category, "decided_at": at, "statement": statement,
                    "false_declaration": false_declaration, "erased_at_once": erased }))
            })
            .collect();
        serde_json::json!({
            "exported_at": state.now(),
            "account": db.account(id),
            "books": db.books.iter().filter(|b| b.account_id == id).collect::<Vec<_>>(),
            "deliveries": db
                .deliveries
                .iter()
                .filter(|d| gifts.iter().any(|g| g.id == d.gift_id))
                .collect::<Vec<_>>(),
            "gifts": gifts,
            "operations": db
                .content_log
                .iter()
                .filter(|e| e.account_id == id)
                .collect::<Vec<_>>(),
            "decisions": decisions,
            "complaints": db.appeals.iter().filter(|a| a.account_id == id).collect::<Vec<_>>(),
        })
    });
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CONTENT_DISPOSITION, "attachment; filename=\"mes-donnees.json\""),
    ];
    (StatusCode::OK, headers, format!("{document:#}")).into_response()
}

/// `GET /compte/identite`.
pub(crate) async fn identity_page(State(state): State<AppState>, visitor: Visitor) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    page(
        StatusCode::OK,
        pages::identity_form(visitor.chrome(&state), account.identity.as_ref(), None),
    )
}

#[derive(Debug, Deserialize)]
pub(crate) struct IdentityForm {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    representative: String,
    #[serde(default)]
    address: String,
}

fn identity_of(form: &IdentityForm, now: i64) -> Option<Identity> {
    let kind = match form.kind.as_str() {
        "organisation" => PartyKind::Organisation,
        _ => PartyKind::Person,
    };
    let opt = |text: &str, max: usize| -> Option<Option<String>> {
        if text.trim().is_empty() { Some(None) } else { clean(text, max, false).map(Some) }
    };
    let representative = opt(&form.representative, 200)?;
    if kind == PartyKind::Organisation && representative.is_none() {
        return None;
    }
    Some(Identity {
        kind,
        name: clean(&form.name, 200, false)?,
        representative,
        postal_address: clean(&form.address, 500, true)?,
        updated_at: now,
    })
}

/// `POST /compte/identite`.
pub(crate) async fn identity_save(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(form): Form<IdentityForm>,
) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let Some(identity) = identity_of(&form, state.now()) else {
        let typed = Identity {
            kind: if form.kind == "organisation" {
                PartyKind::Organisation
            } else {
                PartyKind::Person
            },
            name: form.name.chars().take(200).collect(),
            representative: Some(form.representative.chars().take(200).collect()),
            postal_address: form.address.chars().take(500).collect(),
            updated_at: 0,
        };
        return page(
            StatusCode::UNPROCESSABLE_ENTITY,
            pages::identity_form(
                visitor.chrome(&state),
                Some(&typed),
                Some(s(visitor.locale, S::IdentityInvalid)),
            ),
        );
    };
    match state.save_identity(&account.id, identity, &visitor.connection) {
        Ok(()) => see_other("/compte"),
        Err(_) => server_error(&state, &visitor),
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct CloseForm {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    confirm: Option<String>,
}

/// `POST /compte/fermer`.
pub(crate) async fn close(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(form): Form<CloseForm>,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    if form.confirm.as_deref() != Some("1") {
        return see_other("/compte");
    }
    if visitor.operator {
        return forbidden(&state, &visitor);
    }
    match state.close_account(&account.id).await {
        Ok(()) => {
            let mut anonymous = visitor.clone();
            anonymous.account = None;
            anonymous.csrf = None;
            let text = s(visitor.locale, S::AccountClosed);
            page(
                StatusCode::OK,
                pages::message(
                    anonymous.chrome(&state),
                    text,
                    &[],
                    Some(("/", &state.config.name)),
                ),
            )
        }
        Err(_) => server_error(&state, &visitor),
    }
}

/// The page of a decision for one of the accounts it affects; `action` receives the
/// complaint.
fn decision_page_for(
    state: &AppState,
    visitor: &Visitor,
    notice_id: &str,
    account_id: &str,
    action: &str,
) -> Response {
    let now = state.now();
    let days = state.config.appeal_days;
    let found = state.read(|db| {
        let notice = db.notices.iter().find(|n| n.id == notice_id)?;
        let deadline = complaint_deadline(db, notice, account_id, days)?;
        let NoticeDecision::Upheld { book_id, account_id: noticed, others, .. } = &notice.decision
        else {
            return None;
        };
        let mine = std::iter::once((book_id, noticed))
            .chain(others.iter().map(|o| (&o.book_id, &o.account_id)))
            .filter(|(_, owner)| *owner == account_id)
            .filter_map(|(book, _)| db.book(book).map(|b| b.title.clone()));
        let titles = mine.collect::<Vec<_>>().join(", ");
        let appeal = db
            .appeals
            .iter()
            .find(|a| a.notice_id == notice.id && a.account_id == account_id)
            .cloned();
        let open = can_complain(db, notice, account_id, days, now);
        // The mail is still on its way: the full time is left.
        let deadline = deadline.min(now + days * 86_400);
        Some((notice.clone(), titles, appeal, open.then_some(deadline)))
    });
    let Some((notice, titles, appeal, deadline)) = found else {
        return not_found(state, visitor);
    };
    page(
        StatusCode::OK,
        pages::decision(visitor.chrome(state), &notice, &titles, appeal.as_ref(), deadline, action),
    )
}

/// `GET /compte/decisions/{id}`: statement of reasons and complaint form.
pub(crate) async fn decision_page(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    let action = format!("/compte/decisions/{id}");
    decision_page_for(&state, &visitor, &id, &account.id, &action)
}

/// Whether the address is one the shelf wrote in a statement of reasons.
fn genuine(state: &AppState, notice: &str, account: &str, key: &str) -> bool {
    ct_eq(state.decision_key(notice, account).as_bytes(), key.as_bytes())
}

/// `GET /decisions/{notice}/{account}/{key}`: the same page, from the link of the mail,
/// without signing in.
pub(crate) async fn contest_page(
    State(state): State<AppState>,
    visitor: Visitor,
    Path((notice, account, key)): Path<(String, String, String)>,
) -> Response {
    if !genuine(&state, &notice, &account, &key) {
        return not_found(&state, &visitor);
    }
    let action = state.decision_path(&notice, &account);
    decision_page_for(&state, &visitor, &notice, &account, &action)
}

/// `POST /decisions/{notice}/{account}/{key}`: the complaint. The key in the address is
/// what a form token would prove.
pub(crate) async fn contest(
    State(state): State<AppState>,
    visitor: Visitor,
    Path((notice, account, key)): Path<(String, String, String)>,
    Form(form): Form<AppealForm>,
) -> Response {
    if !genuine(&state, &notice, &account, &key) {
        return not_found(&state, &visitor);
    }
    let path = state.decision_path(&notice, &account);
    file(&state, &visitor, &account, &notice, &form.text, &path).await
}

async fn file(
    state: &AppState,
    visitor: &Visitor,
    account_id: &str,
    notice_id: &str,
    text: &str,
    back: &str,
) -> Response {
    match state.file_appeal(account_id, notice_id, text).await {
        Ok(()) => see_other(back),
        Err(DecideError::Invalid) => forbidden(state, visitor),
        Err(DecideError::Internal) => server_error(state, visitor),
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct AppealForm {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    text: String,
}

/// `POST /compte/decisions/{id}`: the internal complaint.
pub(crate) async fn appeal(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<AppealForm>,
) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let path = format!("/compte/decisions/{id}");
    file(&state, &visitor, &account.id, &id, &form.text, &path).await
}
