//! Storage: the records the server keeps, the [`Store`] persistence trait and its two
//! implementations ([`MemoryStore`], [`FileStore`]).
//!
//! **No book file and no licence is ever stored here**: books are served by partners
//! (`partner_file`), licences are held in memory for their session. The blobs are
//! partners' cover images and the card PDFs uploaded for a print order.
//!
//! The whole data set ([`Db`]) is held in memory by a [`Database`], which serialises
//! every change and commits it before anybody sees it: the events it caused are appended
//! to the event log ([`crate::audit`]), then the new snapshot replaces the old one, then
//! the memory follows. When the disk refuses, nothing has happened: the log is cut back,
//! the memory is unchanged, and the caller gets the error.
//!
//! [`FileStore`] writes the snapshot as `db.json` (temporary file, flush, rename, flush of
//! the directory) under `EBC_DATA_DIR`, and keeps the blobs next to it, named by their
//! SHA-256 (`files/<sha256>`). It holds an exclusive lock on the directory: a second
//! process is refused.
//!
//! **Limits, stated plainly**: a snapshot is rewritten and flushed on every change, which
//! is fine for thousands of gifts and wrong for millions. Swapping in a real database only
//! needs another `Store`.
//!
//! No clear gift code, pair code or download token is ever stored: only HMACs and
//! hashes (see [`crate::codes`]).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use ebc_model::{BookMeta, Delivery, GiftStatus, Locale};
use ebc_partner::Evidence;
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEvent, AuditHead};
use crate::files;

/// The storage failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// Reading or writing the data directory failed.
    #[error("storage i/o: {0}")]
    Io(String),
    /// The snapshot on disk cannot be understood.
    #[error("storage is corrupt: {0}")]
    Corrupt(String),
    /// The data directory was never initialised: probably the wrong one.
    #[error(
        "{0} is not an eBook Cadeau data directory: check EBC_DATA_DIR and its mount, or run \
         `ebc-server init` once to start with an empty service"
    )]
    NotInitialised(String),
    /// There was a database here and it is gone.
    #[error(
        "{0}: db.json is missing although this directory had one: restore a backup of db.json \
         next to the existing audit.log (README, \"Backup and restore\")"
    )]
    Missing(String),
    /// Another process uses the data directory.
    #[error("{0} is in use by another ebc-server process")]
    Locked(String),
    /// A blob name that is not a SHA-256 in hexadecimal.
    #[error("invalid blob name")]
    InvalidBlobName,
}

/// A stored image or PDF attached to a gift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobRef {
    /// SHA-256 of the bytes (the blob name).
    pub sha256: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// Sniffed media type.
    pub media_type: String,
}

/// A print order forwarded to the print provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintOrderRecord {
    /// The provider's order id.
    pub order_id: String,
    /// The product ordered.
    pub product: String,
    /// Copies ordered.
    #[serde(default = "one")]
    pub quantity: u32,
    /// When the order was placed.
    pub created_at: i64,
}

const fn one() -> u32 {
    1
}

const fn five() -> u32 {
    5
}

/// What the partner said about the sale, for its own statements. The service does not
/// check it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaleInfo {
    /// Public price of the book, in hundredths of the currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<u32>,
    /// ISO 4217 code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// ISO 3166-1 alpha-2 code of the territory of sale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub territory: Option<String>,
}

/// One gift, as stored. Unlike [`ebc_model::Gift`] it never holds the clear code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftRecord {
    /// Non-secret identifier (`g_…`).
    pub id: String,
    /// HMAC of the current code ([`crate::codes::gift_code_hash`]).
    pub code_hash: String,
    /// Partner gifts only: the nonce the code is derived from
    /// ([`crate::codes::derive_gift_code`]), so that the card can be rendered server-side.
    #[serde(default)]
    pub code_nonce: Option<String>,
    /// Counter that goes with [`code_nonce`](Self::code_nonce).
    #[serde(default)]
    pub code_counter: u32,
    /// Id of the code secret the code was derived and hashed with.
    #[serde(default)]
    pub code_key_id: String,
    /// Partner that created the gift (every gift has one; `None` only in records written
    /// before the creator API was removed).
    #[serde(default)]
    pub partner: Option<String>,
    /// The partner's order reference.
    #[serde(default)]
    pub order_ref: Option<String>,
    /// The book.
    pub book: BookMeta,
    /// Who gives.
    #[serde(default)]
    pub giver_name: Option<String>,
    /// Who receives.
    #[serde(default)]
    pub recipient_name: Option<String>,
    /// Personal message.
    #[serde(default)]
    pub message: Option<String>,
    /// Language of the pages.
    #[serde(default)]
    pub locale: Locale,
    /// How the book is delivered.
    pub delivery: Delivery,
    /// The rights basis the partner declared for the cover (`none` unless declared): a
    /// cover is only printed on a card under a declared basis.
    #[serde(default)]
    pub cover_rights: crate::card::CoverRights,
    /// Credit of the cover (illustrator, photographer), printed with it.
    #[serde(default)]
    pub cover_credit: Option<String>,
    /// Status last recorded (expiry is applied on read, see [`GiftRecord::status_at`]).
    pub status: GiftStatus,
    /// Creation time.
    pub created_at: i64,
    /// Optional expiry.
    #[serde(default)]
    pub expires_at: Option<i64>,
    /// Optional reveal date: no action before it.
    #[serde(default)]
    pub reveal_at: Option<i64>,
    /// First claim.
    #[serde(default)]
    pub redeemed_at: Option<i64>,
    /// Latest claim.
    #[serde(default)]
    pub last_claim_at: Option<i64>,
    /// Claims with the current code: download sessions minted, files sent to a device,
    /// redirects.
    #[serde(default)]
    pub claims: u32,
    /// Claims this gift allows per code.
    #[serde(default = "five")]
    pub max_claims: u32,
    /// Claims since the gift was created, whatever the code.
    #[serde(default)]
    pub total_claims: u32,
    /// Number of the latest claim (`ebc_claim`). Not reused when a claim fails.
    #[serde(default)]
    pub last_claim: u32,
    /// Times the code was replaced.
    #[serde(default)]
    pub reissues: u32,
    /// Set while the partner has suspended the gift.
    #[serde(default)]
    pub suspended_at: Option<i64>,
    /// Set while the operator of the service has suspended the gift. The partner cannot
    /// lift it.
    #[serde(default)]
    pub operator_suspended_at: Option<i64>,
    /// Whether the operator withdrew the cover of this very gift: none is accepted.
    #[serde(default)]
    pub cover_refused: bool,
    /// Whether the recipient may have the file sent to a device, as far as this gift is
    /// concerned (the partner's `send_to_device` and `EBC_SMTP_URL` are needed too).
    #[serde(default)]
    pub allow_send: bool,
    /// What the partner said about the sale.
    #[serde(default)]
    pub sale: SaleInfo,
    /// The signed request that created the gift.
    #[serde(default)]
    pub created_by: Option<Evidence>,
    /// Reseller confirmation: SHA-256 of the `account_ref` (the reference itself is not
    /// kept).
    #[serde(default)]
    pub account_ref_hash: Option<String>,
    /// The cover the partner supplied.
    #[serde(default)]
    pub cover: Option<BlobRef>,
    /// The card PDF the partner uploaded for a print order.
    #[serde(default)]
    pub card_pdf: Option<BlobRef>,
    /// When it was uploaded.
    #[serde(default)]
    pub card_pdf_at: Option<i64>,
    /// Print orders placed for this gift.
    #[serde(default)]
    pub print_orders: Vec<PrintOrderRecord>,
    /// Times at which the file was sent to a device address (addresses are not kept).
    #[serde(default)]
    pub sends: Vec<i64>,
    /// When the gift was cancelled (retention of cancelled gifts runs from here).
    #[serde(default)]
    pub ended_at: Option<i64>,
    /// When the record was anonymised after the retention period (`EBC_RETENTION_DAYS`):
    /// names, message, sendings and files are gone; id, status, dates and code hash stay
    /// so that the code keeps answering `410` and the partner can still read the status.
    #[serde(default)]
    pub anonymised_at: Option<i64>,
    /// When names and message were deleted because the first claim is older than
    /// `EBC_RETENTION_AFTER_CLAIM_DAYS` (the gift keeps working without them).
    #[serde(default)]
    pub personal_data_deleted_at: Option<i64>,
}

impl GiftRecord {
    /// The status to act on at `now`: a claimable gift past its expiry is `Expired`.
    #[must_use]
    pub fn status_at(&self, now: i64) -> GiftStatus {
        if self.status.allows_claim() && self.expires_at.is_some_and(|at| now >= at) {
            GiftStatus::Expired
        } else {
            self.status
        }
    }

    /// Whether the retention period of a cancelled or expired gift is over at `now`.
    #[must_use]
    pub fn retention_over(&self, now: i64, retention_secs: i64) -> bool {
        let ended = match self.status_at(now) {
            GiftStatus::Cancelled => self.ended_at,
            GiftStatus::Expired => self.expires_at,
            _ => None,
        };
        ended.is_some_and(|at| now.saturating_sub(at) >= retention_secs)
    }

    /// Forgets the personal data of the gift: names and message (the book stays, it is
    /// not about a person). Files are handled by the caller.
    pub fn forget_personal_data(&mut self) {
        self.giver_name = None;
        self.recipient_name = None;
        self.message = None;
        self.sends.clear();
    }

    /// Whether names and message have outlived their retention after the first claim
    /// (`retention_secs` after `redeemed_at`) at `now`.
    #[must_use]
    pub fn claim_retention_over(&self, now: i64, retention_secs: i64) -> bool {
        self.redeemed_at.is_some_and(|at| now.saturating_sub(at) >= retention_secs)
    }

    /// Takes the cover (with its credit) and the uploaded card off the gift; returns the
    /// blobs they used.
    pub(crate) fn take_files(&mut self) -> Vec<String> {
        self.cover_credit = None;
        self.card_pdf_at = None;
        [self.cover.take(), self.card_pdf.take()].into_iter().flatten().map(|b| b.sha256).collect()
    }

    /// Since when the gift can no longer be claimed at `now`: cancelled, expired, used up
    /// or in an account.
    #[must_use]
    pub fn closed_since(&self, now: i64) -> Option<i64> {
        match self.status_at(now) {
            GiftStatus::Cancelled => self.ended_at,
            GiftStatus::Expired => self.expires_at,
            GiftStatus::Exhausted | GiftStatus::Fulfilled => self.last_claim_at,
            _ => None,
        }
    }

    /// Until when the partner needs its order reference: `retention_secs` after the gift can
    /// no longer be claimed, and not before the end of its validity — a gift without one is
    /// served for [`SERVICE_SECS`] after its creation, also once it is in an account. `None`
    /// while the gift can be claimed without a limit.
    #[must_use]
    pub fn order_ref_kept_until(&self, now: i64, retention_secs: i64) -> Option<i64> {
        let closed = self.closed_since(now)?.saturating_add(retention_secs);
        if self.status == GiftStatus::Cancelled {
            return Some(closed);
        }
        let service =
            self.expires_at.unwrap_or_else(|| self.created_at.saturating_add(SERVICE_SECS));
        Some(closed.max(service))
    }

    /// Whether the names and the message have outlived their retention at `now`: the
    /// period after the first claim, or the one after creation when nobody claimed.
    #[must_use]
    pub fn personal_data_due(&self, now: i64, policy: &PurgePolicy) -> bool {
        match self.redeemed_at {
            Some(_) => self.claim_retention_over(now, policy.retention_after_claim_secs),
            None => now.saturating_sub(self.created_at) >= policy.retention_unclaimed_secs,
        }
    }

    /// Counts the claim `number` (0: unknown) at `at`: the first one starts the retention
    /// period, the last allowed one exhausts the gift.
    pub(crate) fn count_claim(&mut self, number: u32, at: i64) {
        self.claims = self.claims.saturating_add(1);
        self.total_claims = self.total_claims.saturating_add(1);
        self.last_claim = self.last_claim.max(number);
        self.last_claim_at = Some(at);
        self.redeemed_at.get_or_insert(at);
        if self.status == GiftStatus::Created {
            self.status = GiftStatus::Redeemed;
        }
        let capped = !matches!(self.delivery, Delivery::ResellerRedirect { .. });
        if capped && self.status == GiftStatus::Redeemed && self.claims >= self.max_claims {
            self.status = GiftStatus::Exhausted;
        }
    }

    /// Whether the gift may be shown and claimed at `now` (reveal date reached).
    #[must_use]
    pub fn is_revealed_at(&self, now: i64) -> bool {
        self.reveal_at.is_none_or(|at| now >= at)
    }
}

/// A download session: a short-lived URL token giving access to one file — a licence
/// held in memory for the session, or the file a partner serves (`partner_file`: the
/// session URL redirects to a download link of the partner).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    /// The gift.
    pub gift_id: String,
    /// The number of the claim that opened the session.
    #[serde(default)]
    pub claim: u32,
    /// Links the partner was asked for during the session.
    #[serde(default)]
    pub links: u32,
    /// ASCII file name used in the URL and as `filename=`.
    pub file_name: String,
    /// Full file name offered through `filename*`.
    pub display_name: String,
    /// Media type served.
    pub media_type: String,
    /// SHA-256 of the licence (empty for a partner file).
    pub sha256: String,
    /// Size in bytes (0: unknown, for a partner file that did not say).
    pub size_bytes: u64,
    /// When the session ends.
    pub expires_at: i64,
    /// Device class chosen when the session was minted (`kobo`, `mobile`…).
    #[serde(default)]
    pub device: String,
    /// Whether the partner serves the file: `GET /d/…` redirects to a download link
    /// obtained from the partner instead of serving the licence.
    #[serde(default)]
    pub partner_file: bool,
}

/// A live pair code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairRecord {
    /// The gift.
    pub gift_id: String,
    /// When the code stops working.
    pub expires_at: i64,
}

/// What an idempotent request produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IdempotentOutcome {
    /// A response replayed as stored.
    Response {
        /// HTTP status.
        status: u16,
        /// JSON body.
        body: String,
    },
    /// A response that carried a gift code: rebuilt on replay from the gift's nonce, so
    /// that the clear code is not stored here either.
    GiftCode {
        /// HTTP status.
        status: u16,
        /// The gift.
        gift_id: String,
        /// Whether the response was a reissue (no `id`/`status` members).
        reissue: bool,
    },
}

/// A remembered `Idempotency-Key`, or a used request signature (a nonce).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdempotencyRecord {
    /// SHA-256 of the request body.
    pub body_sha256: String,
    /// For a used nonce: the signature it came with. The same nonce with another
    /// signature is not a retry.
    #[serde(default)]
    pub signature: Option<String>,
    /// When the key was first seen.
    pub created_at: i64,
    /// What to answer on replay.
    pub outcome: IdempotentOutcome,
    /// When the record may be forgotten; `None`: after the idempotency TTL. Signature
    /// records only need to outlive the timestamp window of the signature.
    #[serde(default)]
    pub expires_at: Option<i64>,
}

impl IdempotencyRecord {
    /// Whether the record still counts at `now`.
    #[must_use]
    pub fn is_live(&self, now: i64, idempotency_ttl_secs: i64) -> bool {
        match self.expires_at {
            Some(at) => now < at,
            None => now.saturating_sub(self.created_at) < idempotency_ttl_secs,
        }
    }
}

/// What [`Db::purge`] drops, and when (all in seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurgePolicy {
    /// Lifetime of a remembered `Idempotency-Key`.
    pub idempotency_ttl_secs: i64,
    /// Time a cancelled or expired gift is kept before it is anonymised.
    pub retention_secs: i64,
    /// Time names and message are kept after the first claim of a gift.
    pub retention_after_claim_secs: i64,
    /// Time names and message are kept after the creation of a gift nobody claimed.
    pub retention_unclaimed_secs: i64,
    /// Time an uploaded card PDF is kept.
    pub retention_card_pdf_secs: i64,
    /// Time the partner's order reference is kept once the gift can no longer be claimed.
    pub retention_order_ref_secs: i64,
    /// Time the rest of the record — title, dates, code hash, no name — is kept once the
    /// gift can no longer be claimed; never less than the order reference.
    pub retention_record_secs: i64,
}

/// How long a gift without an end of validity is served at least, after its creation (five
/// years): its order reference is kept until then.
pub const SERVICE_SECS: i64 = 1_826 * 86_400;
/// Age at which the current file of the event log is archived.
pub const LOG_FILE_SECS: i64 = 30 * 86_400;
/// Largest step back of the clock taken as a correction, not as a jump.
pub const MAX_CORRECTION_SECS: i64 = 3_600;
/// Partner of what the operator does for all partners. No partner can have this id.
pub const EVERY_PARTNER: &str = "*";
/// Longest silence of the clock taken as normal: beyond, the clock jumped or the service
/// was stopped, and nothing is deleted for [`HOLD_SECS`].
pub const MAX_CLOCK_STEP_SECS: i64 = 2 * 86_400;
/// How long deletions wait after a clock jump, in either direction. A wrong clock that is
/// put right within this time has deleted nothing.
pub const HOLD_SECS: i64 = 7 * 86_400;
/// Time a notice is kept, with the name and address of its author.
pub const NOTICE_RETENTION_SECS: i64 = 365 * 86_400;

/// An ISBN, or a prefix of ISBNs, for which a partner accepts no gift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRecord {
    /// `b_…`.
    pub id: String,
    /// The partner whose gifts are concerned.
    pub partner: String,
    /// 13 digits for one ISBN, fewer for a prefix (a publisher).
    pub prefix: String,
    /// Whether existing gifts are suspended too, as long as the block is there.
    pub urgent: bool,
    /// The partner's note to itself. Never shown to recipients.
    #[serde(default)]
    pub reason: Option<String>,
    /// When it was added.
    pub created_at: i64,
}

/// A cover a partner may no longer print.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithdrawnCover {
    /// The partner.
    pub partner: String,
    /// The ISBN, 13 digits.
    pub isbn: String,
    /// Since when.
    pub at: i64,
}

/// A notice sent with the form (DSA art. 16). Gift codes were masked before it got here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeRecord {
    /// `n_…`: the reference given to the sender.
    pub id: String,
    /// When it arrived.
    pub at: i64,
    /// What it is about, as typed.
    pub location: String,
    /// The gift a typed code stood for.
    #[serde(default)]
    pub gift_id: Option<String>,
    /// Why the content is thought to be illegal.
    pub explanation: String,
    /// The sender's name.
    #[serde(default)]
    pub name: Option<String>,
    /// The sender's e-mail address.
    #[serde(default)]
    pub email: Option<String>,
}

/// A webhook event not yet acknowledged by the partner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookRecord {
    /// Recipient.
    pub partner: String,
    /// The JSON event, exactly as it is (re)sent.
    pub body: String,
    /// When the event happened.
    pub created_at: i64,
}

/// Everything the server remembers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Db {
    /// Gifts by id.
    #[serde(default)]
    pub gifts: BTreeMap<String, GiftRecord>,
    /// Live codes: code hash → gift id.
    #[serde(default)]
    pub codes: BTreeMap<String, String>,
    /// Codes voided by a reissue: code hash → when. They answer `410`.
    #[serde(default)]
    pub voided: BTreeMap<String, i64>,
    /// Download sessions by token hash.
    #[serde(default)]
    pub sessions: BTreeMap<String, SessionRecord>,
    /// Pair codes by code hash.
    #[serde(default)]
    pub pairs: BTreeMap<String, PairRecord>,
    /// Idempotency keys by `partner \n method \n path \n key`.
    #[serde(default)]
    pub idempotency: BTreeMap<String, IdempotencyRecord>,
    /// Webhook outbox by event id.
    #[serde(default)]
    pub webhooks: BTreeMap<String, WebhookRecord>,
    /// ISBN blocks of the partners, by id.
    #[serde(default)]
    pub blocks: BTreeMap<String, BlockRecord>,
    /// Covers withdrawn by the partners.
    #[serde(default)]
    pub withdrawn_covers: Vec<WithdrawnCover>,
    /// The operator's blocks (`EBC_BLOCKLIST`) as last applied: prefix → urgent. The file is
    /// what counts; this tells what changed, for the log.
    #[serde(default)]
    pub operator_blocks: BTreeMap<String, bool>,
    /// Notices received, by reference.
    #[serde(default)]
    pub notices: BTreeMap<String, NoticeRecord>,
    /// The last line of the event log this snapshot knows of.
    #[serde(default)]
    pub audit_head: AuditHead,
    /// First line and time of the current file of the event log; `None` when it is empty.
    #[serde(default)]
    pub log_file_since: Option<(u64, i64)>,
    /// When the service last looked at the clock ([`Db::purge`]).
    #[serde(default)]
    pub last_seen_at: i64,
    /// Nothing is deleted before this time: the clock jumped.
    #[serde(default)]
    pub purge_hold_until: Option<i64>,
    /// Events of the change being made, for the log.
    #[serde(skip)]
    pub(crate) events: Vec<AuditEvent>,
    /// Blobs the change being made no longer needs.
    #[serde(skip)]
    pub(crate) released: Vec<String>,
}

impl Db {
    /// Whether any record still needs the blob `sha256`.
    #[must_use]
    pub fn blob_in_use(&self, sha256: &str) -> bool {
        self.gifts.values().any(|g| {
            g.cover.as_ref().is_some_and(|c| c.sha256 == sha256)
                || g.card_pdf.as_ref().is_some_and(|c| c.sha256 == sha256)
        })
    }

    /// Adds an event to the log, with this change.
    pub(crate) fn log(&mut self, event: AuditEvent) {
        self.events.push(event);
    }

    /// Ends the download sessions and pair codes of a gift.
    pub(crate) fn end_sessions(&mut self, gift_id: &str) {
        self.sessions.retain(|_, session| session.gift_id != gift_id);
        self.pairs.retain(|_, pair| pair.gift_id != gift_id);
    }

    /// The block of `partner` that covers `isbn`, an urgent one first.
    #[must_use]
    pub fn block_for(&self, partner: &str, isbn: &str) -> Option<&BlockRecord> {
        self.blocks
            .values()
            .filter(|block| block.partner == partner && isbn.starts_with(&block.prefix))
            .max_by_key(|block| block.urgent)
    }

    /// Whether the cover of `isbn` was withdrawn for `partner`, by itself or by the operator.
    #[must_use]
    pub fn cover_withdrawn(&self, partner: &str, isbn: &str) -> bool {
        self.withdrawn_covers
            .iter()
            .any(|w| w.isbn == isbn && (w.partner == partner || w.partner == EVERY_PARTNER))
    }

    /// Withdraws the cover of `isbn` for `partner` ([`EVERY_PARTNER`]: for all): stored images go, and so do uploaded
    /// card PDFs, which may show it. Returns the number of gifts concerned.
    pub(crate) fn withdraw_cover(&mut self, partner: &str, isbn: &str, at: i64) -> usize {
        if !self.withdrawn_covers.iter().any(|w| w.partner == partner && w.isbn == isbn) {
            self.withdrawn_covers.push(WithdrawnCover {
                partner: partner.to_owned(),
                isbn: isbn.to_owned(),
                at,
            });
        }
        let mut concerned = 0;
        for gift in self.gifts.values_mut().filter(|gift| {
            (partner == EVERY_PARTNER || gift.partner.as_deref() == Some(partner))
                && gift.book.isbn13.as_ref().is_some_and(|i| i.to_plain() == isbn)
        }) {
            concerned += 1;
            self.released.extend(gift.take_files());
        }
        concerned
    }

    /// Notes the time and says whether anything may be deleted by it. After a step of more
    /// than [`MAX_CLOCK_STEP_SECS`], or one back of more than [`MAX_CORRECTION_SECS`],
    /// deletions wait [`HOLD_SECS`]: they cannot be undone, a wrong clock can.
    fn clock_is_trusted(&mut self, now: i64) -> bool {
        let step = now.saturating_sub(self.last_seen_at);
        let jumped =
            self.last_seen_at != 0 && !(-MAX_CORRECTION_SECS..=MAX_CLOCK_STEP_SECS).contains(&step);
        // The clock is noted once an hour at most: a quiet service does not rewrite its
        // data every time.
        if jumped || self.last_seen_at == 0 || step >= 3_600 {
            self.last_seen_at = now;
        }
        if jumped {
            self.purge_hold_until = Some(now.saturating_add(HOLD_SECS));
            tracing::error!(
                seconds = step,
                "the clock jumped, or the service was stopped for days: no personal data is \
                 deleted for 7 days; check the clock"
            );
        }
        if self.purge_hold_until.is_some_and(|until| now >= until) {
            self.purge_hold_until = None;
        }
        self.purge_hold_until.is_none()
    }

    /// Deletes what has outlived its purpose at `now` (`docs/api.md` §2, "Retention"):
    /// expired sessions, pair codes, idempotency keys and nonces; order references of
    /// gifts that can no longer be claimed, after their own period; names and message of
    /// cancelled gifts, of gifts first claimed longer ago than the retention after claim
    /// and of gifts never claimed for the longer period; uploaded card PDFs; the files of
    /// cancelled or expired gifts; old notices. Deletes nothing while the clock is not
    /// trusted. Runs from the maintenance task, traffic or not.
    ///
    /// Returns whether the clock was trusted.
    pub fn purge(&mut self, now: i64, policy: &PurgePolicy) -> bool {
        if !self.clock_is_trusted(now) {
            return false;
        }
        self.sessions.retain(|_, session| session.expires_at > now);
        self.pairs.retain(|_, pair| pair.expires_at > now);
        self.idempotency.retain(|_, record| record.is_live(now, policy.idempotency_ttl_secs));
        self.notices.retain(|_, notice| now.saturating_sub(notice.at) < NOTICE_RETENTION_SECS);
        let mut ended = Vec::new();
        for gift in self.gifts.values_mut() {
            if gift.status == GiftStatus::Cancelled {
                gift.forget_personal_data();
            }
            gift.sends.retain(|at| now.saturating_sub(*at) < 86_400);
            if gift.card_pdf_at.is_some_and(|at| {
                now.saturating_sub(at) >= policy.retention_card_pdf_secs
                    || gift.personal_data_due(now, policy)
            }) {
                gift.card_pdf_at = None;
                self.released.extend(gift.card_pdf.take().map(|blob| blob.sha256));
            }
            if gift.personal_data_deleted_at.is_none() && gift.personal_data_due(now, policy) {
                gift.giver_name = None;
                gift.recipient_name = None;
                gift.message = None;
                gift.personal_data_deleted_at = Some(now);
            }
            // The reference leads to a customer in the partner's books: personal data, once
            // linkable. The gift id still answers.
            if gift.order_ref.is_some()
                && gift
                    .order_ref_kept_until(now, policy.retention_order_ref_secs)
                    .is_some_and(|until| now >= until)
            {
                gift.order_ref = None;
            }
            if gift.anonymised_at.is_some() || !gift.retention_over(now, policy.retention_secs) {
                continue;
            }
            gift.forget_personal_data();
            gift.anonymised_at = Some(now);
            self.released.extend(gift.take_files());
            ended.push(gift.id.clone());
        }
        for id in ended {
            self.end_sessions(&id);
        }
        // At last the record itself: its code is then an unknown one.
        let over = |gift: &GiftRecord| {
            let kept = gift.order_ref_kept_until(now, policy.retention_order_ref_secs);
            let closed = gift.closed_since(now);
            kept.is_some_and(|until| now >= until)
                && closed.is_some_and(|at| now.saturating_sub(at) >= policy.retention_record_secs)
        };
        let gone: Vec<String> =
            self.gifts.values().filter(|gift| over(gift)).map(|gift| gift.id.clone()).collect();
        for id in &gone {
            if let Some(mut gift) = self.gifts.remove(id) {
                self.codes.remove(&gift.code_hash);
                self.released.extend(gift.take_files());
            }
            self.end_sessions(id);
        }
        self.voided.retain(|_, at| now.saturating_sub(*at) < policy.retention_record_secs);
        true
    }
}

/// A stored file, ready to be served.
#[derive(Debug, Clone)]
pub enum Blob {
    /// Held in memory.
    Memory(Bytes),
    /// A file on disk.
    File {
        /// Where it is.
        path: PathBuf,
        /// Its length in bytes.
        len: u64,
    },
}

impl Blob {
    /// Length in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        match self {
            Self::Memory(bytes) => bytes.len() as u64,
            Self::File { len, .. } => *len,
        }
    }

    /// Whether the blob has no bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Reads the whole blob into memory.
    ///
    /// # Errors
    /// [`StoreError::Io`] when the file cannot be read.
    pub fn read_all(&self) -> Result<Bytes, StoreError> {
        match self {
            Self::Memory(bytes) => Ok(bytes.clone()),
            Self::File { path, .. } => std::fs::read(path)
                .map(Bytes::from)
                .map_err(|e| StoreError::Io(format!("{}: {e}", path.display()))),
        }
    }
}

/// An archived file of the event log: `audit-{first}-{last}-{until}.log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LogArchive {
    /// Its first line.
    pub first: u64,
    /// Its last line.
    pub last: u64,
    /// The time of its last line.
    pub until: i64,
}

impl LogArchive {
    /// The file name.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("audit-{:010}-{:010}-{}.log", self.first, self.last, self.until)
    }

    /// Reads a file name back.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix("audit-")?.strip_suffix(".log")?.splitn(3, '-');
        Some(Self {
            first: parts.next()?.parse().ok()?,
            last: parts.next()?.parse().ok()?,
            until: parts.next()?.parse().ok()?,
        })
    }
}

/// Where the data set and the files are persisted.
pub trait Store: Send + Sync + 'static {
    /// Loads the data set (an empty one on first start).
    ///
    /// # Errors
    /// When the snapshot is unreadable or corrupt.
    fn load(&self) -> Result<Db, StoreError>;

    /// Persists the data set.
    ///
    /// # Errors
    /// When the snapshot cannot be written.
    fn save(&self, db: &Db) -> Result<(), StoreError>;

    /// Appends lines to the event log, durably, before the snapshot that goes with them.
    /// The default keeps no log.
    ///
    /// # Errors
    /// When they cannot be written; nothing of them may then remain.
    fn append_events(&self, lines: &str) -> Result<(), StoreError> {
        let _ = lines;
        Ok(())
    }

    /// Takes the last `length` bytes of the event log back: the snapshot that went with
    /// them could not be written.
    fn undo_events(&self, length: usize) {
        let _ = length;
    }

    /// The event log: its archived files, oldest first, then the current one.
    ///
    /// # Errors
    /// When it cannot be read.
    fn read_events(&self) -> Result<String, StoreError> {
        Ok(String::new())
    }

    /// Whether somebody took the current file of the event log away: it is empty although
    /// line `last` was written and no archive ends there.
    fn events_are_gone(&self, last: u64) -> bool {
        let _ = last;
        false
    }

    /// Puts the current file of the event log away under `archive`; the next line starts a
    /// new one.
    ///
    /// # Errors
    /// When it cannot be renamed.
    fn archive_events(&self, archive: LogArchive) -> Result<(), StoreError> {
        let _ = archive;
        Ok(())
    }

    /// The archived files of the event log, oldest first.
    ///
    /// # Errors
    /// When the directory cannot be read.
    fn event_archives(&self) -> Result<Vec<LogArchive>, StoreError> {
        Ok(Vec::new())
    }

    /// Deletes an archived file of the event log.
    ///
    /// # Errors
    /// When it cannot be deleted.
    fn delete_archive(&self, archive: LogArchive) -> Result<(), StoreError> {
        let _ = archive;
        Ok(())
    }

    /// The names of the stored files (used to delete the ones a crash left behind).
    ///
    /// # Errors
    /// When the directory cannot be read.
    fn blob_names(&self) -> Result<Vec<String>, StoreError> {
        Ok(Vec::new())
    }

    /// Stores a file under its SHA-256 (64 hexadecimal characters). Idempotent.
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError>;

    /// Opens a stored file; `None` when there is none under that name.
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError>;

    /// Deletes a stored file; deleting a missing file is not an error.
    ///
    /// # Errors
    /// [`StoreError::InvalidBlobName`] or an I/O failure.
    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError>;
}

/// Only names that are a SHA-256 in lower-case hexadecimal ever reach the file system.
fn check_blob_name(sha256: &str) -> Result<(), StoreError> {
    let ok = sha256.len() == 64 && sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if ok { Ok(()) } else { Err(StoreError::InvalidBlobName) }
}

/// Keeps everything in memory; nothing survives the process. For tests and demos.
#[derive(Debug, Default)]
pub struct MemoryStore {
    blobs: Mutex<HashMap<String, Bytes>>,
    events: Mutex<String>,
    archives: Mutex<BTreeMap<LogArchive, String>>,
}

impl MemoryStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn blobs(&self) -> std::sync::MutexGuard<'_, HashMap<String, Bytes>> {
        self.blobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn events(&self) -> std::sync::MutexGuard<'_, String> {
        self.events.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn archives(&self) -> std::sync::MutexGuard<'_, BTreeMap<LogArchive, String>> {
        self.archives.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Number of files held (for tests).
    #[must_use]
    pub fn blob_count(&self) -> usize {
        self.blobs().len()
    }
}

impl Store for MemoryStore {
    fn load(&self) -> Result<Db, StoreError> {
        Ok(Db::default())
    }

    fn save(&self, _db: &Db) -> Result<(), StoreError> {
        Ok(())
    }

    fn append_events(&self, lines: &str) -> Result<(), StoreError> {
        self.events().push_str(lines);
        Ok(())
    }

    fn undo_events(&self, length: usize) {
        let mut events = self.events();
        let keep = events.len().saturating_sub(length);
        events.truncate(keep);
    }

    fn read_events(&self) -> Result<String, StoreError> {
        Ok(self.archives().values().map(String::as_str).collect::<String>() + &self.events())
    }

    fn archive_events(&self, archive: LogArchive) -> Result<(), StoreError> {
        let text = std::mem::take(&mut *self.events());
        self.archives().insert(archive, text);
        Ok(())
    }

    fn event_archives(&self) -> Result<Vec<LogArchive>, StoreError> {
        Ok(self.archives().keys().copied().collect())
    }

    fn delete_archive(&self, archive: LogArchive) -> Result<(), StoreError> {
        self.archives().remove(&archive);
        Ok(())
    }

    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        check_blob_name(sha256)?;
        self.blobs().entry(sha256.to_owned()).or_insert_with(|| Bytes::copy_from_slice(bytes));
        Ok(())
    }

    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError> {
        check_blob_name(sha256)?;
        Ok(self.blobs().get(sha256).cloned().map(Blob::Memory))
    }

    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
        check_blob_name(sha256)?;
        self.blobs().remove(sha256);
        Ok(())
    }
}

/// Persists under a directory: `db.json` (one JSON snapshot), `audit.log` (the event log)
/// and `files/<sha256>`. The directory is 0700, its files 0600, and it is locked as long
/// as the store exists.
#[derive(Debug)]
pub struct FileStore {
    dir: PathBuf,
    /// Held open: the lock goes with it, also when the process dies.
    _lock: std::fs::File,
}

/// Says that the directory holds the data of a service, even when `db.json` is gone.
const MARKER_FILE: &str = "initialised";

impl FileStore {
    /// Opens the data directory, creating and initialising it if needed.
    ///
    /// # Errors
    /// [`StoreError::Locked`] when another process uses it, or an I/O failure.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let dir = dir.into();
        files::create_private_dir(&dir)
            .and_then(|()| files::create_private_dir(&dir.join("files")))
            .map_err(|e| io_error(&dir, &e))?;
        let path = dir.join("lock");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        let lock = files::open_private(&mut options, &path).map_err(|e| io_error(&path, &e))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(StoreError::Locked(dir.display().to_string()));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(io_error(&path, &e)),
        }
        Ok(Self { dir, _lock: lock })
    }

    /// Opens a data directory that was initialised before (by [`open`](Self::open) and a
    /// first [`Store::save`], or by `ebc-server init`): a wrong mount must not look like a
    /// new, empty service in which every printed card is an unknown code.
    ///
    /// # Errors
    /// [`StoreError::NotInitialised`], or as [`open`](Self::open).
    pub fn open_existing(dir: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let dir = dir.into();
        if !dir.join(MARKER_FILE).exists() && !dir.join("db.json").exists() {
            return Err(StoreError::NotInitialised(dir.display().to_string()));
        }
        Self::open(dir)
    }

    fn snapshot_path(&self) -> PathBuf {
        self.dir.join("db.json")
    }

    fn events_path(&self) -> PathBuf {
        self.dir.join("audit.log")
    }

    fn blob_path(&self, sha256: &str) -> Result<PathBuf, StoreError> {
        check_blob_name(sha256)?;
        Ok(self.dir.join("files").join(sha256))
    }
}

/// Reads the snapshot of a data directory without locking it, for the operator's commands
/// while the service runs (the file is replaced atomically, so it is always whole).
///
/// # Errors
/// When there is none or it is corrupt.
pub fn read_snapshot(dir: &Path) -> Result<Db, StoreError> {
    let path = dir.join("db.json");
    let bytes = std::fs::read(&path).map_err(|e| io_error(&path, &e))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| StoreError::Corrupt(format!("{}: {e}", path.display())))
}

/// Reads the event log of a data directory without locking it: the archived files, oldest
/// first, then the current one.
///
/// # Errors
/// When a file cannot be read or is not text.
pub fn read_event_log(dir: &Path) -> Result<String, StoreError> {
    let mut text = String::new();
    let archived = archives_in(dir)?.into_iter().map(|archive| dir.join(archive.file_name()));
    for path in archived.chain([dir.join("audit.log")]) {
        match std::fs::read_to_string(&path) {
            Ok(part) => text.push_str(&part),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                return Err(StoreError::Corrupt(format!("{} is not text", path.display())));
            }
            Err(e) => return Err(io_error(&path, &e)),
        }
    }
    Ok(text)
}

fn archives_in(dir: &Path) -> Result<Vec<LogArchive>, StoreError> {
    let entries = std::fs::read_dir(dir).map_err(|e| io_error(dir, &e))?;
    let mut found: Vec<LogArchive> =
        entries.filter_map(|entry| LogArchive::parse(entry.ok()?.file_name().to_str()?)).collect();
    found.sort_unstable();
    Ok(found)
}

fn io_error(path: &Path, error: &std::io::Error) -> StoreError {
    StoreError::Io(format!("{}: {error}", path.display()))
}

impl Store for FileStore {
    fn load(&self) -> Result<Db, StoreError> {
        let path = self.snapshot_path();
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| StoreError::Corrupt(format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if self.dir.join(MARKER_FILE).exists() || self.events_path().exists() {
                    return Err(StoreError::Missing(self.dir.display().to_string()));
                }
                Ok(Db::default())
            }
            Err(e) => Err(io_error(&path, &e)),
        }
    }

    fn save(&self, db: &Db) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec(db).map_err(|e| StoreError::Corrupt(e.to_string()))?;
        let path = self.snapshot_path();
        files::write_private(&path, &bytes).map_err(|e| io_error(&path, &e))?;
        let marker = self.dir.join(MARKER_FILE);
        if !marker.exists() {
            files::write_private(&marker, b"eBook Cadeau data directory\n")
                .map_err(|e| io_error(&marker, &e))?;
        }
        Ok(())
    }

    fn append_events(&self, lines: &str) -> Result<(), StoreError> {
        use std::io::Write as _;
        let path = self.events_path();
        let mut options = std::fs::OpenOptions::new();
        options.append(true).create(true);
        let mut file = files::open_private(&mut options, &path).map_err(|e| io_error(&path, &e))?;
        let before = file.metadata().map_err(|e| io_error(&path, &e))?.len();
        file.write_all(lines.as_bytes()).and_then(|()| file.sync_all()).map_err(|e| {
            let _ = file.set_len(before);
            io_error(&path, &e)
        })
    }

    fn undo_events(&self, length: usize) {
        let path = self.events_path();
        let outcome = std::fs::OpenOptions::new().write(true).open(&path).and_then(|file| {
            let kept = file.metadata()?.len().saturating_sub(length as u64);
            file.set_len(kept)?;
            file.sync_all()
        });
        if let Err(error) = outcome {
            tracing::error!(%error, "the event log keeps lines of a change that did not happen");
        }
    }

    fn read_events(&self) -> Result<String, StoreError> {
        read_event_log(&self.dir)
    }

    fn events_are_gone(&self, last: u64) -> bool {
        let empty = std::fs::metadata(self.events_path()).map_or(true, |meta| meta.len() == 0);
        empty && last > 0 && !archives_in(&self.dir).is_ok_and(|a| a.iter().any(|a| a.last == last))
    }

    fn archive_events(&self, archive: LogArchive) -> Result<(), StoreError> {
        let path = self.events_path();
        match std::fs::rename(&path, self.dir.join(archive.file_name())) {
            Ok(()) => files::sync_dir(&self.dir).map_err(|e| io_error(&self.dir, &e)),
            // Already put away.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_error(&path, &e)),
        }
    }

    fn event_archives(&self) -> Result<Vec<LogArchive>, StoreError> {
        archives_in(&self.dir)
    }

    fn delete_archive(&self, archive: LogArchive) -> Result<(), StoreError> {
        let path = self.dir.join(archive.file_name());
        std::fs::remove_file(&path).map_err(|e| io_error(&path, &e))
    }

    fn blob_names(&self) -> Result<Vec<String>, StoreError> {
        let dir = self.dir.join("files");
        let entries = std::fs::read_dir(&dir).map_err(|e| io_error(&dir, &e))?;
        Ok(entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()).collect())
    }

    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self.blob_path(sha256)?;
        if path.is_file() {
            return Ok(());
        }
        files::write_private(&path, bytes).map_err(|e| io_error(&path, &e))
    }

    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError> {
        let path = self.blob_path(sha256)?;
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => Ok(Some(Blob::File { len: meta.len(), path })),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_error(&path, &e)),
        }
    }

    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
        let path = self.blob_path(sha256)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_error(&path, &e)),
        }
    }
}

/// The data set in memory, kept in step with a [`Store`].
pub struct Database {
    db: Mutex<Db>,
    store: Arc<dyn Store>,
    /// Whether the last commit reached the disk.
    healthy: std::sync::atomic::AtomicBool,
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Database").finish_non_exhaustive()
    }
}

impl Database {
    /// Loads the data set from `store` and compares it with the event log.
    ///
    /// * The log is newer: the snapshot is a restored backup (or the last write was cut
    ///   off). The newer events are applied to it ([`audit::replay`]).
    /// * The log is empty although the snapshot knows one: a new one is started, with a
    ///   line that says so.
    ///
    /// Files no record needs are deleted.
    ///
    /// # Errors
    /// When the store cannot be read, or when the log is damaged or does not belong to
    /// the snapshot.
    pub fn open(store: Arc<dyn Store>) -> Result<Self, StoreError> {
        let mut db = store.load()?;
        let text = store.read_events()?;
        let lines = audit::verify(&text).map_err(|error| {
            StoreError::Corrupt(format!(
                "{error}; restore audit.log, or keep it for inspection under another name to \
                 start a new one"
            ))
        })?;
        let complete = text.rfind('\n').map_or(0, |end| end + 1);
        if complete < text.len() {
            store.undo_events(text.len() - complete);
        }
        let known = db.audit_head.clone();
        let last = lines.last().map(|line| AuditHead { seq: line.seq, hash: line.hash.clone() });
        // The archived files may still be there without the one that was written to.
        let gone = last
            .as_ref()
            .is_none_or(|last| last.seq < known.seq && store.events_are_gone(known.seq));
        let database = |db| Self {
            db: Mutex::new(db),
            store,
            healthy: std::sync::atomic::AtomicBool::new(true),
        };
        let opened = match last {
            None if known.seq == 0 => database(db),
            last if gone || last.is_none() => {
                tracing::error!(
                    expected = known.seq,
                    "audit.log is missing: a new one is started; events newer than db.json, if \
                     any, are lost"
                );
                let opened = database(db);
                opened.update(|db| {
                    let at = db.last_seen_at;
                    db.log_file_since = None;
                    db.log(AuditEvent::new(audit::RESTARTED, at));
                })?;
                opened
            }
            Some(last) if last == known => database(db),
            Some(last)
                if last.seq > known.seq
                    && (known.seq == 0
                        || lines.iter().any(|l| l.seq == known.seq && l.hash == known.hash)) =>
            {
                let outcome = audit::replay(&mut db, &lines);
                db.audit_head = last;
                tracing::error!(
                    events = outcome.applied,
                    lost_gifts = ?outcome.lost_gifts,
                    to_reissue = ?outcome.to_reissue,
                    "db.json is older than audit.log (a restored backup?): the newer \
                     cancellations, blocks, suspensions and claims were applied again; the lost \
                     gifts must be created again and the listed ones reissued by their partners"
                );
                let opened = database(db);
                opened.update(|db| {
                    let at = db.last_seen_at;
                    db.log(AuditEvent {
                        detail: Some(format!("{} events applied", outcome.applied)),
                        ..AuditEvent::new("data.restored", at)
                    });
                })?;
                opened
            }
            last => {
                let last = last.unwrap_or_default();
                return Err(StoreError::Corrupt(format!(
                    "audit.log ends at line {} and does not belong to db.json, which knows line \
                     {}: restore the newest copy of both, or keep audit.log for inspection \
                     under another name to start a new one",
                    last.seq, known.seq
                )));
            }
        };
        let unused: Vec<String> = {
            let db = opened.lock();
            opened.store.blob_names()?.into_iter().filter(|name| !db.blob_in_use(name)).collect()
        };
        for name in &unused {
            // A name that is no blob (a temporary file) is not ours to touch.
            if check_blob_name(name).is_ok() {
                opened.store.delete_blob(name)?;
            }
        }
        Ok(opened)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Db> {
        // A poisoned lock means a request panicked mid-change; changes are made on a copy,
        // so the data is intact.
        self.db.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Reads from the data set.
    pub fn view<R>(&self, read: impl FnOnce(&Db) -> R) -> R {
        read(&self.lock())
    }

    /// Changes the data set. The change is made on a copy, committed to the store, and
    /// only then visible; a change that changes nothing writes nothing.
    ///
    /// # Errors
    /// When the store refuses. Nothing has changed then, on disk or in memory.
    pub fn update<R>(&self, change: impl FnOnce(&mut Db) -> R) -> Result<R, StoreError> {
        use std::sync::atomic::Ordering;
        let mut db = self.lock();
        let mut next = db.clone();
        let result = change(&mut next);
        let events = std::mem::take(&mut next.events);
        let released = std::mem::take(&mut next.released);
        if events.is_empty() && next == *db {
            return Ok(result);
        }
        let mut events = events;
        if let Some(first) = events.first().map(|event| event.at) {
            // The file was put away while the service runs (log rotation, an archive made by
            // hand): the log goes on in a new one, and says so.
            if events.first().is_some_and(|event| event.event != audit::RESTARTED)
                && self.store.events_are_gone(next.audit_head.seq)
            {
                tracing::error!("audit.log was taken away: a new one is started");
                events.insert(0, AuditEvent::new(audit::RESTARTED, first));
                next.log_file_since = None;
            }
            next.log_file_since.get_or_insert((next.audit_head.seq + 1, first));
        }
        let (lines, head) = audit::chain(&next.audit_head, &events);
        next.audit_head = head;
        let outcome = (|| {
            if !lines.is_empty() {
                self.store.append_events(&lines)?;
            }
            self.store.save(&next).inspect_err(|_| {
                if !lines.is_empty() {
                    self.store.undo_events(lines.len());
                }
            })
        })();
        self.healthy.store(outcome.is_ok(), Ordering::SeqCst);
        if let Err(error) = outcome {
            tracing::error!(%error, "a change could not be stored and did not happen");
            return Err(error);
        }
        *db = next;
        for sha256 in &released {
            if !db.blob_in_use(sha256)
                && let Err(error) = self.store.delete_blob(sha256)
            {
                tracing::warn!(%error, "could not delete an unused file");
            }
        }
        Ok(result)
    }

    /// Retention of the event log at `now`: a file older than [`LOG_FILE_SECS`] is archived
    /// and a new one started, whose first line follows from the last one of the old; archives
    /// whose last line is older than `retention_secs` are deleted. What remains can still be
    /// verified, and compared with the heads others noted since.
    ///
    /// # Errors
    /// When the store refuses.
    pub fn rotate_log(&self, now: i64, retention_secs: i64) -> Result<(), StoreError> {
        let due = self.view(|db| {
            db.log_file_since
                .filter(|(_, at)| now.saturating_sub(*at) >= LOG_FILE_SECS)
                .map(|(first, _)| LogArchive { first, last: db.audit_head.seq, until: now })
        });
        if let Some(archive) = due {
            {
                let _writing = self.lock();
                self.store.archive_events(archive)?;
            }
            self.update(|db| {
                db.log_file_since = None;
                db.log(AuditEvent {
                    detail: Some(archive.file_name()),
                    ..AuditEvent::new("log.continued", now)
                });
            })?;
        }
        for archive in self.store.event_archives()? {
            if now.saturating_sub(archive.until) >= retention_secs {
                tracing::info!(file = %archive.file_name(), "the event log's retention is over");
                self.store.delete_archive(archive)?;
            }
        }
        Ok(())
    }

    /// Whether data can be stored: the last commit succeeded, or a new attempt does.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        use std::sync::atomic::Ordering;
        if self.healthy.load(Ordering::SeqCst) {
            return true;
        }
        let db = self.lock();
        let healthy = self.store.save(&db).is_ok();
        self.healthy.store(healthy, Ordering::SeqCst);
        healthy
    }

    /// The underlying store (for files).
    #[must_use]
    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    /// Deletes each of `candidates` that no record needs any more.
    ///
    /// The check and the deletion happen under the data lock, so a file cannot be
    /// deleted after a record referencing it has been committed. Writers store the file,
    /// commit the record, then store the file again (a no-op unless a deletion slipped in
    /// between the first write and the commit).
    pub fn delete_unused_blobs(&self, candidates: &[String]) {
        let db = self.lock();
        for sha256 in candidates {
            if !db.blob_in_use(sha256)
                && let Err(error) = self.store.delete_blob(sha256)
            {
                tracing::warn!(%error, "could not delete an unused file");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn gift(id: &str) -> GiftRecord {
        GiftRecord {
            id: id.to_owned(),
            code_hash: format!("hash-{id}"),
            code_nonce: None,
            code_counter: 0,
            code_key_id: String::new(),
            partner: Some("septante".to_owned()),
            order_ref: None,
            book: BookMeta::titled("Le Horla"),
            giver_name: None,
            recipient_name: None,
            message: None,
            locale: Locale::Fr,
            delivery: Delivery::PartnerFile {
                format: ebc_model::FileFormat::Epub,
                url: "https://shelf.example/ebc/file".to_owned(),
            },
            cover_rights: crate::card::CoverRights::None,
            cover_credit: None,
            status: GiftStatus::Created,
            created_at: 100,
            expires_at: None,
            reveal_at: None,
            redeemed_at: None,
            last_claim_at: None,
            claims: 0,
            max_claims: 5,
            total_claims: 0,
            last_claim: 0,
            reissues: 0,
            suspended_at: None,
            operator_suspended_at: None,
            cover_refused: false,
            allow_send: false,
            sale: SaleInfo::default(),
            created_by: None,
            account_ref_hash: None,
            cover: None,
            card_pdf: None,
            card_pdf_at: None,
            print_orders: Vec::new(),
            sends: Vec::new(),
            ended_at: None,
            anonymised_at: None,
            personal_data_deleted_at: None,
        }
    }

    const POLICY: PurgePolicy = PurgePolicy {
        idempotency_ttl_secs: 1000,
        retention_secs: 30,
        retention_after_claim_secs: 365,
        retention_unclaimed_secs: 730,
        retention_card_pdf_secs: 30,
        retention_order_ref_secs: 500,
        retention_record_secs: 5_000,
    };

    /// A purge whose released files are returned.
    fn purge(db: &mut Db, now: i64) -> Vec<String> {
        db.purge(now, &POLICY);
        std::mem::take(&mut db.released)
    }

    #[test]
    fn file_store_round_trips_the_snapshot_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn Store> = Arc::new(FileStore::open(dir.path()).unwrap());
        let database = Database::open(Arc::clone(&store)).unwrap();
        let mut record = gift("g_1");
        record.cover = Some(BlobRef {
            sha256: SHA.to_owned(),
            size_bytes: 4,
            media_type: "image/png".to_owned(),
        });
        database.update(|db| db.gifts.insert("g_1".to_owned(), record.clone())).unwrap();
        store.put_blob(SHA, b"test").unwrap();
        store.put_blob(SHA, b"ignored: same name, already there").unwrap();

        // A second process start sees the same data.
        drop((database, store));
        let reopened = Database::open(Arc::new(FileStore::open(dir.path()).unwrap())).unwrap();
        assert_eq!(reopened.view(|db| db.gifts.get("g_1").cloned()), Some(record));
        let blob = reopened.store().open_blob(SHA).unwrap().unwrap();
        assert_eq!(blob.len(), 4);
        assert_eq!(blob.read_all().unwrap().as_ref(), b"test");
        assert!(!dir.path().join("db.tmp").exists());

        let store = reopened.store();
        store.delete_blob(SHA).unwrap();
        store.delete_blob(SHA).unwrap();
        assert!(store.open_blob(SHA).unwrap().is_none());
    }

    #[test]
    fn a_corrupt_snapshot_is_an_error_not_an_empty_database() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("db.json"), b"{ not json").unwrap();
        let store = FileStore::open(dir.path()).unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(_))));
    }

    #[test]
    fn blob_names_cannot_escape_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = FileStore::open(dir.path()).unwrap();
        let memory = MemoryStore::new();
        for name in [
            "",
            "../db.json",
            "..",
            "/etc/passwd",
            &SHA.to_uppercase(),
            &format!("{SHA}/x"),
            &SHA[..63],
        ] {
            assert_eq!(file.put_blob(name, b"x"), Err(StoreError::InvalidBlobName), "{name}");
            assert!(matches!(file.open_blob(name), Err(StoreError::InvalidBlobName)), "{name}");
            assert_eq!(file.delete_blob(name), Err(StoreError::InvalidBlobName), "{name}");
            assert_eq!(memory.put_blob(name, b"x"), Err(StoreError::InvalidBlobName), "{name}");
        }
    }

    #[test]
    fn purge_drops_expired_sessions_and_pair_codes() {
        let mut db = Db::default();
        let session = |expires_at| SessionRecord {
            gift_id: "g_1".to_owned(),
            claim: 1,
            links: 1,
            file_name: "a.epub".to_owned(),
            display_name: "a.epub".to_owned(),
            media_type: "application/epub+zip".to_owned(),
            sha256: String::new(),
            size_bytes: 4,
            expires_at,
            device: "desktop".to_owned(),
            partner_file: true,
        };
        db.sessions.insert("old".to_owned(), session(50));
        db.sessions.insert("live".to_owned(), session(500));
        db.pairs
            .insert("old".to_owned(), PairRecord { gift_id: "g_1".to_owned(), expires_at: 100 });
        db.pairs
            .insert("live".to_owned(), PairRecord { gift_id: "g_1".to_owned(), expires_at: 101 });
        db.purge(100, &POLICY);
        assert_eq!(db.sessions.keys().collect::<Vec<_>>(), ["live"]);
        assert_eq!(db.pairs.keys().collect::<Vec<_>>(), ["live"]);
    }

    #[test]
    fn after_a_clock_jump_deletions_wait_a_week() {
        let day = 86_400;
        let mut db = Db::default();
        let mut old = gift("g_1");
        old.giver_name = Some("Camille".to_owned());
        old.created_at = 1_000 * day;
        db.gifts.insert(old.id.clone(), old);
        let policy = PurgePolicy { retention_unclaimed_secs: 100 * day, ..POLICY };
        let named = |db: &Db| db.gifts["g_1"].giver_name.is_some();
        db.purge(1_000 * day, &policy);
        db.purge(1_200 * day, &policy);
        assert!(named(&db), "a jump deletes nothing");
        db.purge(1_206 * day, &policy);
        assert!(named(&db), "a second jump starts again");
        for n in 1_207..1_213 {
            db.purge(n * day, &policy);
            assert!(named(&db), "{n}");
        }
        db.purge(1_213 * day, &policy);
        assert!(!named(&db), "a week later the clock is believed");
    }

    #[test]
    fn retention_blanks_cancelled_gifts_and_anonymises_ended_ones_with_their_files() {
        let mut db = Db::default();
        let personal = |mut g: GiftRecord| {
            g.giver_name = Some("Camille".to_owned());
            g.recipient_name = Some("Sacha".to_owned());
            g.message = Some("Bon anniversaire".to_owned());
            g.sends = vec![90];
            g
        };
        let mut cancelled = personal(gift("g_cancelled"));
        cancelled.status = GiftStatus::Cancelled;
        cancelled.ended_at = Some(100);
        let mut expired = personal(gift("g_expired"));
        expired.expires_at = Some(100);
        expired.card_pdf = Some(BlobRef {
            sha256: SHA.to_owned(),
            size_bytes: 4,
            media_type: "application/pdf".to_owned(),
        });
        expired.cover = Some(BlobRef {
            sha256: "cd".repeat(32),
            size_bytes: 1,
            media_type: "image/png".to_owned(),
        });
        let live = personal(gift("g_live"));
        db.gifts.insert(cancelled.id.clone(), cancelled);
        db.gifts.insert(expired.id.clone(), expired);
        db.gifts.insert(live.id.clone(), live);
        // Within the retention period: cancelled gifts lose names and message at once,
        // expired ones keep everything.
        assert!(purge(&mut db, 110).is_empty());
        let named = |db: &Db, id: &str| db.gifts[id].giver_name.is_some();
        assert!(!named(&db, "g_cancelled") && db.gifts["g_cancelled"].message.is_none());
        assert!(named(&db, "g_expired") && named(&db, "g_live"));
        assert!(db.blob_in_use(SHA));

        // After it: anonymised, files released, the live gift untouched.
        let candidates = purge(&mut db, 130);
        let expired = &db.gifts["g_expired"];
        assert_eq!(expired.anonymised_at, Some(130));
        assert!(expired.giver_name.is_none() && expired.recipient_name.is_none());
        assert!(expired.message.is_none() && expired.sends.is_empty() && expired.cover.is_none());
        assert!(candidates.contains(&SHA.to_owned()) && candidates.contains(&"cd".repeat(32)));
        assert!(!db.blob_in_use(SHA), "the expired gift's file may be deleted");
        assert_eq!(db.gifts["g_cancelled"].anonymised_at, Some(130));
        assert!(named(&db, "g_live") && db.gifts["g_live"].anonymised_at.is_none());
        // Idempotent.
        assert!(purge(&mut db, 200).is_empty());
    }

    #[test]
    fn names_and_message_go_a_retention_period_after_the_first_claim() {
        let mut db = Db::default();
        let mut claimed = gift("g_claimed");
        claimed.giver_name = Some("Camille".to_owned());
        claimed.recipient_name = Some("Sacha".to_owned());
        claimed.message = Some("Bon anniversaire".to_owned());
        claimed.status = GiftStatus::Redeemed;
        claimed.redeemed_at = Some(1_000);
        claimed.claims = 2;
        let mut unclaimed = claimed.clone();
        unclaimed.id = "g_unclaimed".to_owned();
        unclaimed.status = GiftStatus::Created;
        unclaimed.redeemed_at = None;
        db.gifts.insert(claimed.id.clone(), claimed);
        db.gifts.insert(unclaimed.id.clone(), unclaimed);

        db.purge(1_000 + 364, &POLICY);
        assert!(db.gifts["g_claimed"].message.is_some(), "kept within the period");
        db.purge(1_000 + 365, &POLICY);
        let claimed = &db.gifts["g_claimed"];
        assert!(claimed.giver_name.is_none() && claimed.recipient_name.is_none());
        assert!(claimed.message.is_none());
        assert_eq!(claimed.personal_data_deleted_at, Some(1_365));
        // The gift itself is untouched: it can still be claimed.
        assert_eq!(claimed.status, GiftStatus::Redeemed);
        assert!(claimed.anonymised_at.is_none() && claimed.status.allows_claim());
        // Never claimed (and created at 100): kept until 730 later.
        assert!(db.gifts["g_unclaimed"].personal_data_deleted_at.is_some());
        db.purge(99_999, &POLICY);
        assert_eq!(db.gifts["g_claimed"].personal_data_deleted_at, Some(1_365), "once");
    }

    #[test]
    fn signature_records_expire_on_their_own_clock() {
        let record = |expires_at| IdempotencyRecord {
            body_sha256: String::new(),
            signature: None,
            created_at: 100,
            outcome: IdempotentOutcome::Response { status: 200, body: "{}".to_owned() },
            expires_at,
        };
        assert!(record(None).is_live(1099, 1000) && !record(None).is_live(1100, 1000));
        assert!(record(Some(701)).is_live(700, 1000) && !record(Some(701)).is_live(701, 1000));
    }

    #[test]
    fn expiry_and_reveal_are_applied_on_read() {
        let mut record = gift("g_1");
        record.expires_at = Some(200);
        record.reveal_at = Some(150);
        assert_eq!(record.status_at(199), GiftStatus::Created);
        assert_eq!(record.status_at(200), GiftStatus::Expired);
        assert!(!record.is_revealed_at(149));
        assert!(record.is_revealed_at(150));
        record.status = GiftStatus::Cancelled;
        assert_eq!(record.status_at(999), GiftStatus::Cancelled);
    }
}
