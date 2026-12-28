//! Gifts: made, reissued, suspended and cancelled at the core. The shelf records what it
//! wants first, applies it at once on its own side, then tells the core; whatever the core
//! did not confirm is sent again by maintenance.

use ebc_model::Locale;

use super::{Connection, DAY, MAX_MESSAGE, internal, may_publish, optional};
use crate::core::{BookPayload, Contributor, CoreError, Delivery, IssuedCode, NewGift};
use crate::state::{AppState, WriteError};
use crate::store::{Account, AccountStatus, Book, Db, Gift, GiftState, Removal, StoreError};

/// Gifts of inactive accounts whose state is asked from the core in a day.
const STATUS_CALLS_PER_DAY: usize = 200;

/// The gift form.
#[derive(Debug, Clone)]
pub(crate) struct GiftForm {
    pub(crate) count: u32,
    pub(crate) giver: Option<String>,
    pub(crate) recipient: Option<String>,
    pub(crate) message: Option<String>,
    pub(crate) locale: Locale,
    pub(crate) reveal_at: Option<i64>,
}

impl GiftForm {
    /// Parses and bounds the form fields; `None` when something is out of range.
    pub(crate) fn parse(
        count: &str,
        giver: &str,
        recipient: &str,
        message: &str,
        locale: &str,
        reveal: &str,
        max_count: u32,
    ) -> Option<Self> {
        let count = match count.trim() {
            "" => 1,
            text => text.parse::<u32>().ok()?,
        };
        if count == 0 || count > max_count {
            return None;
        }
        let reveal_at = match reveal.trim() {
            "" => None,
            text => Some(crate::clock::parse_iso_date(text)?),
        };
        Some(Self {
            count,
            giver: optional(giver, 80, false).ok()?,
            recipient: optional(recipient, 80, false).ok()?,
            message: optional(message, MAX_MESSAGE, true).ok()?,
            locale: Locale::from_tag(locale.trim())?,
            reveal_at,
        })
    }
}

/// Why a gift action failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GiftError {
    /// Not the owner's, or the book is gone or held, or the account may not publish.
    Forbidden,
    /// More gifts than an account may make in a day, or a book may have.
    TooMany,
    /// More cards or codes than an account may ask for in an hour: seconds to wait.
    Wait(i64),
    /// The core refused or did not answer (short description).
    Core(String),
    /// Storage or randomness.
    Internal,
}

impl From<WriteError<GiftError>> for GiftError {
    fn from(error: WriteError<GiftError>) -> Self {
        match error {
            WriteError::Refused(e) => e,
            WriteError::Storage(_) => Self::Internal,
        }
    }
}

/// A code the core just gave, on its way to the page of the rights holder. Never stored.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Issued {
    pub(crate) gift_id: String,
    pub(crate) code: String,
    pub(crate) claim_url: String,
}

impl std::fmt::Debug for Issued {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Issued").field("gift_id", &self.gift_id).finish_non_exhaustive()
    }
}

impl Issued {
    fn new(gift_id: &str, answer: IssuedCode) -> Self {
        Self { gift_id: gift_id.to_owned(), code: answer.code_display, claim_url: answer.claim_url }
    }
}

/// The short description of a failure shown to the rights holder.
fn detail(error: &CoreError) -> String {
    match error {
        CoreError::Api { code, .. } => code.clone(),
        CoreError::Transport(kind) => kind.clone(),
        CoreError::Decode(_) => "unexpected_answer".to_owned(),
    }
}

/// Whether the core answered and refused for good: the request had no effect.
fn is_refusal(error: &CoreError) -> bool {
    matches!(error, CoreError::Api { status: 400..=499, .. })
        && !matches!(error, CoreError::Api { status: 401 | 403 | 408 | 409 | 429, .. })
}

/// The creation request of a gift; always the same for the same gift, as the core's
/// `Idempotency-Key` requires.
fn creation(gift: &Gift, book: &Book, endpoint: String) -> NewGift {
    NewGift {
        order_ref: gift.id.clone(),
        book: BookPayload {
            title: book.title.clone(),
            isbn13: book.isbn13.clone(),
            contributors: vec![Contributor { name: book.author.clone() }],
            language: book.language.clone(),
        },
        giver_name: gift.giver_name.clone(),
        recipient_name: gift.recipient_name.clone(),
        message: gift.message.clone(),
        locale: gift.locale.clone(),
        reveal_at: gift.reveal_at,
        delivery: Delivery { kind: "partner_file", format: book.kind.extension(), url: endpoint },
    }
}

impl AppState {
    /// Creates `form.count` gifts of a book at the core (`partner_file`, pointing at the
    /// §4.5 endpoint). Each is recorded first as pending, so a failure can be retried with
    /// the same `Idempotency-Key`. Returns the codes, for the page that answers this very
    /// request, and the first failure.
    pub(crate) async fn create_gifts(
        &self,
        account: &Account,
        book_id: &str,
        form: &GiftForm,
        connection: &Connection,
    ) -> Result<(Vec<Issued>, Option<GiftError>), GiftError> {
        let now = self.now();
        let mut ids = Vec::new();
        for _ in 0..form.count {
            ids.push(self.new_id("c_").map_err(|_| GiftError::Internal)?);
        }
        let created = ids.clone();
        self.write(|db| {
            if !db.account(&account.id).is_some_and(may_publish)
                || !db
                    .book(book_id)
                    .is_some_and(|b| b.is_deliverable() && b.account_id == account.id)
            {
                return Err(GiftError::Forbidden);
            }
            let count = |f: &dyn Fn(&Gift) -> bool| {
                u32::try_from(db.gifts.iter().filter(|g| f(g)).count()).unwrap_or(u32::MAX)
            };
            let today = count(&|g| g.account_id == account.id && g.created_at > now - DAY);
            let of_book = count(&|g| g.book_id == book_id && !g.is_cancelled());
            if today.saturating_add(form.count) > self.config.max_gifts_per_day
                || of_book.saturating_add(form.count) > self.config.max_gifts_per_book
            {
                return Err(GiftError::TooMany);
            }
            for id in created {
                db.content_log.push(connection.event(now, &account.id, &id, "gift"));
                db.gifts.push(Gift {
                    id,
                    book_id: book_id.to_owned(),
                    account_id: account.id.clone(),
                    core_id: None,
                    giver_name: form.giver.clone(),
                    recipient_name: form.recipient.clone(),
                    message: form.message.clone(),
                    locale: form.locale.code().to_owned(),
                    reveal_at: form.reveal_at,
                    created_at: now,
                    state: GiftState::Pending { error: None, refused: false },
                    core_pending: false,
                    deliveries: 0,
                    last_claim: 0,
                    last_delivery_at: None,
                    forget_pending: false,
                    finished_at: None,
                });
            }
            Ok(())
        })?;
        let (mut issued, mut first_error) = (Vec::new(), None);
        for id in &ids {
            match self.push_gift(account, id).await {
                Ok(code) => issued.push(code),
                Err(error) => {
                    first_error = first_error.or(Some(error));
                }
            }
        }
        Ok((issued, first_error))
    }

    /// Sends a pending gift to the core (creation, or retry with the same key).
    pub(crate) async fn push_gift(
        &self,
        account: &Account,
        gift_id: &str,
    ) -> Result<Issued, GiftError> {
        let _guard = self.busy.take(gift_id).ok_or(GiftError::Forbidden)?;
        let request = self
            .read(|db| {
                let gift = db.gift(gift_id).filter(|g| g.account_id == account.id)?;
                let book = db.book(&gift.book_id).filter(|b| b.is_deliverable())?;
                let ready = matches!(gift.state, GiftState::Pending { .. })
                    && db.account(&account.id).is_some_and(may_publish);
                ready.then(|| creation(gift, book, self.config.link_endpoint()))
            })
            .ok_or(GiftError::Forbidden)?;
        match self.core.create_gift(&request, self.now()).await {
            Ok(answer) => {
                self.record_created(gift_id, answer.id.as_deref())?;
                Ok(Issued::new(gift_id, answer))
            }
            Err(error) => {
                tracing::warn!(gift = gift_id, %error, "gift creation at the core failed");
                let (text, refused) = (detail(&error), is_refusal(&error));
                let stored = text.clone();
                let _ = self.write(|db| {
                    let gift = db.gifts.iter_mut().find(|g| g.id == gift_id).ok_or(())?;
                    if let GiftState::Pending { refused: before, .. } = gift.state {
                        gift.state =
                            GiftState::Pending { error: Some(stored), refused: refused || before };
                    }
                    Ok::<(), ()>(())
                });
                Err(GiftError::Core(text))
            }
        }
    }

    /// The core confirmed a creation: the gift is live here, unless it was cancelled or its
    /// book removed in the meantime. Names and message are the core's business from now on;
    /// the recipient's name stays, so that the rights holder can tell the cards apart.
    fn record_created(&self, gift_id: &str, core_id: Option<&str>) -> Result<(), GiftError> {
        let now = self.now();
        self.write(|db| {
            let deliverable = db
                .gift(gift_id)
                .and_then(|g| db.book(&g.book_id))
                .is_some_and(Book::is_deliverable);
            let gift = db.gifts.iter_mut().find(|g| g.id == gift_id).ok_or(GiftError::Internal)?;
            gift.core_id = core_id.map(str::to_owned);
            gift.giver_name = None;
            gift.message = None;
            if gift.forget_pending {
                gift.recipient_name = None;
            }
            if matches!(gift.state, GiftState::Pending { .. }) {
                gift.core_pending = !deliverable;
                gift.state =
                    if deliverable { GiftState::Live } else { GiftState::Suspended { at: now } };
            }
            Ok(())
        })
        .map_err(Into::into)
    }

    /// The owner cancels a gift. It stops at once here, and at the core as soon as the core
    /// is told.
    pub(crate) async fn cancel_gift(
        &self,
        account: &Account,
        gift_id: &str,
        connection: &Connection,
    ) -> Result<(), GiftError> {
        let now = self.now();
        let event = connection.event(now, &account.id, gift_id, "cancel");
        self.write(|db| {
            let gift = db
                .gifts
                .iter_mut()
                .find(|g| g.id == gift_id && g.account_id == account.id)
                .ok_or(GiftError::Forbidden)?;
            cancel_record(gift, now);
            db.content_log.push(event);
            Ok::<(), GiftError>(())
        })?;
        self.drop_links_of_gift(gift_id);
        self.settle().await;
        Ok(())
    }

    /// Counts a card or a code asked from the core.
    pub(crate) fn count_card(&self, account_id: &str) -> Result<(), GiftError> {
        let limit = self.config.rate_cards_per_hour;
        self.counters
            .hit(&format!("card:{account_id}"), limit, 3_600, self.now())
            .map_err(GiftError::Wait)
    }

    /// The core's id of a live gift of `account`.
    pub(crate) fn live_core_id(&self, account: &Account, gift_id: &str) -> Option<String> {
        self.read(|db| {
            db.gift(gift_id)
                .filter(|g| g.account_id == account.id && g.is_live())
                .and_then(|g| g.core_id.clone())
        })
    }

    /// Asks the core for the code of a gift, to show it to its owner once more.
    pub(crate) async fn show_code(
        &self,
        account: &Account,
        gift_id: &str,
    ) -> Result<Issued, GiftError> {
        let core_id = self.live_core_id(account, gift_id).ok_or(GiftError::Forbidden)?;
        self.count_card(&account.id)?;
        match self.core.code(&core_id, self.now()).await {
            Ok(answer) => Ok(Issued::new(gift_id, answer)),
            Err(error) => Err(GiftError::Core(detail(&error))),
        }
    }

    /// A new code for a lost card: the old one is void.
    pub(crate) async fn reissue_gift(
        &self,
        account: &Account,
        gift_id: &str,
        connection: &Connection,
    ) -> Result<Issued, GiftError> {
        let core_id = self.live_core_id(account, gift_id).ok_or(GiftError::Forbidden)?;
        self.count_card(&account.id)?;
        let answer = self
            .core
            .reissue(&core_id, self.now())
            .await
            .map_err(|e| GiftError::Core(detail(&e)))?;
        // Links obtained with the old card stop too.
        self.drop_links_of_gift(gift_id);
        let event = connection.event(self.now(), &account.id, gift_id, "reissue");
        let _ = self.write(|db| {
            db.content_log.push(event);
            if let Some(gift) = db.gifts.iter_mut().find(|g| g.id == gift_id) {
                gift.finished_at = None;
            }
            Ok::<(), ()>(())
        });
        Ok(Issued::new(gift_id, answer))
    }

    /// The owner deletes a book: the file is erased, every gift cancelled.
    pub(crate) async fn delete_book(
        &self,
        account: &Account,
        book_id: &str,
        connection: &Connection,
    ) -> Result<(), GiftError> {
        let now = self.now();
        let event = connection.event(now, &account.id, book_id, "delete");
        let sha = self.write(|db| {
            let book = db
                .books
                .iter_mut()
                .find(|b| b.id == book_id && b.account_id == account.id && b.is_live())
                .ok_or(GiftError::Forbidden)?;
            let sha = book.sha256.clone();
            erase_book(book, Some(Removal::Deleted), now);
            db.content_log.push(event);
            cancel_gifts_of(db, &[book_id.to_owned()], now);
            Ok::<_, GiftError>(sha)
        })?;
        self.drop_links_of(&[book_id.to_owned()]);
        self.delete_blob_if_unused(&sha);
        self.settle().await;
        Ok(())
    }

    /// Closes an account: books erased, gifts cancelled, sessions ended. Never the
    /// operator's, without which nobody could moderate.
    pub(crate) async fn close_account(&self, account_id: &str) -> Result<(), super::Internal> {
        let now = self.now();
        let removed = self.write(|db| {
            if db.account(account_id).is_none_or(|a| self.is_operator(a)) {
                return Err(internal("the operator's account cannot be closed"));
            }
            Ok(close_record(db, account_id, now))
        })?;
        self.finish_removals(&removed);
        self.settle().await;
        Ok(())
    }

    /// Forgets the links and deletes the files of books that were just erased.
    pub(crate) fn finish_removals(&self, removed: &[(String, String)]) {
        let books: Vec<String> = removed.iter().map(|(book, _)| book.clone()).collect();
        self.drop_links_of(&books);
        for (_, sha) in removed {
            self.delete_blob_if_unused(sha);
        }
    }

    /// The owner erases the names and the message of a gift, which keeps working: the person
    /// who receives it objected, or asks for it. Gone here at once, at the core as soon as
    /// it is told.
    pub(crate) async fn forget_gift(
        &self,
        account: &Account,
        gift_id: &str,
        connection: &Connection,
    ) -> Result<(), GiftError> {
        let event = connection.event(self.now(), &account.id, gift_id, "forget");
        self.write(|db| {
            let gift = db
                .gifts
                .iter_mut()
                .find(|g| g.id == gift_id && g.account_id == account.id && !g.is_cancelled())
                .ok_or(GiftError::Forbidden)?;
            // Not yet confirmed: the core may hold the names without the shelf knowing, and
            // asking again takes the same request. They go with its answer.
            if gift.core_id.is_some() {
                forget_names(gift);
            }
            gift.forget_pending = true;
            db.content_log.push(event);
            Ok::<(), GiftError>(())
        })?;
        self.settle().await;
        Ok(())
    }

    /// Asks the core, once a day, which gifts of accounts nobody has used for long can still
    /// be used. One that is used up or expired no longer keeps its account open.
    pub(crate) async fn refresh_finished(&self) {
        use std::sync::atomic::Ordering;
        let now = self.now();
        if now.saturating_sub(self.finished_asked_at.load(Ordering::Relaxed)) < DAY {
            return;
        }
        self.finished_asked_at.store(now, Ordering::Relaxed);
        let since = now - self.config.retention.inactive_account_days * DAY + 31 * DAY;
        let open: Vec<(String, String)> = self.read(|db| {
            let idle = |g: &&Gift| {
                db.account(&g.account_id)
                    .is_some_and(|a| a.last_seen_at <= since && !self.is_operator(a))
            };
            let open = db.gifts.iter().filter(|g| g.is_live() && g.finished_at.is_none());
            open.filter(idle)
                .filter_map(|g| Some((g.id.clone(), g.core_id.clone()?)))
                .take(STATUS_CALLS_PER_DAY)
                .collect()
        });
        let mut finished = Vec::new();
        for (id, core_id) in open {
            match self.core.status(&core_id, now).await {
                Ok(gift)
                    if matches!(gift.status.as_str(), "exhausted" | "expired" | "cancelled") =>
                {
                    finished.push(id);
                }
                // The core has forgotten it: so has everybody who held the card.
                Err(CoreError::Api { status: 404, code }) if !code.starts_with("http_") => {
                    finished.push(id);
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(%error, "the core did not say which gifts are used up");
                    break;
                }
            }
        }
        if !finished.is_empty() {
            let _ = self.write(|db| {
                for gift in db.gifts.iter_mut().filter(|g| finished.contains(&g.id)) {
                    gift.finished_at = Some(now);
                }
                Ok::<(), ()>(())
            });
        }
    }

    /// Tells the core about cancellations, suspensions, resumptions and erasures it does not
    /// know. Stops at the first sign that the core cannot be reached or refuses everything.
    /// A creation it refuses (the contract ended, the day's quota is spent) holds back other
    /// creations only: whatever must stop is told all the same.
    pub(crate) async fn sync_core(&self) {
        let waiting: Vec<String> = self
            .read(|db| db.gifts.iter().filter(|g| g.awaits_core()).map(|g| g.id.clone()).collect());
        let mut creations_refused = false;
        for gift_id in waiting {
            let unknown = self.read(|db| db.gift(&gift_id).is_some_and(|g| g.core_id.is_none()));
            if unknown && creations_refused {
                continue;
            }
            match self.sync_gift(&gift_id).await {
                Ok(()) => {}
                Err(error @ CoreError::Api { status: 403 | 429, .. }) if unknown => {
                    tracing::warn!(gift = %gift_id, %error, "the core takes no creation now");
                    creations_refused = true;
                }
                Err(
                    error @ (CoreError::Transport(_)
                    | CoreError::Api { status: 401 | 403 | 429 | 502 | 503, .. }),
                ) => {
                    tracing::warn!(%error, "the core cannot be told now; will try later");
                    break;
                }
                Err(error) => {
                    tracing::warn!(gift = %gift_id, %error, "the core did not accept a change");
                }
            }
        }
    }

    async fn sync_gift(&self, gift_id: &str) -> Result<(), CoreError> {
        let Some(_guard) = self.busy.take(gift_id) else { return Ok(()) };
        let Some((gift, book)) = self.read(|db| {
            let gift = db.gift(gift_id).filter(|g| g.awaits_core())?;
            Some((gift.clone(), db.book(&gift.book_id).cloned()))
        }) else {
            return Ok(());
        };
        let now = self.now();
        let core_id = match (&gift.core_id, book) {
            (Some(id), _) => Some(id.clone()),
            // The answer to the creation was lost: the gift may exist at the core with its
            // names and message. The same request with the same key says which gift it is.
            (None, Some(book)) => {
                let request = creation(&gift, &book, self.config.link_endpoint());
                match self.core.create_gift(&request, now).await {
                    Ok(answer) => {
                        let stored = answer.id.clone();
                        let _ = self.write(|db| {
                            if let Some(g) = db.gifts.iter_mut().find(|g| g.id == gift_id) {
                                g.core_id = stored;
                            }
                            Ok::<(), ()>(())
                        });
                        answer.id
                    }
                    Err(error) if is_refusal(&error) => None,
                    Err(error) => return Err(error),
                }
            }
            (None, None) => None,
        };
        if let Some(id) = &core_id {
            let state_told =
                gift.core_pending || matches!(gift.state, GiftState::CancelPending { .. });
            let told = match gift.state {
                _ if !state_told => Ok(()),
                GiftState::CancelPending { .. } => self.core.cancel(id, now).await,
                GiftState::Suspended { .. } => self.core.suspend(id, now).await,
                _ => self.core.resume(id, now).await,
            };
            let told = match told {
                Ok(()) if gift.forget_pending => self.core.forget(id, now).await,
                other => other,
            };
            match told {
                Ok(()) => {}
                // Unknown, cancelled or expired there: nothing is delivered, nothing to do.
                Err(CoreError::Api { status: 404 | 409 | 410, code })
                    if !code.starts_with("http_") => {}
                Err(error) => return Err(error),
            }
        }
        let result = self.write(|db| {
            let now = self.now();
            if let Some(current) = db.gifts.iter_mut().find(|g| g.id == gift_id) {
                if current.state == gift.state {
                    current.core_pending = false;
                }
                if gift.forget_pending {
                    current.forget_pending = false;
                    forget_names(current);
                }
                if matches!(current.state, GiftState::CancelPending { .. })
                    && current.state == gift.state
                {
                    current.state = GiftState::Cancelled { at: now };
                    forget_names(current);
                }
            }
            Ok::<(), ()>(())
        });
        if let Err(WriteError::Storage(StoreError::Full { .. })) = result {
            tracing::error!("the disk is full");
        }
        Ok(())
    }
}

fn forget_names(gift: &mut Gift) {
    gift.giver_name = None;
    gift.recipient_name = None;
    gift.message = None;
}

/// Marks a gift cancelled. Names and message go at once, unless the core may hold them
/// without the shelf knowing: they are then needed to ask it again, and go with its answer.
pub(super) fn cancel_record(gift: &mut Gift, now: i64) {
    gift.state = match gift.state {
        GiftState::Pending { refused: true, .. } => GiftState::Cancelled { at: now },
        GiftState::Pending { .. } | GiftState::Live | GiftState::Suspended { .. } => {
            GiftState::CancelPending { at: now }
        }
        GiftState::CancelPending { .. } | GiftState::Cancelled { .. } => return,
    };
    gift.core_pending = false;
    if gift.core_id.is_some() || matches!(gift.state, GiftState::Cancelled { .. }) {
        forget_names(gift);
    }
}

/// Cancels every gift of these books.
pub(super) fn cancel_gifts_of(db: &mut Db, book_ids: &[String], now: i64) {
    for gift in db.gifts.iter_mut().filter(|g| book_ids.contains(&g.book_id)) {
        cancel_record(gift, now);
    }
}

/// Suspends every live gift of these books.
pub(super) fn suspend_gifts_of(db: &mut Db, book_ids: &[String], now: i64) {
    let live = db.gifts.iter_mut().filter(|g| book_ids.contains(&g.book_id) && g.is_live());
    for gift in live {
        gift.state = GiftState::Suspended { at: now };
        gift.core_pending = true;
    }
}

/// Resumes every suspended gift of these books.
pub(super) fn resume_gifts_of(db: &mut Db, book_ids: &[String]) {
    for gift in db.gifts.iter_mut().filter(|g| book_ids.contains(&g.book_id)) {
        if matches!(gift.state, GiftState::Suspended { .. }) {
            gift.state = GiftState::Live;
            gift.core_pending = true;
        }
    }
}

/// Marks a book's file for erasure, giving `removal` as the reason if it was still hosted.
pub(super) fn erase_book(book: &mut Book, removal: Option<Removal>, now: i64) {
    if book.removed.is_none() {
        book.removed = removal;
        book.removed_at = Some(now);
    }
    book.review.clear();
    book.erased_at = Some(now);
}

/// Closes an account in the records; returns the `(book, sha)` pairs to erase.
pub(super) fn close_record(db: &mut Db, account_id: &str, now: i64) -> Vec<(String, String)> {
    let mut removed = Vec::new();
    for book in db.books.iter_mut().filter(|b| b.account_id == account_id && b.keeps_file()) {
        // A book removed by a decision keeps its file while the decision can be contested:
        // closing the account does not give up the complaint.
        if book.is_live() {
            erase_book(book, Some(Removal::AccountClosed), now);
            removed.push((book.id.clone(), book.sha256.clone()));
        }
    }
    let ids: Vec<String> = removed.iter().map(|(id, _)| id.clone()).collect();
    cancel_gifts_of(db, &ids, now);
    if let Some(account) = db.account_mut(account_id) {
        account.status = AccountStatus::Closed { at: now };
        account.known_networks.clear();
    }
    db.sessions.retain(|s| s.account_id != account_id);
    removed
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn gift_forms_are_bounded() {
        let parse = |count: &str, locale: &str, reveal: &str| {
            GiftForm::parse(count, "", "", "", locale, reveal, 50)
        };
        assert_eq!(parse("", "fr", "").map(|f| f.count), Some(1));
        assert_eq!(parse("50", "en", "2026-12-24").map(|f| f.reveal_at), Some(Some(1_798_070_400)));
        for (count, locale, reveal) in [
            ("0", "fr", ""),
            ("51", "fr", ""),
            ("x", "fr", ""),
            ("1", "xx", ""),
            ("1", "fr", "24/12/2026"),
        ] {
            assert!(parse(count, locale, reveal).is_none(), "{count} {locale} {reveal}");
        }
        assert!(GiftForm::parse("1", &"x".repeat(81), "", "", "fr", "", 5).is_none());
    }

    #[test]
    fn a_code_does_not_show_in_debug_output() {
        let issued = Issued {
            gift_id: "c_1".to_owned(),
            code: "BCDF-GHJK-LMNP".to_owned(),
            claim_url: "https://ebk.example/k/BCDFGHJKLMNP".to_owned(),
        };
        assert!(!format!("{issued:?}").contains("BCDF"));
    }
}
