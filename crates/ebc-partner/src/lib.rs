//! The eBook Cadeau **partner protocol, version 2** (`docs/api.md` §4), in one place: the
//! core (`ebc-server`), the shelf (`ebc-shelf`) and the demo stores all sign and verify
//! with this crate. It performs no I/O and never reads the clock or a random source: the
//! caller passes the time and the random bytes.
//!
//! # The protocol in one page
//!
//! A partner and the core share one secret ([`Secret`]). It is never used as a key: each
//! **purpose** ([`Purpose`]) has its own key, derived with a label, so that a signature
//! made for one purpose is worthless for another.
//!
//! | Purpose | From → to | Carried by | Valid | Single use |
//! |---|---|---|---|---|
//! | [`Purpose::PartnerRequest`] | partner → core | headers | ±300 s | yes |
//! | [`Purpose::Redirect`] | core → store, through the recipient's browser | URL parameters | 900 s | no (a page may be reloaded) |
//! | [`Purpose::LinkRequest`] | core → partner's file endpoint | headers | ±60 s | yes |
//! | [`Purpose::LicenceRequest`] | core → store's licence endpoint | headers | ±60 s | yes |
//! | [`Purpose::Webhook`] | core → partner | headers | ±300 s | yes |
//!
//! The string that is signed is a list of lines, none of which can contain a line break
//! ([`Request::canonical`], [`Redirect::canonical`]): purpose, key id, partner id,
//! audience (the host the message is for), then the content. Two different messages can
//! therefore never produce the same string.
//!
//! A partner may register an Ed25519 **public key** for its requests to the core
//! ([`PublicKey`]). The core then refuses the shared secret for that direction: what the
//! core stores cannot be used to impersonate the partner, and a signed order is evidence
//! of who placed it ([`Evidence`]).
//!
//! # Entry points
//!
//! * To send a signed request: [`Signer::sign`] on a [`Request`], then
//!   [`SignedHeaders::pairs`].
//! * To check one: [`Received::from_lookup`], then [`Verifier::verify`].
//! * Partners receiving from the core: [`CoreInbox`] does all of it — headers, window,
//!   signature, single use, parameters — for link requests, licence requests, webhooks
//!   and redirects.
//! * Keys: [`Secret::generate`], [`Secret::parse`], [`Keyring`], [`SigningKey`].
//! * URLs: [`check_url`] (https unless development), [`is_public_ip`], [`audience_of`].
//! * Behind a reverse proxy: [`ProxyHeader`] reads the client's address.

#![forbid(unsafe_code)]

mod bytes;
mod keys;
mod message;
mod net;
mod nonce;

pub use bytes::{ct_eq, hex, hmac_sha256, sha256_hex, unhex};
pub use keys::{KeyError, Keyring, PublicKey, Purpose, Secret, SecretPolicy, SigningKey};
pub use message::{
    CoreInbox, Evidence, HEADER_CONTENT_SHA256, HEADER_KEY, HEADER_NONCE, HEADER_PARTNER,
    HEADER_SIGNATURE, HEADER_TIMESTAMP, LINK_REQUEST_WINDOW_SECS, LinkRequest, NONCE_HEX_LEN,
    PARTNER_REQUEST_WINDOW_SECS, ProtocolError, REDIRECT_MAX_AGE_SECS, Received, Redirect, Request,
    Signature, SignedHeaders, Signer, Verified, Verifier, WEBHOOK_WINDOW_SECS,
};
pub use net::{
    ProxyHeader, UrlError, audience_of, check_url, is_loopback_host, is_private_host, is_public_ip,
};
pub use nonce::NonceCache;
