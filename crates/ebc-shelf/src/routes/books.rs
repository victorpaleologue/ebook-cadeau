//! Books and their gifts: upload, book page, gift creation, cancellation, reissue, deletion.
//! Codes and card PDFs are asked from the core for each request and passed on: nothing of
//! them stays here.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::{self, HeaderValue};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::{Visitor, bad_form, forbidden, not_found, page, see_other, server_error, too_many};
use crate::pages::{self, UploadValues};
use crate::service::{GiftError, GiftForm, Issued, UploadForm, UploadRefusal, may_publish};
use crate::state::AppState;
use crate::store::Account;
use crate::text::{S, s, sf};

/// Longest text field of the upload form, in bytes.
const MAX_FIELD_BYTES: usize = 10 * 1024;

/// `GET /livres/nouveau`.
pub(crate) async fn upload_page(State(state): State<AppState>, visitor: Visitor) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    if !may_publish(account) {
        return see_other("/compte");
    }
    page(StatusCode::OK, pages::upload_form(visitor.chrome(&state), &UploadValues::default(), None))
}

/// Slowest upload accepted, on average, after a time of grace: whoever sends more slowly
/// holds a place others are waiting for.
const MIN_BYTES_PER_SECOND: u64 = 16 * 1024;
const GRACE: Duration = Duration::from_secs(15);

/// Reads the multipart upload form; the file is read up to the size limit plus one byte
/// (so that a larger file is recognised as such without being kept).
async fn read_upload(
    mut multipart: Multipart,
    max_file: u64,
) -> Result<(UploadForm, Option<String>, bool), ()> {
    let mut form = UploadForm::default();
    let mut csrf = None;
    let mut too_large = false;
    let cap = usize::try_from(max_file.saturating_add(1)).unwrap_or(usize::MAX);
    let started = tokio::time::Instant::now();
    while let Some(mut field) = multipart.next_field().await.map_err(|_| ())? {
        let name = field.name().unwrap_or("").to_owned();
        if name == "file" {
            form.file_name = field.file_name().unwrap_or("").chars().take(255).collect();
            let mut bytes = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(|_| ())? {
                let elapsed = started.elapsed();
                let expected = elapsed.as_secs().saturating_mul(MIN_BYTES_PER_SECOND);
                if elapsed > GRACE && u64::try_from(bytes.len()).unwrap_or(u64::MAX) < expected {
                    return Err(());
                }
                if bytes.len() + chunk.len() > cap {
                    too_large = true;
                    break;
                }
                bytes.extend_from_slice(&chunk);
            }
            if too_large {
                break;
            }
            form.bytes = bytes;
            continue;
        }
        let mut value = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(|_| ())? {
            if value.len() + chunk.len() > MAX_FIELD_BYTES {
                return Err(());
            }
            value.extend_from_slice(&chunk);
        }
        let value = String::from_utf8(value).map_err(|_| ())?;
        match name.as_str() {
            "csrf" => csrf = Some(value),
            "title" => form.title = value,
            "author" => form.author = value,
            "isbn" => form.isbn = value,
            "language" => form.language = value,
            "basis" => form.basis = value,
            "death_year" => form.death_year = value,
            "licence" => form.licence = value,
            "licensor" => form.licensor = value,
            "declared" => form.declared = value == "1",
            "mark" => form.mark = value == "1",
            _ => {}
        }
    }
    Ok((form, csrf, too_large))
}

/// `POST /livres` (multipart): the upload gate, then the book page.
///
/// Who may upload, and how often, is checked before the body is read. An account sends one
/// file at a time; the places shared by all accounts are taken only by an account whose
/// turn has come.
pub(crate) async fn upload(
    State(state): State<AppState>,
    visitor: Visitor,
    multipart: Multipart,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !may_publish(&account) {
        return refused(&state, &visitor, &UploadRefusal::CannotUpload, &UploadValues::default());
    }
    let busy = || {
        let message = s(visitor.locale, S::ErrBusy);
        page(
            StatusCode::SERVICE_UNAVAILABLE,
            pages::upload_form(visitor.chrome(&state), &UploadValues::default(), Some(message)),
        )
    };
    let Some(_place) = state.upload_line.enter(&account.id).await else {
        return busy();
    };
    if let Err(refusal) = state.count_upload(&account.id) {
        return refused(&state, &visitor, &refusal, &UploadValues::default());
    }
    // Each upload is held in memory while it is checked: bound how many run at once.
    let Ok(_permit) = Arc::clone(&state.uploads).try_acquire_owned() else {
        return busy();
    };
    let Ok((form, csrf, too_large)) = read_upload(multipart, state.config.max_file_bytes).await
    else {
        return bad_form(&state, &visitor);
    };
    if !visitor.csrf_ok(csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let values = UploadValues {
        title: form.title.clone(),
        author: form.author.clone(),
        isbn: form.isbn.clone(),
        language: form.language.clone(),
        basis: form.basis.clone(),
        death_year: form.death_year.clone(),
        licence: form.licence.clone(),
        licensor: form.licensor.clone(),
        mark: form.mark,
    };
    let result = if too_large {
        Err(UploadRefusal::TooLarge)
    } else {
        // Hashing, unzipping and writing the file: not on the threads that answer requests.
        let (state, account) = (state.clone(), account.clone());
        let connection = visitor.connection.clone();
        tokio::task::spawn_blocking(move || state.upload(&account, form, &connection))
            .await
            .unwrap_or(Err(UploadRefusal::Internal))
    };
    match result {
        Ok(book) => {
            tracing::info!(book = %book.id, account = %account.id, "book uploaded");
            if !book.review.is_empty() {
                state.settle().await;
            }
            see_other(&format!("/livres/{}", book.id))
        }
        Err(refusal) => {
            tracing::info!(account = %account.id, refusal = refusal.code(), "upload refused");
            refused(&state, &visitor, &refusal, &values)
        }
    }
}

/// The upload form again, with the reason of the refusal.
fn refused(
    state: &AppState,
    visitor: &Visitor,
    refusal: &UploadRefusal,
    values: &UploadValues,
) -> Response {
    let status = match refusal {
        UploadRefusal::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        UploadRefusal::TooMany(_) => StatusCode::TOO_MANY_REQUESTS,
        UploadRefusal::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        UploadRefusal::Type | UploadRefusal::Drm | UploadRefusal::Damaged => {
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        }
        UploadRefusal::CannotUpload
        | UploadRefusal::BlockedFile
        | UploadRefusal::BlockedIsbn(_) => StatusCode::FORBIDDEN,
        UploadRefusal::QuotaAccount | UploadRefusal::QuotaTotal => StatusCode::INSUFFICIENT_STORAGE,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    let message = refusal.message(state, visitor.locale);
    let mut response =
        page(status, pages::upload_form(visitor.chrome(state), values, Some(&message)));
    if let Ok(value) = HeaderValue::from_str(refusal.code()) {
        response.headers_mut().insert("x-ebc-refusal", value);
    }
    response
}

/// The book if this account may see it (its owner, or the operator).
fn visible_book(state: &AppState, visitor: &Visitor, id: &str) -> Option<crate::store::Book> {
    let account = visitor.account.as_ref()?;
    state.read(|db| db.book(id).filter(|b| b.account_id == account.id || visitor.operator).cloned())
}

fn render_book(
    state: &AppState,
    visitor: &Visitor,
    account: &Account,
    id: &str,
    error: Option<&str>,
    status: StatusCode,
) -> Response {
    let Some(book) = visible_book(state, visitor, id) else {
        return not_found(state, visitor);
    };
    let mut gifts = state
        .read(|db| db.gifts.iter().filter(|g| g.book_id == book.id).cloned().collect::<Vec<_>>());
    gifts.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
    let owner = book.account_id == account.id;
    page(
        status,
        pages::book(visitor.chrome(state), &book, &gifts, owner, may_publish(account), error),
    )
}

/// `GET /livres/{id}`.
pub(crate) async fn book_page(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
) -> Response {
    let Some(account) = visitor.account.as_ref() else {
        return see_other("/connexion");
    };
    render_book(&state, &visitor, account, &id, None, StatusCode::OK)
}

#[derive(Debug, Deserialize)]
pub(crate) struct GiftFields {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    count: String,
    #[serde(default)]
    giver: String,
    #[serde(default)]
    recipient: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    locale: String,
    #[serde(default)]
    reveal: String,
}

fn core_error_text(visitor: &Visitor, detail: &str) -> String {
    sf(visitor.locale, S::ErrCore, &[("detail", detail)])
}

/// The page for a failed gift action.
fn gift_failed(
    state: &AppState,
    visitor: &Visitor,
    account: &Account,
    book_id: &str,
    error: &GiftError,
) -> Response {
    let (text, status) = match error {
        GiftError::Forbidden => return forbidden(state, visitor),
        GiftError::Internal => return server_error(state, visitor),
        GiftError::Wait(wait) => return too_many(state, visitor, *wait),
        GiftError::TooMany => (
            sf(
                visitor.locale,
                S::ErrTooManyGifts,
                &[
                    ("day", &state.config.max_gifts_per_day.to_string()),
                    ("book", &state.config.max_gifts_per_book.to_string()),
                ],
            ),
            StatusCode::TOO_MANY_REQUESTS,
        ),
        GiftError::Core(detail) => (core_error_text(visitor, detail), StatusCode::BAD_GATEWAY),
    };
    render_book(state, visitor, account, book_id, Some(&text), status)
}

/// The page that shows codes the core has just given: the answer to one request, with no
/// address of its own and no copy anywhere.
fn show_issued(
    state: &AppState,
    visitor: &Visitor,
    book_id: &str,
    issued: &[Issued],
    note: Option<&str>,
    error: Option<&str>,
) -> Response {
    let found = state.read(|db| {
        let book = db.book(book_id)?.clone();
        let locale = issued.first().and_then(|i| db.gift(&i.gift_id)).map(|g| g.locale.clone());
        Some((book, locale.unwrap_or_default()))
    });
    let Some((book, locale)) = found else { return not_found(state, visitor) };
    page(StatusCode::OK, pages::issued(visitor.chrome(state), &book, &locale, issued, note, error))
}

/// `POST /livres/{id}/cadeaux`: makes gifts and shows their codes in the answer.
pub(crate) async fn create_gifts(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(fields): Form<GiftFields>,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(fields.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let max = state.config.max_gifts_per_request;
    let Some(form) = GiftForm::parse(
        &fields.count,
        &fields.giver,
        &fields.recipient,
        &fields.message,
        &fields.locale,
        &fields.reveal,
        max,
    ) else {
        let error = sf(visitor.locale, S::ErrGiftForm, &[("max", &max.to_string())]);
        return render_book(
            &state,
            &visitor,
            &account,
            &id,
            Some(&error),
            StatusCode::UNPROCESSABLE_ENTITY,
        );
    };
    match state.create_gifts(&account, &id, &form, &visitor.connection).await {
        Ok((issued, Some(error))) if issued.is_empty() => {
            gift_failed(&state, &visitor, &account, &id, &error)
        }
        Ok((issued, error)) => {
            let error = error.map(|e| match e {
                GiftError::Core(detail) => core_error_text(&visitor, &detail),
                _ => s(visitor.locale, S::ServerError).to_owned(),
            });
            show_issued(&state, &visitor, &id, &issued, None, error.as_deref())
        }
        Err(error) => gift_failed(&state, &visitor, &account, &id, &error),
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct CsrfOnly {
    #[serde(default)]
    csrf: Option<String>,
}

/// What a button of the gift list does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GiftAction {
    Cancel,
    Forget,
    Reissue,
    Retry,
    Show,
}

async fn gift_action(
    state: AppState,
    visitor: Visitor,
    id: String,
    form: CsrfOnly,
    action: GiftAction,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let Some(book_id) = state
        .read(|db| db.gift(&id).filter(|g| g.account_id == account.id).map(|g| g.book_id.clone()))
    else {
        return not_found(&state, &visitor);
    };
    let connection = &visitor.connection;
    let result = match action {
        GiftAction::Cancel => {
            return match state.cancel_gift(&account, &id, connection).await {
                Ok(()) => see_other(&format!("/livres/{book_id}")),
                Err(error) => gift_failed(&state, &visitor, &account, &book_id, &error),
            };
        }
        GiftAction::Forget => {
            return match state.forget_gift(&account, &id, connection).await {
                Ok(()) => see_other(&format!("/livres/{book_id}")),
                Err(error) => gift_failed(&state, &visitor, &account, &book_id, &error),
            };
        }
        GiftAction::Reissue => state.reissue_gift(&account, &id, connection).await,
        GiftAction::Retry => state.push_gift(&account, &id).await,
        GiftAction::Show => state.show_code(&account, &id).await,
    };
    let note = (action == GiftAction::Reissue).then(|| s(visitor.locale, S::IssuedOld));
    match result {
        Ok(issued) => show_issued(&state, &visitor, &book_id, &[issued], note, None),
        Err(error) => gift_failed(&state, &visitor, &account, &book_id, &error),
    }
}

/// `POST /cadeaux/{id}/annuler`.
pub(crate) async fn cancel_gift(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    gift_action(state, visitor, id, form, GiftAction::Cancel).await
}

/// `POST /cadeaux/{id}/oublier`: erases the names and the message, here and at the core.
pub(crate) async fn forget_gift(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    gift_action(state, visitor, id, form, GiftAction::Forget).await
}

/// `POST /cadeaux/{id}/nouveau-code`.
pub(crate) async fn reissue_gift(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    gift_action(state, visitor, id, form, GiftAction::Reissue).await
}

/// `POST /cadeaux/{id}/reessayer`.
pub(crate) async fn retry_gift(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    gift_action(state, visitor, id, form, GiftAction::Retry).await
}

/// `POST /cadeaux/{id}/code`: asks the core for the code and shows it.
pub(crate) async fn show_code(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    gift_action(state, visitor, id, form, GiftAction::Show).await
}

#[derive(Debug, Deserialize)]
pub(crate) struct MarkingFields {
    #[serde(default)]
    csrf: Option<String>,
    #[serde(default)]
    mark: String,
}

/// `POST /livres/{id}/exemplaires`: whether delivered copies carry their gift's identifier.
pub(crate) async fn set_marking(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<MarkingFields>,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    let (work, book, on) = (state.clone(), id.clone(), form.mark == "1");
    let connection = visitor.connection.clone();
    let result =
        tokio::task::spawn_blocking(move || work.set_marking(&account, &book, on, &connection))
            .await
            .unwrap_or(Err(GiftError::Internal));
    match result {
        Ok(()) => see_other(&format!("/livres/{id}")),
        Err(GiftError::Forbidden) => not_found(&state, &visitor),
        Err(_) => server_error(&state, &visitor),
    }
}

/// `POST /livres/{id}/supprimer`.
pub(crate) async fn delete_book(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Form(form): Form<CsrfOnly>,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    if !visitor.csrf_ok(form.csrf.as_deref()) {
        return bad_form(&state, &visitor);
    }
    match state.delete_book(&account, &id, &visitor.connection).await {
        Ok(()) => see_other(&format!("/livres/{id}")),
        Err(GiftError::Forbidden) => not_found(&state, &visitor),
        Err(_) => server_error(&state, &visitor),
    }
}

/// `GET /cadeaux/{id}/carte.pdf?profile=home-a4|home-letter|pro&format=poche|a6|digest|a5`:
/// the card, asked from the core and passed on as it arrives.
pub(crate) async fn card(
    State(state): State<AppState>,
    visitor: Visitor,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(account) = visitor.account.clone() else {
        return see_other("/connexion");
    };
    let profile = query.get("profile").map_or("home-a4", String::as_str);
    let format = query.get("format").map_or("poche", String::as_str);
    if !matches!(profile, "home-a4" | "home-letter" | "pro")
        || !matches!(format, "poche" | "a6" | "digest" | "a5")
    {
        return not_found(&state, &visitor);
    }
    let Some(core_id) = state.live_core_id(&account, &id) else {
        return not_found(&state, &visitor);
    };
    if let Err(GiftError::Wait(wait)) = state.count_card(&account.id) {
        return too_many(&state, &visitor, wait);
    }
    match state.core.card(&core_id, format, profile, state.now()).await {
        Ok(card) => {
            let mut response = (StatusCode::OK, card.pdf).into_response();
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
            if let Some(length) = card.length {
                headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
            }
            if let Ok(value) =
                HeaderValue::from_str(&format!("attachment; filename=\"carte-{id}-{profile}.pdf\""))
            {
                headers.insert(header::CONTENT_DISPOSITION, value);
            }
            if let Some(warnings) = card.warnings.and_then(|w| HeaderValue::from_str(&w).ok()) {
                headers.insert("x-ebc-card-warnings", warnings);
            }
            response
        }
        Err(error) => {
            tracing::warn!(gift = %id, %error, "card not obtained from the core");
            let book_id =
                state.read(|db| db.gift(&id).map(|g| g.book_id.clone())).unwrap_or_default();
            render_book(
                &state,
                &visitor,
                &account,
                &book_id,
                Some(&core_error_text(&visitor, "card.pdf")),
                StatusCode::BAD_GATEWAY,
            )
        }
    }
}
