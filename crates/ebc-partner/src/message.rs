//! The signed messages of the protocol: what is signed, how it travels, how it is checked.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::bytes::{ct_eq, hex, hmac_sha256, sha256_hex, unhex};
use crate::keys::{Keyring, PublicKey, Purpose, Secret, SigningKey};
use crate::net::audience_of;
use crate::nonce::NonceCache;

/// `X-EBC-Partner`: the partner id, in both directions.
pub const HEADER_PARTNER: &str = "x-ebc-partner";
/// `X-EBC-Key`: the id of the key that signed.
pub const HEADER_KEY: &str = "x-ebc-key";
/// `X-EBC-Timestamp`: Unix seconds, decimal.
pub const HEADER_TIMESTAMP: &str = "x-ebc-timestamp";
/// `X-EBC-Nonce`: 16 to 64 characters of `A-Z a-z 0-9 - _`, new for every message.
pub const HEADER_NONCE: &str = "x-ebc-nonce";
/// `X-EBC-Signature`: `hmac-sha256=<64 hex>` or `ed25519=<128 hex>`.
pub const HEADER_SIGNATURE: &str = "x-ebc-signature";

/// `X-EBC-Content-SHA256`: SHA-256 of the body, lower-case hexadecimal (of the empty string
/// when there is none). The signature covers it already; saying it ahead lets the receiver
/// check the signature before it reads a byte of the body.
pub const HEADER_CONTENT_SHA256: &str = "x-ebc-content-sha256";

/// Accepted distance between the timestamp of a partner's request and the clock.
pub const PARTNER_REQUEST_WINDOW_SECS: i64 = 300;
/// The same for a link or licence request.
pub const LINK_REQUEST_WINDOW_SECS: i64 = 60;
/// The same for a webhook.
pub const WEBHOOK_WINDOW_SECS: i64 = 300;
/// Oldest browser redirect accepted (and at most 60 s from the future).
pub const REDIRECT_MAX_AGE_SECS: i64 = 900;
/// Length of the nonces this crate writes (16 random bytes in hexadecimal).
pub const NONCE_HEX_LEN: usize = 32;

/// First line of every signed string.
const PROTOCOL: &str = "ebc-sign-v2";

/// Why a message is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ProtocolError {
    /// A header or parameter is missing, repeated or not well-formed.
    #[error("a signed header or parameter is missing or malformed")]
    Malformed,
    /// The key id is not one of the partner's, or the message is for another partner.
    #[error("unknown key or partner")]
    UnknownKey,
    /// The partner's registered key type does not allow this kind of signature.
    #[error("this kind of signature is not accepted for this partner")]
    WrongAlgorithm,
    /// The timestamp is outside the window.
    #[error("the timestamp is outside the accepted window")]
    Stale,
    /// The signature does not match.
    #[error("the signature does not match")]
    BadSignature,
    /// The message was already used.
    #[error("this message was already used")]
    Replayed,
}

impl ProtocolError {
    /// The stable error code of `docs/api.md` §4.1.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Malformed => "malformed_signature",
            Self::UnknownKey | Self::BadSignature => "bad_signature",
            Self::WrongAlgorithm => "wrong_signature_type",
            Self::Stale => "stale_timestamp",
            Self::Replayed => "replayed",
        }
    }
}

/// A value that may stand on one line of a signed string: printable ASCII, no space.
fn is_line(text: &str, max: usize) -> bool {
    text.len() <= max && text.bytes().all(|b| b.is_ascii_graphic())
}

fn is_nonce(text: &str) -> bool {
    (16..=64).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// A canonical decimal timestamp: digits only, no leading zero, at most 12 digits.
fn parse_timestamp(text: &str) -> Result<i64, ProtocolError> {
    let canonical = (1..=12).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    if !canonical {
        return Err(ProtocolError::Malformed);
    }
    text.parse().map_err(|_| ProtocolError::Malformed)
}

fn within(now: i64, timestamp: i64, oldest: i64, newest: i64) -> Result<(), ProtocolError> {
    // Without overflow: the timestamp is untrusted input.
    let age = now.saturating_sub(timestamp);
    if (-newest..=oldest).contains(&age) { Ok(()) } else { Err(ProtocolError::Stale) }
}

/// A signature as it travels in [`HEADER_SIGNATURE`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Signature {
    /// `hmac-sha256=<64 hex>`.
    Hmac([u8; 32]),
    /// `ed25519=<128 hex>`.
    Ed25519(Box<[u8; 64]>),
}

impl Signature {
    /// Parses a header value (hexadecimal digits in either case).
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`].
    pub fn parse(text: &str) -> Result<Self, ProtocolError> {
        fn fixed<const N: usize>(digits: &str) -> Result<[u8; N], ProtocolError> {
            unhex(digits)
                .and_then(|bytes| <[u8; N]>::try_from(bytes.as_slice()).ok())
                .ok_or(ProtocolError::Malformed)
        }
        match text.split_once('=') {
            Some(("hmac-sha256", digits)) => fixed(digits).map(Self::Hmac),
            Some(("ed25519", digits)) => fixed(digits).map(|s| Self::Ed25519(Box::new(s))),
            _ => Err(ProtocolError::Malformed),
        }
    }

    /// The header value, in lower case.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Hmac(mac) => format!("hmac-sha256={}", hex(mac)),
            Self::Ed25519(signature) => format!("ed25519={}", hex(signature.as_slice())),
        }
    }
}

/// The content of a signed HTTP request, whatever its purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request<'a> {
    /// What the request is for.
    pub purpose: Purpose,
    /// The partner id (the partner is the sender or the receiver, the purpose says which).
    pub partner: &'a str,
    /// The host the request is sent to ([`audience_of`]).
    pub audience: &'a str,
    /// HTTP method.
    pub method: &'a str,
    /// Path and query exactly as on the request line.
    pub path_and_query: &'a str,
    /// SHA-256 of the body, lower-case hexadecimal (of the empty string when there is none).
    pub body_sha256: String,
    /// Unix seconds.
    pub timestamp: i64,
    /// The nonce.
    pub nonce: String,
}

impl<'a> Request<'a> {
    /// A request to `url`, whose host is the audience and whose path and query are signed.
    /// `random` is 16 fresh random bytes (the nonce).
    ///
    /// `target` holds the audience and the path, see [`Request::target_of`].
    #[must_use]
    pub fn new(
        purpose: Purpose,
        partner: &'a str,
        target: &'a (String, String),
        method: &'a str,
        body: &[u8],
        now: i64,
        random: &[u8; 16],
    ) -> Self {
        Self {
            purpose,
            partner,
            audience: &target.0,
            method,
            path_and_query: &target.1,
            body_sha256: sha256_hex(body),
            timestamp: now,
            nonce: hex(random),
        }
    }

    /// The audience and the path with query of a URL, as they go on the wire.
    #[must_use]
    pub fn target_of(url: &Url) -> (String, String) {
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        };
        (audience_of(url.as_str()).unwrap_or_default(), path)
    }

    /// The string that is signed: ten lines joined by `\n`, without a final one —
    /// `ebc-sign-v2`, purpose, key id, partner id, audience, METHOD, path with query, hex
    /// SHA-256 of the body, timestamp, nonce.
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`] when a value cannot stand on a line (a space, a line
    /// break, a non-ASCII character) or is empty.
    pub fn canonical(&self, key_id: &str) -> Result<String, ProtocolError> {
        let ok = is_line(key_id, 64)
            && !self.partner.is_empty()
            && is_line(self.partner, 64)
            && !self.audience.is_empty()
            && is_line(self.audience, 255)
            && !self.method.is_empty()
            && is_line(self.method, 16)
            && self.path_and_query.starts_with('/')
            && is_line(self.path_and_query, 4096)
            && self.body_sha256.len() == 64
            && is_line(&self.body_sha256, 64)
            && self.timestamp >= 0
            && is_nonce(&self.nonce);
        if !ok {
            return Err(ProtocolError::Malformed);
        }
        Ok([
            PROTOCOL,
            self.purpose.label(),
            key_id,
            self.partner,
            &self.audience.to_ascii_lowercase(),
            &self.method.to_ascii_uppercase(),
            self.path_and_query,
            &self.body_sha256,
            &self.timestamp.to_string(),
            &self.nonce,
        ]
        .join("\n"))
    }
}

/// What signs a request: the shared secret, or a partner's Ed25519 private key (accepted
/// by the core only for [`Purpose::PartnerRequest`] and only once its public half is
/// registered).
#[derive(Debug, Clone)]
pub enum Signer {
    /// HMAC-SHA-256 under the key derived for the purpose.
    Shared(Secret),
    /// Ed25519.
    Ed25519(SigningKey),
}

impl Signer {
    /// The id of the signing key.
    #[must_use]
    pub fn key_id(&self) -> String {
        match self {
            Self::Shared(secret) => secret.key_id(),
            Self::Ed25519(key) => key.public_key().key_id(),
        }
    }

    /// Signs `request`.
    ///
    /// # Errors
    /// See [`Request::canonical`].
    pub fn sign(&self, request: &Request<'_>) -> Result<SignedHeaders, ProtocolError> {
        let key_id = self.key_id();
        let message = request.canonical(&key_id)?;
        let signature = match self {
            Self::Shared(secret) => {
                Signature::Hmac(hmac_sha256(&secret.derive(request.purpose), message.as_bytes()))
            }
            Self::Ed25519(key) => Signature::Ed25519(Box::new(
                <[u8; 64]>::try_from(key.sign(message.as_bytes()).as_slice())
                    .map_err(|_| ProtocolError::Malformed)?,
            )),
        };
        Ok(SignedHeaders {
            partner: request.partner.to_owned(),
            key_id,
            timestamp: request.timestamp,
            nonce: request.nonce.clone(),
            signature,
            body_sha256: request.body_sha256.clone(),
        })
    }
}

/// The six headers of a signed request, ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedHeaders {
    partner: String,
    key_id: String,
    timestamp: i64,
    nonce: String,
    signature: Signature,
    body_sha256: String,
}

impl SignedHeaders {
    /// Name and value of each header.
    #[must_use]
    pub fn pairs(&self) -> [(&'static str, String); 6] {
        [
            (HEADER_PARTNER, self.partner.clone()),
            (HEADER_KEY, self.key_id.clone()),
            (HEADER_TIMESTAMP, self.timestamp.to_string()),
            (HEADER_NONCE, self.nonce.clone()),
            (HEADER_SIGNATURE, self.signature.to_text()),
            (HEADER_CONTENT_SHA256, self.body_sha256.clone()),
        ]
    }
}

/// The headers of a request as received: well-formed, not yet verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The partner id claimed.
    pub partner: String,
    /// The key id claimed.
    pub key_id: String,
    /// The timestamp claimed.
    pub timestamp: i64,
    /// The nonce claimed.
    pub nonce: String,
    /// The signature.
    pub signature: Signature,
    /// The announced hash of the body, when the sender gave one. The receiver that relies
    /// on it must compare it with the hash of what arrives.
    pub content_sha256: Option<String>,
}

impl Received {
    /// Reads the headers through `lookup` (header names in lower case).
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`] when one is missing (but for the hash of the body,
    /// which only the core requires) or not well-formed.
    pub fn from_lookup<'h>(
        lookup: impl Fn(&'static str) -> Option<&'h str>,
    ) -> Result<Self, ProtocolError> {
        let get = |name| lookup(name).map(str::trim).ok_or(ProtocolError::Malformed);
        let partner = get(HEADER_PARTNER)?;
        let key_id = get(HEADER_KEY)?;
        let nonce = get(HEADER_NONCE)?;
        let plain = |text: &str| {
            !text.is_empty()
                && text.len() <= 64
                && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        };
        if !plain(partner) || !plain(key_id) || !is_nonce(nonce) {
            return Err(ProtocolError::Malformed);
        }
        let content_sha256 = lookup(HEADER_CONTENT_SHA256).map(str::trim);
        let is_hash =
            |t: &str| t.len() == 64 && t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if content_sha256.is_some_and(|text| !is_hash(text)) {
            return Err(ProtocolError::Malformed);
        }
        Ok(Self {
            content_sha256: content_sha256.map(str::to_owned),
            partner: partner.to_owned(),
            key_id: key_id.to_owned(),
            timestamp: parse_timestamp(get(HEADER_TIMESTAMP)?)?,
            nonce: nonce.to_owned(),
            signature: Signature::parse(get(HEADER_SIGNATURE)?)?,
        })
    }

    /// Whether the timestamp is within `window` seconds of `now`, either way. Cheap: do it
    /// before reading a body.
    ///
    /// # Errors
    /// [`ProtocolError::Stale`].
    pub fn check_time(&self, now: i64, window: i64) -> Result<(), ProtocolError> {
        within(now, self.timestamp, window, window)
    }
}

/// The keys a signature may be verified with. The caller — never the message — decides
/// which kind applies.
#[derive(Debug, Clone, Copy)]
pub enum Verifier<'a> {
    /// The shared secrets in force.
    Shared(&'a Keyring),
    /// The partner's registered public keys; a shared-secret signature is refused.
    Public(&'a [PublicKey]),
}

/// A verified request: what [`Evidence`] records.
pub type Verified = Evidence;

impl Verifier<'_> {
    /// Verifies the signature of a request whose timestamp was checked with
    /// [`Received::check_time`]. Single use is the caller's to enforce, with a
    /// [`NonceCache`] or in its database.
    ///
    /// # Errors
    /// [`ProtocolError::WrongAlgorithm`], [`ProtocolError::UnknownKey`],
    /// [`ProtocolError::BadSignature`] or [`ProtocolError::Malformed`].
    pub fn verify(
        &self,
        received: &Received,
        purpose: Purpose,
        audience: &str,
        method: &str,
        path_and_query: &str,
        body_sha256: &str,
    ) -> Result<Verified, ProtocolError> {
        let request = Request {
            purpose,
            partner: &received.partner,
            audience,
            method,
            path_and_query,
            body_sha256: body_sha256.to_owned(),
            timestamp: received.timestamp,
            nonce: received.nonce.clone(),
        };
        let message = request.canonical(&received.key_id)?;
        let genuine = match (self, &received.signature) {
            (Self::Shared(ring), Signature::Hmac(mac)) => {
                let secret = ring.find(&received.key_id).ok_or(ProtocolError::UnknownKey)?;
                ct_eq(&hmac_sha256(&secret.derive(purpose), message.as_bytes()), mac)
            }
            (Self::Public(keys), Signature::Ed25519(signature)) => keys
                .iter()
                .find(|key| key.key_id() == received.key_id)
                .ok_or(ProtocolError::UnknownKey)?
                .verifies(message.as_bytes(), signature.as_slice()),
            _ => return Err(ProtocolError::WrongAlgorithm),
        };
        if !genuine {
            return Err(ProtocolError::BadSignature);
        }
        Ok(Evidence {
            purpose: purpose.label().to_owned(),
            key_id: received.key_id.clone(),
            partner: received.partner.clone(),
            audience: audience.to_ascii_lowercase(),
            method: method.to_ascii_uppercase(),
            path_and_query: path_and_query.to_owned(),
            body_sha256: request.body_sha256,
            timestamp: received.timestamp,
            nonce: received.nonce.clone(),
            signature: received.signature.to_text(),
        })
    }
}

/// A verified request, kept as a record of who asked for what.
///
/// Signed with Ed25519 it is **evidence against the partner**: only the holder of the
/// private key could produce it, and anybody can check it with the registered public key
/// ([`Evidence::proves`]). Signed with the shared secret it proves nothing to a third
/// party: both sides could have produced it.
///
/// The body itself is not kept, only its SHA-256: whoever kept the body can show that it
/// is the one that was signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// The purpose label.
    pub purpose: String,
    /// The key that signed.
    pub key_id: String,
    /// The partner.
    pub partner: String,
    /// The host the request was addressed to.
    pub audience: String,
    /// HTTP method.
    pub method: String,
    /// Path and query.
    pub path_and_query: String,
    /// SHA-256 of the body.
    pub body_sha256: String,
    /// Unix seconds.
    pub timestamp: i64,
    /// The nonce.
    pub nonce: String,
    /// `hmac-sha256=…` or `ed25519=…`.
    pub signature: String,
}

impl Evidence {
    /// The exact string that was signed.
    #[must_use]
    pub fn signed_string(&self) -> String {
        [
            PROTOCOL,
            &self.purpose,
            &self.key_id,
            &self.partner,
            &self.audience,
            &self.method,
            &self.path_and_query,
            &self.body_sha256,
            &self.timestamp.to_string(),
            &self.nonce,
        ]
        .join("\n")
    }

    /// Whether the record is an Ed25519 signature by `key`: proof that the holder of the
    /// private key made the request.
    #[must_use]
    pub fn proves(&self, key: &PublicKey) -> bool {
        match Signature::parse(&self.signature) {
            Ok(Signature::Ed25519(signature)) => {
                key.verifies(self.signed_string().as_bytes(), signature.as_slice())
            }
            _ => false,
        }
    }
}

/// The single value of `name` in a query; repeated parameters are refused, so that two
/// parsers can never read two different values.
fn one<'q>(pairs: &'q [(String, String)], name: &str) -> Result<&'q str, ProtocolError> {
    let mut found = pairs.iter().filter(|(key, _)| key == name).map(|(_, value)| value.as_str());
    match (found.next(), found.next()) {
        (Some(value), None) => Ok(value),
        _ => Err(ProtocolError::Malformed),
    }
}

fn pairs_of(query: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

/// The parameters of a link or licence request (§4.5). They are not secret and prove
/// nothing by themselves: the signature is in the headers and covers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRequest {
    /// `ebc_gift`: the core's gift id.
    pub gift_id: String,
    /// `ebc_order`: the partner's order reference (empty when the gift has none).
    pub order_ref: String,
    /// `ebc_claim`: which claim of the gift this is, from 1. The same claim may ask for a
    /// second link; the partner can apply its own rule or stamp the number in the file.
    pub claim: u32,
}

impl LinkRequest {
    /// Appends the parameters to the partner's endpoint URL.
    pub fn append_to(&self, url: &mut Url) {
        url.query_pairs_mut()
            .append_pair("ebc_gift", &self.gift_id)
            .append_pair("ebc_order", &self.order_ref)
            .append_pair("ebc_claim", &self.claim.to_string());
    }

    /// Reads them from a query string.
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`].
    pub fn parse(query: &str) -> Result<Self, ProtocolError> {
        let pairs = pairs_of(query);
        let gift_id = one(&pairs, "ebc_gift")?;
        let order_ref = one(&pairs, "ebc_order")?;
        let claim = one(&pairs, "ebc_claim")?;
        if gift_id.is_empty()
            || !is_line(gift_id, 128)
            || order_ref.len() > 512
            || order_ref.chars().any(char::is_control)
        {
            return Err(ProtocolError::Malformed);
        }
        Ok(Self {
            gift_id: gift_id.to_owned(),
            order_ref: order_ref.to_owned(),
            claim: claim.parse().map_err(|_| ProtocolError::Malformed)?,
        })
    }
}

/// The signed parameters that send a recipient's browser to a store's activation page
/// (§4.3): `ebc_gift`, `ebc_order`, `ebc_ts`, `ebc_key`, `ebc_sig`.
///
/// The recipient sees them. They say "eBook Cadeau vouches that this visitor holds the
/// card of this gift" and must open nothing but the activation page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// The core's gift id.
    pub gift_id: String,
    /// The partner's order reference (empty when the gift has none).
    pub order_ref: String,
    /// When the core signed.
    pub timestamp: i64,
}

impl Redirect {
    /// The string that is signed: eight lines joined by `\n` — `ebc-sign-v2`, `redirect`,
    /// key id, partner id, audience, gift id, order reference, timestamp.
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`] when a value contains a control character.
    pub fn canonical(
        &self,
        key_id: &str,
        partner: &str,
        audience: &str,
    ) -> Result<String, ProtocolError> {
        let ok = is_line(key_id, 64)
            && is_line(partner, 64)
            && is_line(audience, 255)
            && !self.gift_id.is_empty()
            && is_line(&self.gift_id, 128)
            && self.order_ref.len() <= 512
            && !self.order_ref.chars().any(char::is_control)
            && self.timestamp >= 0;
        if !ok {
            return Err(ProtocolError::Malformed);
        }
        Ok([
            PROTOCOL,
            Purpose::Redirect.label(),
            key_id,
            partner,
            &audience.to_ascii_lowercase(),
            &self.gift_id,
            &self.order_ref,
            &self.timestamp.to_string(),
        ]
        .join("\n"))
    }

    /// `url` with the signed parameters appended.
    ///
    /// # Errors
    /// See [`canonical`](Self::canonical).
    pub fn signed_url(
        &self,
        secret: &Secret,
        partner: &str,
        url: &Url,
    ) -> Result<Url, ProtocolError> {
        let audience = audience_of(url.as_str()).ok_or(ProtocolError::Malformed)?;
        let key_id = secret.key_id();
        let message = self.canonical(&key_id, partner, &audience)?;
        let mac = hmac_sha256(&secret.derive(Purpose::Redirect), message.as_bytes());
        let mut target = url.clone();
        target
            .query_pairs_mut()
            .append_pair("ebc_gift", &self.gift_id)
            .append_pair("ebc_order", &self.order_ref)
            .append_pair("ebc_ts", &self.timestamp.to_string())
            .append_pair("ebc_key", &key_id)
            .append_pair("ebc_sig", &hex(&mac));
        Ok(target)
    }

    /// Verifies the parameters of a query string, at most [`REDIRECT_MAX_AGE_SECS`] old.
    ///
    /// # Errors
    /// See [`ProtocolError`].
    pub fn verify(
        query: &str,
        keys: &Keyring,
        partner: &str,
        audience: &str,
        now: i64,
    ) -> Result<Self, ProtocolError> {
        let pairs = pairs_of(query);
        let redirect = Self {
            gift_id: one(&pairs, "ebc_gift")?.to_owned(),
            order_ref: one(&pairs, "ebc_order")?.to_owned(),
            timestamp: parse_timestamp(one(&pairs, "ebc_ts")?)?,
        };
        let key_id = one(&pairs, "ebc_key")?;
        let mac = unhex(one(&pairs, "ebc_sig")?)
            .filter(|mac| mac.len() == 32)
            .ok_or(ProtocolError::Malformed)?;
        let message = redirect.canonical(key_id, partner, audience)?;
        within(now, redirect.timestamp, REDIRECT_MAX_AGE_SECS, LINK_REQUEST_WINDOW_SECS)?;
        let secret = keys.find(key_id).ok_or(ProtocolError::UnknownKey)?;
        if ct_eq(&hmac_sha256(&secret.derive(Purpose::Redirect), message.as_bytes()), &mac) {
            Ok(redirect)
        } else {
            Err(ProtocolError::BadSignature)
        }
    }
}

/// Everything a partner needs to receive messages from the core: it checks the headers,
/// the window, the signature, the audience and single use.
#[derive(Debug)]
pub struct CoreInbox {
    partner: String,
    audience: String,
    keys: Keyring,
    nonces: NonceCache,
}

impl CoreInbox {
    /// An inbox for the partner `partner`, whose endpoints are on the host of
    /// `public_url` (the host registered in the core's URLs, **not** the `Host` header of
    /// a request).
    ///
    /// # Errors
    /// [`ProtocolError::Malformed`] when `public_url` has no host.
    pub fn new(partner: &str, public_url: &str, keys: Keyring) -> Result<Self, ProtocolError> {
        Ok(Self {
            partner: partner.to_owned(),
            audience: audience_of(public_url).ok_or(ProtocolError::Malformed)?,
            keys,
            nonces: NonceCache::default(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn accept<'h>(
        &self,
        purpose: Purpose,
        window: i64,
        method: &str,
        path_and_query: &str,
        headers: impl Fn(&'static str) -> Option<&'h str>,
        body: &[u8],
        now: i64,
    ) -> Result<Evidence, ProtocolError> {
        let received = Received::from_lookup(headers)?;
        if received.partner != self.partner {
            return Err(ProtocolError::UnknownKey);
        }
        received.check_time(now, window)?;
        let evidence = Verifier::Shared(&self.keys).verify(
            &received,
            purpose,
            &self.audience,
            method,
            path_and_query,
            &sha256_hex(body),
        )?;
        // Until the timestamp can no longer pass the window.
        let until = received.timestamp.saturating_add(window).saturating_add(1);
        if self.nonces.use_once(&received.nonce, now, until) {
            Ok(evidence)
        } else {
            Err(ProtocolError::Replayed)
        }
    }

    /// Accepts a request for a download link (`GET {delivery.url}?ebc_gift=…`), once.
    /// `path_and_query` is the request line's.
    ///
    /// # Errors
    /// See [`ProtocolError`].
    pub fn link_request<'h>(
        &self,
        path_and_query: &str,
        headers: impl Fn(&'static str) -> Option<&'h str>,
        now: i64,
    ) -> Result<LinkRequest, ProtocolError> {
        self.fetch(Purpose::LinkRequest, path_and_query, headers, now)
    }

    /// Accepts a request for a licence file, once.
    ///
    /// # Errors
    /// See [`ProtocolError`].
    pub fn licence_request<'h>(
        &self,
        path_and_query: &str,
        headers: impl Fn(&'static str) -> Option<&'h str>,
        now: i64,
    ) -> Result<LinkRequest, ProtocolError> {
        self.fetch(Purpose::LicenceRequest, path_and_query, headers, now)
    }

    fn fetch<'h>(
        &self,
        purpose: Purpose,
        path_and_query: &str,
        headers: impl Fn(&'static str) -> Option<&'h str>,
        now: i64,
    ) -> Result<LinkRequest, ProtocolError> {
        let query = path_and_query.split_once('?').map_or("", |(_, query)| query);
        let request = LinkRequest::parse(query)?;
        self.accept(purpose, LINK_REQUEST_WINDOW_SECS, "GET", path_and_query, headers, b"", now)?;
        Ok(request)
    }

    /// Accepts a webhook (`POST`), once.
    ///
    /// # Errors
    /// See [`ProtocolError`].
    pub fn webhook<'h>(
        &self,
        path_and_query: &str,
        headers: impl Fn(&'static str) -> Option<&'h str>,
        body: &[u8],
        now: i64,
    ) -> Result<(), ProtocolError> {
        self.accept(
            Purpose::Webhook,
            WEBHOOK_WINDOW_SECS,
            "POST",
            path_and_query,
            headers,
            body,
            now,
        )
        .map(|_| ())
    }

    /// Accepts the parameters of a browser redirect to the activation page (they may be
    /// used again within their lifetime: people reload pages).
    ///
    /// # Errors
    /// See [`ProtocolError`].
    pub fn redirect(&self, query: &str, now: i64) -> Result<Redirect, ProtocolError> {
        Redirect::verify(query, &self.keys, &self.partner, &self.audience, now)
    }
}
