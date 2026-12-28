//! What a partner can take away: the list of its gifts, page by page as JSON, or whole as
//! CSV (`docs/api.md` §4.8). It serves its reports to publishers, catching up after missed
//! webhooks, and taking its gifts over if this service stops: together with the codes the
//! partner received at creation, it is everything needed to serve them itself.
//!
//! No line contains a name, a message, a code or its hash. Prices are the partner's own
//! word, echoed.

use axum::extract::{Query, Request, State};
use axum::http::StatusCode;
use axum::http::header::{self, HeaderValue};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use super::partner::authenticate;
use super::{MAX_JSON_BYTES, json, status_json};
use crate::audit::AuditEvent;
use crate::error::ApiError;
use crate::state::AppState;
use crate::store::GiftRecord;

/// Largest page of the JSON list.
const MAX_PAGE: usize = 500;
/// Page size when none is asked for.
const DEFAULT_PAGE: usize = 100;

/// Query of the lists.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    /// Created at or after (Unix seconds).
    #[serde(default)]
    since: Option<i64>,
    /// Created before.
    #[serde(default)]
    until: Option<i64>,
    /// The `next` of the previous page.
    #[serde(default)]
    after: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    /// An ISBN, or the first digits of ISBNs (a publisher's prefix): only these books, and
    /// without what concerns the partner alone — an extract to hand to the publisher.
    #[serde(default)]
    isbn_prefix: Option<String>,
}

impl ListQuery {
    /// Checks and normalises the ISBN prefix.
    fn checked(mut self) -> Result<Self, ApiError> {
        if let Some(text) = &self.isbn_prefix {
            let whole = crate::blocklist::parse_isbn_or_prefix(text, false);
            let digits = whole.or_else(|_| crate::blocklist::parse_isbn_or_prefix(text, true));
            let digits = digits.map_err(|e| ApiError::bad_request("invalid_parameter", e))?;
            self.isbn_prefix = Some(digits);
        }
        Ok(self)
    }
}

/// Members left out of an extract for a publisher: they are the store's business.
const NOT_THE_PUBLISHERS: [&str; 3] = ["order_ref", "personal_data_deleted_at", "print_copies"];

/// The members of a line, in the order of the CSV columns.
const COLUMNS: [&str; 22] = [
    "id",
    "order_ref",
    "isbn13",
    "publisher",
    "delivery",
    "status",
    "suspended",
    "created_at",
    "expires_at",
    "redeemed_at",
    "last_claim_at",
    "downloads",
    "max_claims",
    "claims_left",
    "reissues",
    "cancelled_at",
    "price_cents",
    "currency",
    "territory",
    "personal_data_deleted_at",
    "print_copies",
    "cancelled_after_claim",
];

/// One line: the status document, and what only a statement needs. An `extract` leaves out
/// [`NOT_THE_PUBLISHERS`].
fn line(state: &AppState, gift: &GiftRecord, extract: bool) -> serde_json::Value {
    let mut value = status_json(state, gift);
    value["print_copies"] = gift.print_orders.iter().map(|o| o.quantity).sum::<u32>().into();
    // A refund after a download: what a rights holder will ask about.
    value["cancelled_after_claim"] = (gift.ended_at.is_some() && gift.total_claims > 0).into();
    if extract && let Some(members) = value.as_object_mut() {
        members.retain(|name, _| !NOT_THE_PUBLISHERS.contains(&name.as_str()));
    }
    value
}

/// A cursor: the creation time and id of the last gift of a page.
fn parse_cursor(text: &str) -> Option<(i64, String)> {
    let (at, id) = text.split_once('.')?;
    Some((at.parse().ok()?, id.to_owned()))
}

/// The gifts of `partner` asked for, oldest first, at most `limit`; and whether there are
/// more.
fn select(
    state: &AppState,
    partner: &str,
    query: &ListQuery,
    limit: usize,
) -> Result<(Vec<GiftRecord>, bool), ApiError> {
    let after = match query.after.as_deref() {
        Some(text) => Some(parse_cursor(text).ok_or_else(|| {
            ApiError::bad_request("invalid_parameter", "after must be the `next` of a page")
        })?),
        None => None,
    };
    let mut found: Vec<GiftRecord> = state.db.view(|db| {
        db.gifts
            .values()
            .filter(|gift| {
                gift.partner.as_deref() == Some(partner)
                    && query.since.is_none_or(|since| gift.created_at >= since)
                    && query.until.is_none_or(|until| gift.created_at < until)
                    && query.isbn_prefix.as_deref().is_none_or(|prefix| {
                        gift.book
                            .isbn13
                            .as_ref()
                            .is_some_and(|isbn| isbn.to_plain().starts_with(prefix))
                    })
                    && after.as_ref().is_none_or(|(at, id)| {
                        (gift.created_at, gift.id.as_str()) > (*at, id.as_str())
                    })
            })
            .cloned()
            .collect()
    });
    found.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    let more = found.len() > limit;
    found.truncate(limit);
    Ok((found, more))
}

/// Notes the export; the first page stands for all of them.
fn log_export(state: &AppState, partner: &str, what: &str, count: usize) -> Result<(), ApiError> {
    let now = state.now();
    state.db.update(|db| {
        db.log(AuditEvent {
            partner: Some(partner.to_owned()),
            detail: Some(format!("{what} {count}")),
            ..AuditEvent::new("export", now)
        });
    })?;
    Ok(())
}

/// `GET /api/partner/v1/gifts?since=&until=&after=&limit=`.
pub(crate) async fn list(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let Query(query) = Query::<ListQuery>::try_from_uri(&authed.parts.uri)
        .map_err(|e| ApiError::bad_request("invalid_parameter", e.to_string()))?;
    let query = query.checked()?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let (gifts, more) = select(&state, &authed.partner.id, &query, limit)?;
    if query.after.is_none() {
        log_export(&state, &authed.partner.id, "json", gifts.len())?;
    }
    let next = gifts.last().filter(|_| more).map(|g| format!("{}.{}", g.created_at, g.id));
    let lines: Vec<serde_json::Value> =
        gifts.iter().map(|gift| line(&state, gift, query.isbn_prefix.is_some())).collect();
    let head = state.db.view(|db| db.audit_head.clone());
    Ok(json(StatusCode::OK, &serde_json::json!({ "gifts": lines, "next": next, "log_head": head })))
}

/// Puts a `'` before every character that would make a spreadsheet read a formula: a `=`,
/// `+`, `-` or `@` that begins a cell. A French Excel separates cells with semicolons, and
/// cuts our fields at theirs; others split at tabs. So every place where some spreadsheet
/// may begin a cell counts, whatever quotes and spaces stand before the sign.
fn disarmed(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    let mut begins = true;
    for c in text.chars() {
        match c {
            ';' | ',' | '\t' | '\r' | '\n' => begins = true,
            '=' | '+' | '-' | '@' if begins => {
                out.push('\'');
                begins = false;
            }
            '"' | '\'' => {}
            c if c.is_whitespace() => {}
            _ => begins = false,
        }
        out.push(c);
    }
    out
}

/// A CSV field: quoted when it must be, and never the start of a spreadsheet formula.
fn csv_field(value: &serde_json::Value) -> String {
    let text = match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => disarmed(text),
        other => other.to_string(),
    };
    if text.contains([',', '"', '\n', '\r', '\t', ';']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// `GET /api/partner/v1/gifts.csv?since=&until=`: every gift of the period, UTF-8, times in
/// Unix seconds.
pub(crate) async fn csv(
    State(state): State<AppState>,
    request: Request,
) -> Result<Response, ApiError> {
    let authed = authenticate(&state, request, MAX_JSON_BYTES).await?;
    let Query(query) = Query::<ListQuery>::try_from_uri(&authed.parts.uri)
        .map_err(|e| ApiError::bad_request("invalid_parameter", e.to_string()))?;
    let query = query.checked()?;
    if query.after.is_some() || query.limit.is_some() {
        return Err(ApiError::bad_request(
            "invalid_parameter",
            "the CSV has no pages: use since and until",
        ));
    }
    let text = csv_text(&state, &authed.partner.id, &query, "csv")?;
    let mut response = (StatusCode::OK, text).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/csv; charset=utf-8"));
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"gifts.csv\""),
    );
    Ok(response)
}

/// The extract for a publisher, made by the operator: the books of `partner` whose ISBN
/// starts with `isbn_prefix` (or one ISBN).
pub(crate) fn extract(
    state: &AppState,
    partner: &str,
    isbn_prefix: &str,
) -> Result<String, ApiError> {
    if state.config.partner(partner).is_none() {
        return Err(ApiError::not_found("no such partner"));
    }
    let query = ListQuery { isbn_prefix: Some(isbn_prefix.to_owned()), ..ListQuery::default() };
    csv_text(state, partner, &query.checked()?, "operator extract")
}

/// The gifts of `partner` as CSV; the export is noted in the log as `what`.
fn csv_text(
    state: &AppState,
    partner: &str,
    query: &ListQuery,
    what: &str,
) -> Result<String, ApiError> {
    let (gifts, _) = select(state, partner, query, usize::MAX)?;
    log_export(state, partner, what, gifts.len())?;
    let extract = query.isbn_prefix.is_some();
    let columns: Vec<&str> = COLUMNS
        .into_iter()
        .filter(|name| !(extract && NOT_THE_PUBLISHERS.contains(name)))
        .collect();
    let mut text = columns.join(",");
    text.push_str("\r\n");
    for gift in &gifts {
        let line = line(state, gift, extract);
        let fields: Vec<String> = columns.iter().map(|name| csv_field(&line[*name])).collect();
        text.push_str(&fields.join(","));
        text.push_str("\r\n");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_fields_are_quoted_and_disarmed() {
        let field = |text: &str| csv_field(&text.into());
        assert_eq!(field("ORD-1"), "ORD-1");
        assert_eq!(field("a,b\"c"), "\"a,b\"\"c\"");
        assert_eq!(field("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(field("-1+1"), "'-1+1");
        assert_eq!(field("Un-deux = trois"), "Un-deux = trois", "ordinary text is left alone");
        // Whatever separates the cells, none begins with a formula.
        for hostile in ["x;=1+1;y", "x;\"=1", "a\t@b", "a\r=1", "a,  +1", " =1", "\"=1", "x;;-2"] {
            let line = format!("id,{},9", field(hostile));
            for separator in [';', ',', '\t', '\r', '\n'] {
                let formula = line.split(separator).any(|cell| {
                    cell.trim_start_matches(['"', ' ']).starts_with(['=', '+', '-', '@'])
                });
                assert!(!formula, "{hostile:?} split at {separator:?}: {line}");
            }
        }
        assert_eq!(csv_field(&serde_json::Value::Null), "");
        assert_eq!(csv_field(&12.into()), "12");
        assert_eq!(csv_field(&false.into()), "false");
    }
}
