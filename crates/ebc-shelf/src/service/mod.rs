//! What the shelf does, independent of HTTP: sign-in links ([`login`]), the upload gate and
//! the operator's review ([`upload`]), gifts at the core ([`gifts`]), download links
//! ([`links`]), notices, decisions and complaints ([`notices`]), retention and retries
//! ([`upkeep`]). Handlers in `routes` only parse forms and render pages.

use std::time::Duration;

use ebc_isbn::{Isbn10, Isbn13};
use ebc_model::Locale;

use crate::state::{AppState, WriteError};
use crate::store::{Account, AccountStatus, ContentEvent};
use crate::text::{S, sf};

mod gifts;
mod links;
mod login;
mod notices;
mod upkeep;
mod upload;

pub(crate) use gifts::{GiftError, GiftForm, Issued};
pub(crate) use links::LinkRefusal;
pub(crate) use login::LoginRequest;
pub(crate) use notices::{
    DecideError, Decision, NoticeError, NoticeForm, Uphold, can_complain, complaint_deadline,
    other_copies,
};
pub(crate) use upkeep::is_undeliverable;
pub use upload::{DECLARATION_VERSION, LICENCES};
pub(crate) use upload::{UploadForm, UploadRefusal, is_isbn_prefix, prefix_of};

pub(crate) const DAY: i64 = 86_400;

/// Longest free texts.
const MAX_SHORT: usize = 300;
const MAX_MESSAGE: usize = 1_000;
const MAX_LONG: usize = 5_000;

/// How long a request waits for the mails and the calls to the core it caused. They go on
/// in the background, and maintenance retries what fails: the caller's page never depends
/// on them.
const SETTLE: Duration = Duration::from_secs(5);

/// Trims, drops control characters except new lines, bounds the length; `None` when
/// nothing is left or it is too long.
pub(crate) fn clean(text: &str, max_chars: usize, multiline: bool) -> Option<String> {
    let cleaned: String =
        text.trim().chars().filter(|c| !c.is_control() || (multiline && *c == '\n')).collect();
    let cleaned = cleaned.trim().to_owned();
    (!cleaned.is_empty() && cleaned.chars().count() <= max_chars).then_some(cleaned)
}

/// An optional text: empty is `Ok(None)`, too long is `Err(())`.
fn optional(text: &str, max_chars: usize, multiline: bool) -> Result<Option<String>, ()> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    clean(text, max_chars, multiline).map(Some).ok_or(())
}

/// The ISBN-13 (digits) of an ISBN-10 or -13 as typed.
pub(crate) fn parse_isbn(text: &str) -> Option<String> {
    Isbn13::parse(text)
        .ok()
        .or_else(|| Isbn10::parse(text).ok().map(|i| i.to_isbn13()))
        .map(|i| i.to_plain())
}

/// Size for display.
pub(crate) fn size_text(locale: Locale, bytes: u64) -> String {
    if bytes < 1 << 20 {
        let kilobytes = bytes.div_ceil(1024).max(1).to_string();
        return sf(locale, S::Kilobytes, &[("n", &kilobytes)]);
    }
    let tenths = bytes.saturating_mul(10) / (1 << 20);
    let n = if tenths.is_multiple_of(10) {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    };
    sf(locale, S::Megabytes, &[("n", &n)])
}

/// Why something failed for reasons outside the user's control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Internal(pub(crate) String);

fn internal<E: std::fmt::Display>(error: E) -> Internal {
    Internal(error.to_string())
}

impl<E: std::fmt::Debug> From<WriteError<E>> for Internal {
    fn from(error: WriteError<E>) -> Self {
        match error {
            WriteError::Refused(e) => Self(format!("refused: {e:?}")),
            WriteError::Storage(e) => Self(e.to_string()),
        }
    }
}

/// Where a content operation came from (décret 2021-1362).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Connection {
    pub(crate) ip: Option<String>,
    pub(crate) port: Option<u16>,
    pub(crate) protocol: Option<String>,
}

impl Connection {
    /// The record of one operation.
    fn event(&self, at: i64, account_id: &str, content_id: &str, operation: &str) -> ContentEvent {
        ContentEvent {
            at,
            account_id: account_id.to_owned(),
            content_id: content_id.to_owned(),
            operation: operation.to_owned(),
            connection: self.ip.clone(),
            port: self.port,
            protocol: self.protocol.clone(),
        }
    }
}

/// Whether an account may upload and create gifts.
pub(crate) fn may_publish(account: &Account) -> bool {
    matches!(account.status, AccountStatus::Active) && account.identity.is_some()
}

impl AppState {
    /// Sends what waits in the outbox, then tells the core what it does not know yet. The
    /// work runs in its own task: neither a time-out nor a browser that hangs up stops it.
    pub(crate) async fn settle(&self) {
        let state = self.clone();
        let work = tokio::spawn(async move {
            state.flush_outbox().await;
            state.sync_core().await;
        });
        if tokio::time::timeout(SETTLE, work).await.is_err() {
            tracing::info!("mail or the core is slow; continuing in the background");
        }
    }
}

/// The locale of a record (an unknown one falls back to French).
fn locale_of(code: &str) -> Locale {
    Locale::from_tag(code).unwrap_or_default()
}

/// The sentence that announces a limit of time.
pub(crate) fn wait_text(locale: Locale, seconds: i64) -> String {
    sf(locale, S::TooMany, &[("minutes", &(seconds / 60 + 1).to_string())])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_cleaned_and_bounded() {
        assert_eq!(clean("  a\u{7}b \n c ", 10, false).as_deref(), Some("ab  c"));
        assert_eq!(clean("a\nb", 10, true).as_deref(), Some("a\nb"));
        assert_eq!(clean("   ", 10, false), None);
        assert_eq!(clean("abcdef", 5, false), None);
        assert_eq!(optional("", 5, false), Ok(None));
        assert_eq!(optional("abcdef", 5, false), Err(()));
    }

    #[test]
    fn isbns_are_normalised() {
        assert_eq!(parse_isbn("978-2-07-036002-4").as_deref(), Some("9782070360024"));
        assert_eq!(parse_isbn("2-07-036002-4").as_deref(), Some("9782070360024"));
        assert_eq!(parse_isbn("978-2-07-036002-5"), None);
        assert_eq!(parse_isbn("abc"), None);
    }

    #[test]
    fn sizes_are_shown_in_megabytes() {
        assert_eq!(size_text(Locale::Fr, 50 << 20), "50 Mo");
        assert_eq!(size_text(Locale::En, 3 << 19), "1.5 MB");
        assert_eq!(size_text(Locale::Fr, 1_500), "2 ko");
        assert_eq!(size_text(Locale::En, 0), "1 kB");
    }
}
