//! Sign-in by e-mail link: `GET|POST /connexion`, `GET|POST /connexion/{token}`,
//! `POST /deconnexion`.

use axum::Form;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::{self, HeaderValue};
use axum::response::Response;
use serde::Deserialize;

use ebc_partner::ct_eq;

use super::{
    Visitor, bad_form, page, see_other, server_error, session_cookie_name, too_many,
    visit_cookie_name,
};
use crate::pages;
use crate::service::LoginRequest;
use crate::state::AppState;
use crate::text::{S, s};

/// How long a sign-in form stays usable.
const VISIT_SECONDS: u32 = 3_600;

/// Renders a sign-in page with its form token. Nobody is signed in yet, so the token is
/// bound to a random cookie of its own: a form on another site has neither.
fn with_visit(
    state: &AppState,
    visitor: &Visitor,
    status: StatusCode,
    render: impl FnOnce(&str) -> String,
) -> Response {
    let Some(visit) = visitor.visit.clone().or_else(|| state.random_hex(32).ok()) else {
        return server_error(state, visitor);
    };
    let mut response = page(status, render(&state.visit_token(&visit)));
    let secure = if state.config.is_https() { "; Secure" } else { "" };
    if let Ok(value) = HeaderValue::from_str(&format!(
        "{}={visit}; Path=/; HttpOnly; SameSite=Strict; Max-Age={VISIT_SECONDS}{secure}",
        visit_cookie_name(state)
    )) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

/// Whether the form comes from a page this browser got from the shelf.
fn visit_ok(state: &AppState, visitor: &Visitor, token: Option<&str>) -> bool {
    match (&visitor.visit, token) {
        (Some(visit), Some(token)) => ct_eq(state.visit_token(visit).as_bytes(), token.as_bytes()),
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct EmailForm {
    #[serde(default)]
    email: String,
    #[serde(default)]
    csrf: Option<String>,
}

fn sign_in_form(
    state: &AppState,
    visitor: &Visitor,
    status: StatusCode,
    error: Option<S>,
    email: &str,
) -> Response {
    let error = error.map(|e| s(visitor.locale, e));
    with_visit(state, visitor, status, |token| {
        pages::sign_in(visitor.chrome(state), error, email, token)
    })
}

/// `GET /connexion`.
pub(crate) async fn sign_in_page(State(state): State<AppState>, visitor: Visitor) -> Response {
    if visitor.account.is_some() {
        return see_other("/compte");
    }
    sign_in_form(&state, &visitor, StatusCode::OK, None, "")
}

/// `POST /connexion`: sends a link (same answer whether or not the address has an
/// account).
pub(crate) async fn sign_in(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(form): Form<EmailForm>,
) -> Response {
    if !visit_ok(&state, &visitor, form.csrf.as_deref()) {
        let status = StatusCode::FORBIDDEN;
        return sign_in_form(&state, &visitor, status, Some(S::BadForm), &form.email);
    }
    let again =
        |status, error, email: &str| sign_in_form(&state, &visitor, status, Some(error), email);
    match state.request_login(&form.email, visitor.locale, &visitor.client).await {
        LoginRequest::Sent => page(StatusCode::OK, pages::link_sent(visitor.chrome(&state))),
        LoginRequest::Closed => again(StatusCode::FORBIDDEN, S::SignupClosed, ""),
        LoginRequest::Invalid => {
            again(StatusCode::UNPROCESSABLE_ENTITY, S::InvalidEmail, &form.email)
        }
        LoginRequest::MailFailed => {
            again(StatusCode::SERVICE_UNAVAILABLE, S::MailFailed, &form.email)
        }
        LoginRequest::TooMany(wait) => too_many(&state, &visitor, wait),
        LoginRequest::Internal => server_error(&state, &visitor),
    }
}

fn link_invalid(state: &AppState, visitor: &Visitor) -> Response {
    let locale = visitor.locale;
    page(
        StatusCode::GONE,
        pages::message(
            visitor.chrome(state),
            s(locale, S::SignInTitle),
            &[s(locale, S::LinkInvalid).to_owned()],
            Some(("/connexion", s(locale, S::NavSignIn))),
        ),
    )
}

fn plausible(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `GET /connexion/{token}`: a confirmation button (a GET never uses the link up, so mail
/// scanners that follow links cannot spend it).
pub(crate) async fn confirm_page(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(token): Path<String>,
) -> Response {
    if !plausible(&token) {
        return link_invalid(&state, &visitor);
    }
    match state.login_token(&token) {
        Some(login) => with_visit(&state, &visitor, StatusCode::OK, |csrf| {
            pages::confirm_sign_in(visitor.chrome(&state), &token, &login.email, csrf)
        }),
        None => link_invalid(&state, &visitor),
    }
}

/// `POST /connexion/{token}`: uses the link, opens a session (cookie `HttpOnly`,
/// `SameSite=Strict`, `Secure` and `__Host-` over HTTPS).
pub(crate) async fn confirm(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(token): Path<String>,
    Form(form): Form<CsrfForm>,
) -> Response {
    if !plausible(&token) {
        return link_invalid(&state, &visitor);
    }
    // Without this, a page on another site could sign its visitors in to somebody else's
    // account, where they would then type their identity and upload their books.
    if !visit_ok(&state, &visitor, form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let session = match state.consume_login(&token, &visitor.client) {
        Ok(Some(session)) => session,
        Ok(None) => return link_invalid(&state, &visitor),
        Err(error) => {
            tracing::error!(error = %error.0, "sign-in failed");
            return server_error(&state, &visitor);
        }
    };
    let secure = if state.config.is_https() { "; Secure" } else { "" };
    let cookie = format!(
        "{}={session}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
        session_cookie_name(&state),
        state.config.session_ttl_secs
    );
    let mut response = see_other("/compte");
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

#[derive(Debug, Deserialize)]
pub(crate) struct CsrfForm {
    #[serde(default)]
    csrf: Option<String>,
}

/// `POST /deconnexion`.
pub(crate) async fn sign_out(
    State(state): State<AppState>,
    visitor: Visitor,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some(session) = &visitor.session else {
        return see_other("/");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    state.sign_out(session);
    let secure = if state.config.is_https() { "; Secure" } else { "" };
    let mut response = see_other("/");
    if let Ok(value) = HeaderValue::from_str(&format!(
        "{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}",
        session_cookie_name(&state)
    )) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}
