//! Records ([`Db`]) and where they live ([`Store`]: [`FileStore`], [`MemoryStore`]).
//!
//! **No gift code is ever stored**, nor anything it can be derived from: a gift is known
//! here by its identifiers, and its card or code is asked from the core each time. Sign-in
//! links and sessions are kept as SHA-256 of the token.
//!
//! [`Db::migrate`] brings the records of an older version to the present form; the fields
//! that no longer exist (gift codes, claim URLs, telephone, date and place of birth) are
//! not read, and disappear from the disk with the write that follows.

use std::collections::BTreeMap;

use ebc_epub::{FileKind, RightsBasis};
use serde::{Deserialize, Serialize};

mod files;

pub use files::{Blob, FileStore, MemoryStore, Store};

/// A persistence failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// Reading or writing failed.
    #[error("storage I/O on {path}: {message}")]
    Io {
        /// The file.
        path: String,
        /// The operating system's message.
        message: String,
    },
    /// The disk (or the quota of the service's user) is full.
    #[error("no space left for {path}")]
    Full {
        /// The file.
        path: String,
    },
    /// Another process already uses the data directory.
    #[error("{path} is in use by another process: only one shelf may run on a data directory")]
    InUse {
        /// The lock file.
        path: String,
    },
    /// The snapshot cannot be parsed, or is missing where one is expected.
    #[error("the database is corrupt: {0}")]
    Corrupt(String),
    /// A blob name that is not a SHA-256.
    #[error("invalid file name")]
    InvalidBlobName,
}

/// Natural person or organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    /// A natural person.
    Person,
    /// A company or association.
    Organisation,
}

/// The identification data of a content provider. The LCEN (art. 6, V since the SREN law
/// of 21 May 2024) and décret 2021-1362 oblige a host to **keep** what it collects; they do
/// not oblige it to collect a telephone number or a date of birth, and the shelf does not
/// (`docs/juridique/01-etude-droit-francais.md` §7.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Person or organisation.
    pub kind: PartyKind,
    /// Full name, or company name.
    pub name: String,
    /// For an organisation: the person acting for it.
    pub representative: Option<String>,
    /// Postal address.
    pub postal_address: String,
    /// When it was last changed.
    pub updated_at: i64,
}

/// Account state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AccountStatus {
    /// Normal.
    Active,
    /// Repeat-infringer policy: no upload, no new gift (existing gifts keep working).
    Suspended {
        /// Since when.
        at: i64,
    },
    /// Closed by its holder: books removed, gifts cancelled; identity kept for the
    /// legal period, then erased.
    Closed {
        /// When.
        at: i64,
    },
    /// Repeat-infringer policy, recurrence after a suspension: no sign-in, books no longer
    /// delivered (erased once the decision can no longer be contested); identity kept for
    /// the legal period, then erased.
    Banned {
        /// When.
        at: i64,
        /// The notice whose decision closed the account.
        #[serde(default)]
        notice_id: Option<String>,
    },
}

/// A rights holder's (or the operator's) account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// `a_` + 16 hex digits.
    pub id: String,
    /// Verified e-mail address (lower case); empty once erased.
    pub email: String,
    /// When the account was created (= first verified sign-in).
    pub created_at: i64,
    /// When the address was verified (the first sign-in link used).
    pub verified_at: i64,
    /// Language of mails.
    pub locale: String,
    /// LCEN identification data; required before the first upload.
    pub identity: Option<Identity>,
    /// State.
    pub status: AccountStatus,
    /// Upheld notices against this account's books.
    pub upheld_notices: u32,
    /// Upheld notices that found the rights declaration false.
    pub false_declarations: u32,
    /// When the identity and e-mail were erased (retention).
    #[serde(default)]
    pub erased_at: Option<i64>,
    /// The last sign-in.
    #[serde(default)]
    pub last_seen_at: i64,
    /// When the holder was warned that the account will be closed for inactivity.
    #[serde(default)]
    pub inactivity_warned_at: Option<i64>,
    /// ISBN prefixes (digits up to the registrant) the operator confirmed as this
    /// account's own.
    #[serde(default)]
    pub isbn_prefixes: Vec<String>,
    /// Pseudonyms of the last networks this account signed in from: a stranger who spends
    /// the sign-in budget of the address does not lock them out.
    #[serde(default)]
    pub known_networks: Vec<String>,
    /// When the operator first accepted a book of this account. Until then every upload is
    /// held (`EBC_SHELF_REVIEW_FIRST_UPLOAD`): nothing the account does by itself — deleting
    /// a held book, having one refused — changes that.
    #[serde(default)]
    pub accepted_at: Option<i64>,
}

impl Account {
    /// Whether the operator confirmed the prefix of this ISBN as the account's own.
    #[must_use]
    pub fn owns_isbn(&self, isbn13: &str) -> bool {
        self.isbn_prefixes.iter().any(|p| !p.is_empty() && isbn13.starts_with(p.as_str()))
    }
}

/// A single-use sign-in link (stored as the SHA-256 of its token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginToken {
    /// Hex SHA-256 of the token.
    pub token_hash: String,
    /// The address it was sent to.
    pub email: String,
    /// Language of the page that asked.
    pub locale: String,
    /// Expiry.
    pub expires_at: i64,
}

/// A signed-in browser (stored as the SHA-256 of the cookie value).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// Hex SHA-256 of the cookie value.
    pub token_hash: String,
    /// Whose.
    pub account_id: String,
    /// Expiry.
    pub expires_at: i64,
}

/// The rights declaration made with an upload (`docs/research/09` §3.3 item 2, item 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declaration {
    /// Basis from the closed list.
    pub basis: RightsBasis,
    /// Licence id (open licence), author's year of death (public domain), licensor and
    /// contract reference (licensed distributor).
    pub details: String,
    /// Version of the declaration text accepted.
    pub text_version: String,
    /// When it was made.
    pub declared_at: i64,
    /// By which account.
    pub account_id: String,
    /// The declarant's name and e-mail at that time.
    pub declarant: String,
}

/// Why a book is no longer hosted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Removal {
    /// Deleted by its rights holder.
    Deleted,
    /// Removed by a decision of the operator; can be restored on appeal until the file is
    /// erased ([`Book::erased_at`]).
    TakenDown {
        /// The notice.
        notice_id: String,
    },
    /// The account was banned; can be restored like [`Removal::TakenDown`].
    Banned {
        /// The notice whose decision banned the account.
        notice_id: String,
    },
    /// Every gift was cancelled and the idle period passed.
    Expired,
    /// The account was closed.
    AccountClosed,
}

/// Why a person must look at an upload before it can be given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum ReviewReason {
    /// An ISBN (declared, or written in the file) whose prefix is not known to be the
    /// account's own.
    ForeignIsbn {
        /// ISBN-13 digits.
        isbn: String,
    },
    /// Another account hosts the same file or the same ISBN.
    HostedByAnother {
        /// That account's book.
        book_id: String,
    },
    /// A trace a store or a delivery system may have left (`ebc_epub::retailer_marks`, a
    /// heuristic).
    RetailerMark {
        /// Which kind of trace.
        kind: String,
        /// Where in the file.
        entry: String,
    },
    /// The uploader is not the rights holder but claims a licence from them.
    Distributor,
    /// The first book of an account (`EBC_SHELF_REVIEW_FIRST_UPLOAD`).
    FirstUpload,
}

/// Whether delivered copies carry the identifier of their gift.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "marking", rename_all = "snake_case")]
pub enum Marking {
    /// No: every copy is the uploaded file, byte for byte.
    #[default]
    Off,
    /// Yes, at the rights holder's request.
    On,
    /// Asked for, but this file cannot be marked: it is delivered unchanged.
    Impossible {
        /// Why (technical, English).
        reason: String,
    },
}

/// An uploaded book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    /// `b_` + 16 hex digits.
    pub id: String,
    /// Owner.
    pub account_id: String,
    /// SHA-256 of the file (its storage name).
    pub sha256: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// EPUB or PDF (sniffed).
    pub kind: FileKind,
    /// File name offered to devices.
    pub file_name: String,
    /// Title (declared).
    pub title: String,
    /// Author (declared).
    pub author: String,
    /// Declared ISBN-13 (digits).
    pub isbn13: Option<String>,
    /// ISBN-13s found in the file's package metadata.
    #[serde(default)]
    pub embedded_isbns: Vec<String>,
    /// Language of the book (BCP 47), when given.
    pub language: Option<String>,
    /// The rights declaration.
    pub declaration: Declaration,
    /// Upload time.
    pub created_at: i64,
    /// `None` while hosted.
    pub removed: Option<Removal>,
    /// When it stopped being hosted.
    pub removed_at: Option<i64>,
    /// When the file of a removed book was erased. A book removed by a decision keeps its
    /// file, out of reach, while the decision can be contested.
    #[serde(default)]
    pub erased_at: Option<i64>,
    /// Not empty while the book waits for the operator's review: it cannot be given yet. Kept
    /// when the book is removed for another reason, so that it waits again if it comes back.
    #[serde(default)]
    pub review: Vec<ReviewReason>,
    /// Per-gift mark in delivered copies.
    #[serde(default)]
    pub marking: Marking,
}

impl Book {
    /// Whether the book is hosted (it may still be waiting for a review).
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.removed.is_none()
    }

    /// Whether the book may be given and delivered.
    #[must_use]
    pub fn is_deliverable(&self) -> bool {
        self.is_live() && self.review.is_empty()
    }

    /// Whether the stored file is still needed.
    #[must_use]
    pub fn keeps_file(&self) -> bool {
        self.erased_at.is_none()
    }

    /// The notice whose decision removed the book, while the file still exists.
    #[must_use]
    pub fn restorable_after(&self) -> Option<&str> {
        match &self.removed {
            Some(Removal::TakenDown { notice_id } | Removal::Banned { notice_id })
                if self.keeps_file() =>
            {
                Some(notice_id)
            }
            _ => None,
        }
    }

    /// Every ISBN this book is known by (declared and embedded).
    pub fn isbns(&self) -> impl Iterator<Item = &str> {
        self.isbn13.iter().map(String::as_str).chain(self.embedded_isbns.iter().map(String::as_str))
    }
}

/// Where a gift stands. This is what the shelf applies at once, on every link request;
/// [`Gift::core_pending`] says whether the core still has to be told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GiftState {
    /// Recorded here, not (yet) confirmed by the core: creation is retried with the same
    /// `Idempotency-Key`.
    Pending {
        /// The last failure, if any.
        error: Option<String>,
        /// The core answered and refused: no such gift exists there. Otherwise it may
        /// exist, its answer having been lost.
        #[serde(default)]
        refused: bool,
    },
    /// Created at the core; the code works.
    Live,
    /// Stopped by a decision that can still be contested; works again if it is reversed.
    Suspended {
        /// Since when.
        at: i64,
    },
    /// Cancelled here; the core is still to be told (retried by maintenance).
    CancelPending {
        /// Since when.
        at: i64,
    },
    /// Cancelled at the core: the code answers `410`.
    Cancelled {
        /// When.
        at: i64,
    },
}

/// One gift (one card) of a book. **It holds no code**: the core re-derives the code and
/// renders the card when the rights holder asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gift {
    /// `c_` + 16 hex digits; also the `order_ref` and `Idempotency-Key` at the core, and
    /// the identifier written in marked copies.
    pub id: String,
    /// The book.
    pub book_id: String,
    /// Its owner.
    pub account_id: String,
    /// The core's gift id (`g_…`), once created.
    pub core_id: Option<String>,
    /// Giver's name: only until the core has confirmed the gift.
    pub giver_name: Option<String>,
    /// Recipient's name, so that the rights holder can tell the cards apart; deleted
    /// after `EBC_SHELF_RETAIN_RECIPIENT_DAYS`.
    pub recipient_name: Option<String>,
    /// Message: only until the core has confirmed the gift.
    pub message: Option<String>,
    /// Locale of the card and pages.
    pub locale: String,
    /// Reveal date.
    pub reveal_at: Option<i64>,
    /// Creation time.
    pub created_at: i64,
    /// State.
    pub state: GiftState,
    /// The core is still to be told of a suspension or its end.
    #[serde(default)]
    pub core_pending: bool,
    /// Claims that were given a download link.
    pub deliveries: u32,
    /// The highest claim number the core gave with a link request: a second request for the
    /// same claim is not a second delivery.
    #[serde(default)]
    pub last_claim: u32,
    /// Last link request.
    pub last_delivery_at: Option<i64>,
    /// The core is still to be told to forget the names and the message.
    #[serde(default)]
    pub forget_pending: bool,
    /// When the core said that the code can no longer be used (used up, expired): the gift
    /// does not keep an inactive account open.
    #[serde(default)]
    pub finished_at: Option<i64>,
}

impl Gift {
    /// Whether the code can still deliver.
    #[must_use]
    pub fn is_live(&self) -> bool {
        matches!(self.state, GiftState::Live)
    }

    /// Whether the gift is cancelled (or about to be).
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        matches!(self.state, GiftState::Cancelled { .. } | GiftState::CancelPending { .. })
    }

    /// Whether the core does not know the present state yet.
    #[must_use]
    pub fn awaits_core(&self) -> bool {
        self.core_pending
            || matches!(self.state, GiftState::CancelPending { .. })
            || (self.forget_pending && self.core_id.is_some())
    }
}

/// What a notice is about (DSA art. 16(2)(a)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeCategory {
    /// Copyright or related rights.
    Copyright,
    /// Other illegal content.
    OtherIllegal,
}

fn yes() -> bool {
    true
}

/// A book removed together with the noticed one, by the operator's choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectedBook {
    /// The book.
    pub book_id: String,
    /// Its owner.
    pub account_id: String,
}

/// The operator's decision on a notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum NoticeDecision {
    /// Not decided yet.
    Open,
    /// The content was removed.
    Upheld {
        /// When.
        at: i64,
        /// The book removed.
        book_id: String,
        /// Its owner.
        account_id: String,
        /// The statement of reasons sent to the owner (facts and grounds).
        statement: String,
        /// Whether the rights declaration was found false.
        false_declaration: bool,
        /// Whether the account was suspended as a result.
        suspended: bool,
        /// Whether the decision counts in the repeat-infringer policy.
        #[serde(default = "yes")]
        strike: bool,
        /// Other books the operator chose to remove with it.
        #[serde(default)]
        others: Vec<AffectedBook>,
        /// The files were erased at once (manifestly illegal content, court order): an
        /// appeal cannot bring them back.
        #[serde(default)]
        erased: bool,
    },
    /// The notice was not acted upon.
    Rejected {
        /// When.
        at: i64,
        /// Why (sent to the notifier).
        reason: String,
    },
}

/// A notice (DSA art. 16).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// `n_` + 16 hex digits.
    pub id: String,
    /// Received at.
    pub received_at: i64,
    /// Language of the form.
    pub locale: String,
    /// Copyright or other.
    pub category: NoticeCategory,
    /// The location as given (URL, book or gift id, title), **gift codes masked**.
    pub location: String,
    /// The book it was resolved to, when it could be.
    pub book_id: Option<String>,
    /// Why the content is illegal (art. 16(2)(a)).
    pub explanation: String,
    /// Notifier's name (art. 16(2)(c); empty under the exception).
    pub notifier_name: String,
    /// Notifier's e-mail (art. 16(2)(c); empty under the exception).
    pub notifier_email: String,
    /// The art. 16(2)(c) exception (offences of Directive 2011/93/EU arts 3–7).
    pub exception: bool,
    /// The good-faith statement (art. 16(2)(d)) was made.
    pub good_faith: bool,
    /// The decision.
    pub decision: NoticeDecision,
    /// Not a notice: the operator refused an upload held for review, and the record
    /// carries the statement of reasons and the complaint.
    #[serde(default)]
    pub own_initiative: bool,
    /// When each affected account was sent its statement of reasons (account id → time):
    /// the time to complain runs from there.
    #[serde(default)]
    pub told: BTreeMap<String, i64>,
}

impl Notice {
    /// The accounts whose books this decision removed, the noticed one first.
    #[must_use]
    pub fn affected_accounts(&self) -> Vec<&str> {
        let NoticeDecision::Upheld { account_id, others, .. } = &self.decision else {
            return Vec::new();
        };
        let mut all = vec![account_id.as_str()];
        for other in others {
            if !all.contains(&other.account_id.as_str()) {
                all.push(&other.account_id);
            }
        }
        all
    }
}

/// An internal complaint against a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appeal {
    /// `r_` + 16 hex digits.
    pub id: String,
    /// The contested notice decision.
    pub notice_id: String,
    /// Who contests.
    pub account_id: String,
    /// When.
    pub filed_at: i64,
    /// The uploader's arguments.
    pub text: String,
    /// `None` while open; `Some(true)` granted, `Some(false)` dismissed.
    pub granted: Option<bool>,
    /// The operator's answer.
    pub answer: Option<String>,
    /// When decided.
    pub decided_at: Option<i64>,
}

/// What a blocklist entry matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// SHA-256 of a file.
    Sha256,
    /// ISBN-13.
    Isbn,
    /// The first digits of an ISBN-13 (a publisher's prefix).
    IsbnPrefix,
}

/// [`BlockEntry::notice_id`] of an entry the operator added without a notice.
pub const BLOCKED_BY_OPERATOR: &str = "operator";

/// A blocked file or ISBN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockEntry {
    /// Kind.
    pub kind: BlockKind,
    /// The hash, the ISBN-13 digits or their beginning.
    pub value: String,
    /// Since when.
    pub added_at: i64,
    /// The upheld notice behind it, or [`BLOCKED_BY_OPERATOR`].
    pub notice_id: String,
}

/// One content event, kept for the LCEN identification duty (décret 2021-1362, art. 5 as
/// reported by the study: connection identifier, content identifier, operation, time,
/// account, protocol).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentEvent {
    /// When.
    pub at: i64,
    /// Who.
    pub account_id: String,
    /// The book, gift or account id.
    pub content_id: String,
    /// `upload`, `modify`, `delete`, `gift`, `cancel`, `reissue`, `identity`.
    pub operation: String,
    /// IP address of the connection; erased after the retention period.
    pub connection: Option<String>,
    /// Source port of the connection (needed to tell subscribers behind a shared address
    /// apart), when known; erased with the address.
    #[serde(default)]
    pub port: Option<u16>,
    /// Protocol, e.g. `https (HTTP/1.1)`; erased with the address.
    #[serde(default)]
    pub protocol: Option<String>,
}

/// A mail waiting to be sent. Written together with the change it announces, sent as soon
/// as possible and retried by maintenance, so that an outage loses none. Sign-in links are
/// never here: they are secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxMail {
    /// `m_` + a counter.
    pub id: String,
    /// Recipient.
    pub to: String,
    /// Subject.
    pub subject: String,
    /// Body.
    pub text: String,
    /// When it was written.
    pub created_at: i64,
    /// Failed attempts.
    pub attempts: u32,
    /// Not before.
    pub next_at: i64,
    /// `(notice, account)` when this is the statement of reasons of a decision.
    pub statement_for: Option<(String, String)>,
}

/// One download of a gift's file: one record per link and client network, whatever the
/// method (`GET`, `HEAD`, a `Range`), written when the first byte is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryEvent {
    /// When the file was served.
    pub at: i64,
    /// Which gift.
    pub gift_id: String,
    /// HMAC of the client's network (IPv4 /24, IPv6 /56) under the shelf secret — a
    /// pseudonym, never the address; erased after the security-log period.
    pub client: Option<String>,
    /// The first 8 hex digits of the link's hash: which link.
    #[serde(default)]
    pub link: String,
    /// The core's number of the claim (from 1; 0 in older records).
    #[serde(default)]
    pub claim: u32,
    /// `GET`, `HEAD`, or `GET range`.
    #[serde(default)]
    pub method: String,
    /// Whether the copy carried the gift's identifier.
    #[serde(default)]
    pub marked: bool,
}

/// The whole data set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Db {
    /// Version of the records ([`Db::VERSION`]); 0 before versions existed.
    #[serde(default)]
    pub version: u32,
    /// Accounts.
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// Pending sign-in links.
    #[serde(default)]
    pub login_tokens: Vec<LoginToken>,
    /// Sessions.
    #[serde(default)]
    pub sessions: Vec<Session>,
    /// Books (live and removed; removed ones keep their declaration for the retention
    /// period).
    #[serde(default)]
    pub books: Vec<Book>,
    /// Gifts.
    #[serde(default)]
    pub gifts: Vec<Gift>,
    /// Notices.
    #[serde(default)]
    pub notices: Vec<Notice>,
    /// Internal complaints.
    #[serde(default)]
    pub appeals: Vec<Appeal>,
    /// Blocked hashes and ISBNs.
    #[serde(default)]
    pub blocklist: Vec<BlockEntry>,
    /// LCEN content-creation log.
    #[serde(default)]
    pub content_log: Vec<ContentEvent>,
    /// Mails waiting to be sent.
    #[serde(default)]
    pub outbox: Vec<OutboxMail>,
    /// Counter behind [`OutboxMail::id`].
    #[serde(default)]
    pub mail_seq: u64,
    /// When the shelf last looked at the clock ([`Db::clock_is_believed`]).
    #[serde(default)]
    pub last_seen_at: i64,
    /// Nothing is deleted before this time: the clock jumped.
    #[serde(default)]
    pub purge_hold_until: Option<i64>,
    /// Notices the operator was not mailed about one by one (see the hourly limit).
    #[serde(default)]
    pub unannounced_notices: u32,
    /// Delivery log. Not part of the snapshot: the store appends each record to its own
    /// file, so that a download does not rewrite everything.
    #[serde(default, skip_serializing)]
    pub deliveries: Vec<DeliveryEvent>,
}

/// Longest silence of the clock taken as normal.
const MAX_CLOCK_STEP_SECS: i64 = 2 * 86_400;
/// Largest step back taken as a correction, not as a jump.
const MAX_CORRECTION_SECS: i64 = 3_600;
/// How long deletions wait after a jump: a wrong clock can be put right, a deletion cannot.
const HOLD_SECS: i64 = 7 * 86_400;

impl Db {
    fn clock_jumped(&self, now: i64) -> bool {
        let step = now.saturating_sub(self.last_seen_at);
        self.last_seen_at != 0 && !(-MAX_CORRECTION_SECS..=MAX_CLOCK_STEP_SECS).contains(&step)
    }

    /// Whether something may be deleted for good because of its age at `now`: the time
    /// follows from the last one noted, also before a restart, and no jump was seen in the
    /// last seven days.
    #[must_use]
    pub fn clock_is_believed(&self, now: i64) -> bool {
        !self.clock_jumped(now) && self.purge_hold_until.is_none_or(|until| now >= until)
    }

    /// Only the times, to try [`Db::note_time`] without a write.
    pub(crate) fn clone_times(&self) -> Self {
        Self {
            last_seen_at: self.last_seen_at,
            purge_hold_until: self.purge_hold_until,
            ..Self::default()
        }
    }

    /// Notes the time, at most once an hour; `true` if the records changed.
    pub fn note_time(&mut self, now: i64) -> bool {
        let jumped = self.clock_jumped(now);
        let over = self.purge_hold_until.is_some_and(|until| now >= until);
        if !jumped && !over && self.last_seen_at != 0 && now - self.last_seen_at < 3_600 {
            return false;
        }
        if jumped {
            tracing::error!(
                seconds = now.saturating_sub(self.last_seen_at),
                "the clock jumped, or the shelf was stopped for days: nothing is deleted for 7 \
                 days; check the clock"
            );
            self.purge_hold_until = Some(now.saturating_add(HOLD_SECS));
        } else if over {
            self.purge_hold_until = None;
        }
        self.last_seen_at = now;
        true
    }

    /// The present version of the records.
    pub const VERSION: u32 = 2;

    /// Brings the records of an older version to the present form; `true` if anything was
    /// changed (the caller then saves them). See the module documentation.
    pub fn migrate(&mut self, now: i64) -> bool {
        if self.version >= Self::VERSION {
            return false;
        }
        // Texts typed by third parties could quote the code printed on a card.
        for notice in &mut self.notices {
            notice.location = crate::codes::mask(&notice.location);
            notice.explanation = crate::codes::mask(&notice.explanation);
        }
        for appeal in &mut self.appeals {
            appeal.text = crate::codes::mask(&appeal.text);
        }
        for gift in self.gifts.iter_mut().filter(|g| !matches!(g.state, GiftState::Pending { .. }))
        {
            gift.giver_name = None;
            gift.message = None;
        }
        // The older version erased a file as soon as its book was removed.
        for book in self.books.iter_mut().filter(|b| b.removed.is_some()) {
            book.erased_at = book.erased_at.or(book.removed_at).or(Some(now));
        }
        // Inactivity counts from the first start that measures it.
        for account in &mut self.accounts {
            account.last_seen_at = account.last_seen_at.max(now);
        }
        self.version = Self::VERSION;
        true
    }

    /// The account with this id.
    #[must_use]
    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// The account with this id, mutable.
    pub fn account_mut(&mut self, id: &str) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.id == id)
    }

    /// The book with this id.
    #[must_use]
    pub fn book(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|b| b.id == id)
    }

    /// The gift with this local id.
    #[must_use]
    pub fn gift(&self, id: &str) -> Option<&Gift> {
        self.gifts.iter().find(|g| g.id == id)
    }

    /// The entry that blocks a file hash or an ISBN-13 (as such or by its prefix).
    #[must_use]
    pub fn blocked(&self, kind: BlockKind, value: &str) -> Option<&BlockEntry> {
        self.blocklist.iter().find(|e| {
            (e.kind == kind && e.value == value)
                || (kind == BlockKind::Isbn
                    && e.kind == BlockKind::IsbnPrefix
                    && !e.value.is_empty()
                    && value.starts_with(e.value.as_str()))
        })
    }

    /// Puts a mail in the outbox.
    pub(crate) fn push_mail(
        &mut self,
        mail: crate::mail::OutgoingMail,
        now: i64,
        statement_for: Option<(String, String)>,
    ) {
        self.mail_seq += 1;
        self.outbox.push(OutboxMail {
            id: format!("m_{}", self.mail_seq),
            to: mail.to,
            subject: mail.subject,
            text: mail.text,
            created_at: now,
            attempts: 0,
            next_at: now,
            statement_for,
        });
    }

    /// Bytes of the files kept for an account (or for all).
    #[must_use]
    pub fn used_bytes(&self, account_id: Option<&str>) -> u64 {
        // A file uploaded twice by the same account is stored once but counted twice:
        // simple, and errs on the safe side.
        self.books
            .iter()
            .filter(|b| b.keeps_file() && account_id.is_none_or(|id| b.account_id == id))
            .map(|b| b.size_bytes)
            .sum()
    }
}
