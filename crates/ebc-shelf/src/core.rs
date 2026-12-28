//! The client of the core's partner API (`docs/api.md` §4): every request is signed with
//! `ebc-partner` (a fresh nonce each), creations carry an `Idempotency-Key`, nothing
//! follows redirects, every answer is read with a size cap. Failures are described by
//! their kind; an answer that holds a code is never logged.

use std::sync::Arc;
use std::time::Duration;

use ebc_partner::{Purpose, Request, Signer, audience_of};
use reqwest::{Method, StatusCode, Url};
use serde::{Deserialize, Serialize};

use crate::clock::Entropy;

/// Largest JSON answer read from the core.
const MAX_JSON_BYTES: usize = 1 << 20;
/// Largest card PDF read from the core.
const MAX_PDF_BYTES: u64 = 64 << 20;

/// A failed call to the core.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CoreError {
    /// The core could not be reached.
    #[error("the core is unreachable: {0}")]
    Transport(String),
    /// The core refused.
    #[error("the core answered {status} ({code})")]
    Api {
        /// HTTP status.
        status: u16,
        /// `error.code`, or `http_<status>`.
        code: String,
    },
    /// The core answered something unusable.
    #[error("unexpected answer from the core: {0}")]
    Decode(String),
}

/// `book` of a gift creation.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BookPayload {
    /// Title.
    pub title: String,
    /// ISBN-13 (digits), when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn13: Option<String>,
    /// The author.
    pub contributors: Vec<Contributor>,
    /// Language, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// One contributor.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Contributor {
    /// Display name.
    pub name: String,
}

/// `delivery` of a gift creation: always `partner_file` for a shelf.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Delivery {
    /// `partner_file`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// `epub` or `pdf`.
    pub format: &'static str,
    /// The shelf's §4.5 endpoint.
    pub url: String,
}

/// Body of `POST /api/partner/v1/gifts`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NewGift {
    /// The shelf's gift id.
    pub order_ref: String,
    /// The book.
    pub book: BookPayload,
    /// Giver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub giver_name: Option<String>,
    /// Recipient.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recipient_name: Option<String>,
    /// Message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Locale.
    pub locale: String,
    /// Reveal date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal_at: Option<i64>,
    /// `partner_file`.
    pub delivery: Delivery,
}

/// The core's answer to a creation, a reissue, or a request to show the code again. It is
/// passed to the page that asked and never stored; `Debug` hides it.
#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct IssuedCode {
    /// Gift id (creation only).
    #[serde(default)]
    pub id: Option<String>,
    /// `XXXX-XXXX-XXXX`.
    pub code_display: String,
    /// Claim URL.
    pub claim_url: String,
}

impl std::fmt::Debug for IssuedCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedCode").field("id", &self.id).finish_non_exhaustive()
    }
}

/// `POST /api/partner/v1/lookup`: the gift behind a code.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct FoundGift {
    /// The core's gift id.
    pub id: String,
}

/// `GET /api/partner/v1/gifts/{id}`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CoreGiftStatus {
    /// `created`, `redeemed`, `exhausted`, `cancelled`, `expired`…
    pub status: String,
    /// Claims so far.
    #[serde(default)]
    pub downloads: Option<u64>,
}

/// A card PDF on its way from the core, and the composer's warnings. The bytes are passed
/// on as they arrive (at most 64 MiB): the shelf keeps no copy.
#[derive(Debug)]
pub struct Card {
    /// The PDF.
    pub pdf: axum::body::Body,
    /// Its length, when the core announced it.
    pub length: Option<u64>,
    /// `X-EBC-Card-Warnings`, when present.
    pub warnings: Option<String>,
}

/// The partner-API client. `Debug` shows no key.
#[derive(Clone)]
pub struct CoreClient {
    http: reqwest::Client,
    base: Url,
    audience: String,
    partner_id: String,
    signer: Arc<Signer>,
    entropy: Arc<dyn Entropy>,
}

impl std::fmt::Debug for CoreClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreClient")
            .field("base", &self.base.as_str())
            .field("partner_id", &self.partner_id)
            .finish_non_exhaustive()
    }
}

impl CoreClient {
    /// A client that connects to the core at `base` and signs for its public address
    /// `public_url` (they differ when both services run behind one proxy).
    ///
    /// # Errors
    /// [`CoreError::Decode`] for an unusable URL, [`CoreError::Transport`] when the HTTP
    /// client cannot be built.
    pub fn new(
        base: &str,
        public_url: &str,
        partner_id: &str,
        signer: Signer,
        entropy: Arc<dyn Entropy>,
        timeout: Duration,
    ) -> Result<Self, CoreError> {
        // reqwest is built without a bundled TLS provider: install ring once per process.
        // An error only means another component already installed one.
        // Deprecated for lack of post-quantum key exchange; the alternative needs a C
        // toolchain, which this workspace excludes.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(timeout.min(Duration::from_secs(5)))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("ebc-shelf/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| CoreError::Transport(e.to_string()))?;
        let base = Url::parse(base).map_err(|e| CoreError::Decode(e.to_string()))?;
        let audience =
            audience_of(public_url).ok_or_else(|| CoreError::Decode("no host".to_owned()))?;
        Ok(Self {
            http,
            base,
            audience,
            partner_id: partner_id.to_owned(),
            signer: Arc::new(signer),
            entropy,
        })
    }

    async fn send(
        &self,
        method: Method,
        path_and_query: &str,
        body: Vec<u8>,
        idempotency_key: Option<&str>,
        now: i64,
    ) -> Result<reqwest::Response, CoreError> {
        let joined = format!("{}{path_and_query}", self.base.as_str().trim_end_matches('/'));
        let url = Url::parse(&joined).map_err(|e| CoreError::Decode(e.to_string()))?;
        // Sign exactly what goes on the wire, for the core's public host.
        let (_, wire) = Request::target_of(&url);
        let target = (self.audience.clone(), wire);
        let mut nonce = [0u8; 16];
        self.entropy.fill(&mut nonce).map_err(|_| CoreError::Decode("no randomness".to_owned()))?;
        let unsigned = Request::new(
            Purpose::PartnerRequest,
            &self.partner_id,
            &target,
            method.as_str(),
            &body,
            now,
            &nonce,
        );
        let signed = self.signer.sign(&unsigned).map_err(|e| CoreError::Decode(e.to_string()))?;
        let mut request = self.http.request(method.clone(), url);
        for (name, value) in signed.pairs() {
            request = request.header(name, value);
        }
        if !body.is_empty() {
            request = request.header(reqwest::header::CONTENT_TYPE, "application/json");
        }
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        // The error's own text may contain the URL: keep only its kind.
        request.body(body).send().await.map_err(|e| CoreError::Transport(describe(&e)))
    }

    /// `POST /api/partner/v1/gifts`; `idempotency_key` is the shelf's gift id, so a
    /// retry after a lost answer gets the same gift.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn create_gift(&self, gift: &NewGift, now: i64) -> Result<IssuedCode, CoreError> {
        let body = serde_json::to_vec(gift).map_err(|e| CoreError::Decode(e.to_string()))?;
        let response = self
            .send(Method::POST, "/api/partner/v1/gifts", body, Some(&gift.order_ref), now)
            .await?;
        let issued: IssuedCode = json(response).await?;
        if !issued.id.as_deref().is_some_and(is_safe_id) || issued.claim_url.is_empty() {
            return Err(CoreError::Decode("gift without a usable id".to_owned()));
        }
        Ok(issued)
    }

    /// `POST /api/partner/v1/gifts/{id}/reissue`: a new code, the old one is void.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn reissue(&self, core_id: &str, now: i64) -> Result<IssuedCode, CoreError> {
        let path = format!("/api/partner/v1/gifts/{}/reissue", segment(core_id)?);
        json(self.send(Method::POST, &path, Vec::new(), None, now).await?).await
    }

    /// `GET /api/partner/v1/gifts/{id}/code`: the code of a gift, which the core derives
    /// again (the shelf does not keep it).
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn code(&self, core_id: &str, now: i64) -> Result<IssuedCode, CoreError> {
        let path = format!("/api/partner/v1/gifts/{}/code", segment(core_id)?);
        json(self.send(Method::GET, &path, Vec::new(), None, now).await?).await
    }

    /// `POST /api/partner/v1/lookup`: which of this shelf's gifts a printed code belongs
    /// to; `None` when it is not one of them.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn lookup(&self, code: &str, now: i64) -> Result<Option<FoundGift>, CoreError> {
        let body = serde_json::to_vec(&serde_json::json!({ "code": code }))
            .map_err(|e| CoreError::Decode(e.to_string()))?;
        let response = self.send(Method::POST, "/api/partner/v1/lookup", body, None, now).await?;
        if matches!(response.status(), StatusCode::NOT_FOUND | StatusCode::GONE) {
            return match api_error(response).await {
                // The route itself is missing: an older core.
                CoreError::Api { code, .. } if code.starts_with("http_") => {
                    Err(CoreError::Decode("no lookup".to_owned()))
                }
                _ => Ok(None),
            };
        }
        json(response).await.map(Some)
    }

    /// `POST /api/partner/v1/gifts/{id}/{action}` for an action that may be repeated.
    async fn act(&self, core_id: &str, action: &str, now: i64) -> Result<(), CoreError> {
        let path = format!("/api/partner/v1/gifts/{}/{action}", segment(core_id)?);
        let response = self.send(Method::POST, &path, Vec::new(), None, now).await?;
        if response.status().is_success() { Ok(()) } else { Err(api_error(response).await) }
    }

    /// `POST …/suspend`: the gift stops until [`CoreClient::resume`].
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn suspend(&self, core_id: &str, now: i64) -> Result<(), CoreError> {
        self.act(core_id, "suspend", now).await
    }

    /// `POST …/resume`.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn resume(&self, core_id: &str, now: i64) -> Result<(), CoreError> {
        self.act(core_id, "resume", now).await
    }

    /// `POST …/forget`: the names and the message go, the gift stays.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn forget(&self, core_id: &str, now: i64) -> Result<(), CoreError> {
        self.act(core_id, "forget", now).await
    }

    /// `POST …/cancel`: for good. A gift the core already considers cancelled or expired
    /// (`409`, `410`) counts as cancelled.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn cancel(&self, core_id: &str, now: i64) -> Result<(), CoreError> {
        match self.act(core_id, "cancel", now).await {
            Err(CoreError::Api { status: 410, .. }) => Ok(()),
            Err(CoreError::Api { status: 409, code })
                if code.contains("cancel") || code.contains("gone") =>
            {
                Ok(())
            }
            other => other,
        }
    }

    /// `GET /api/partner/v1/gifts/{id}`.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn status(&self, core_id: &str, now: i64) -> Result<CoreGiftStatus, CoreError> {
        let path = format!("/api/partner/v1/gifts/{}", segment(core_id)?);
        json(self.send(Method::GET, &path, Vec::new(), None, now).await?).await
    }

    /// `GET /api/partner/v1/gifts/{id}/card.pdf?format=…&profile=…`.
    ///
    /// # Errors
    /// See [`CoreError`].
    pub async fn card(
        &self,
        core_id: &str,
        format: &str,
        profile: &str,
        now: i64,
    ) -> Result<Card, CoreError> {
        let path = format!(
            "/api/partner/v1/gifts/{}/card.pdf?format={format}&profile={profile}",
            segment(core_id)?
        );
        // The type and the size are checked before a byte goes to the browser.
        let response = self.send(Method::GET, &path, Vec::new(), None, now).await?;
        if !response.status().is_success() {
            return Err(api_error(response).await);
        }
        let warnings = response
            .headers()
            .get("x-ebc-card-warnings")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let is_pdf = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/pdf"));
        if !is_pdf {
            return Err(CoreError::Decode("card.pdf is not a PDF".to_owned()));
        }
        let length = response.content_length();
        if length.is_some_and(|l| l > MAX_PDF_BYTES) {
            return Err(CoreError::Decode("answer too large".to_owned()));
        }
        let cap = usize::try_from(MAX_PDF_BYTES).unwrap_or(usize::MAX);
        let pdf = http_body_util::Limited::new(reqwest::Body::from(response), cap);
        Ok(Card { pdf: axum::body::Body::new(pdf), length, warnings })
    }
}

async fn json<T: serde::de::DeserializeOwned>(response: reqwest::Response) -> Result<T, CoreError> {
    if !response.status().is_success() {
        return Err(api_error(response).await);
    }
    let body = read_capped(response, MAX_JSON_BYTES).await?;
    // The parser's message could quote the answer, which may hold a code.
    serde_json::from_slice(&body).map_err(|_| CoreError::Decode("not the expected JSON".to_owned()))
}

async fn api_error(response: reqwest::Response) -> CoreError {
    let status = response.status().as_u16();
    let body = read_capped(response, MAX_JSON_BYTES).await.unwrap_or_default();
    let code = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["error"]["code"].as_str().map(str::to_owned))
        .filter(|c| c.len() <= 64 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .unwrap_or_else(|| format!("http_{status}"));
    CoreError::Api { status, code }
}

async fn read_capped(mut response: reqwest::Response, cap: usize) -> Result<Vec<u8>, CoreError> {
    if response.content_length().is_some_and(|len| len > cap as u64) {
        return Err(CoreError::Decode("answer too large".to_owned()));
    }
    let mut body = Vec::new();
    while let Some(chunk) =
        response.chunk().await.map_err(|e| CoreError::Transport(describe(&e)))?
    {
        if body.len() + chunk.len() > cap {
            return Err(CoreError::Decode("answer too large".to_owned()));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn describe(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "timeout".to_owned()
    } else if error.is_connect() {
        "connection failed".to_owned()
    } else if error.is_body() || error.is_decode() {
        "broken answer".to_owned()
    } else {
        "request failed".to_owned()
    }
}

/// Whether an id from the core can be a URL path segment as is.
#[must_use]
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id != "."
        && id != ".."
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'~'))
}

fn segment(id: &str) -> Result<&str, CoreError> {
    if is_safe_id(id) { Ok(id) } else { Err(CoreError::Decode("unsafe gift id".to_owned())) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_the_core_are_checked_before_use_in_a_path() {
        assert!(is_safe_id("g_0123abcd"));
        for bad in ["", ".", "..", "a/b", "a?b", "a b", "é", &"a".repeat(129)] {
            assert!(!is_safe_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_creation_body_omits_what_is_unknown() {
        let gift = NewGift {
            order_ref: "c_1".to_owned(),
            book: BookPayload {
                title: "Le Horla".to_owned(),
                isbn13: None,
                contributors: vec![Contributor { name: "Guy de Maupassant".to_owned() }],
                language: None,
            },
            giver_name: None,
            recipient_name: Some("Sacha".to_owned()),
            message: None,
            locale: "fr".to_owned(),
            reveal_at: None,
            delivery: Delivery {
                kind: "partner_file",
                format: "epub",
                url: "http://s/api/ebc/link".to_owned(),
            },
        };
        let json = serde_json::to_value(&gift).unwrap_or_default();
        assert_eq!(json["delivery"]["type"], "partner_file");
        assert!(json.get("giver_name").is_none() && json["book"].get("isbn13").is_none());
    }
}
