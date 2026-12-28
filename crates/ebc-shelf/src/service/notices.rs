//! Notice and action: notices from anybody, the operator's decisions, the complaints of
//! those whose books are affected, the repeat-infringer policy.
//!
//! A decision takes effect here at once and is **reversible** until it can no longer be
//! contested: the file is out of reach but kept, the cards are suspended. Then the file is
//! erased and the cards cancelled ([`AppState::finish_decisions`]). The operator can also
//! erase at once, for content that must not be kept (manifestly illegal, court order).

use std::collections::BTreeMap;

use ebc_model::Locale;

use super::gifts::{cancel_gifts_of, erase_book, resume_gifts_of, suspend_gifts_of};
use super::{DAY, MAX_LONG, clean, locale_of, optional};
use crate::clock::iso_date;
use crate::codes;
use crate::config::normalise_email;
use crate::mail::OutgoingMail;
use crate::state::{AppState, WriteError};
use crate::store::{
    Account, AccountStatus, AffectedBook, Appeal, BlockEntry, BlockKind, Book, Db, Notice,
    NoticeCategory, NoticeDecision, Removal,
};
use crate::text::{S, s, sf};

/// Open notices kept, by kind. A flood of one kind does not close the form to the others.
const OPEN_ABOUT_A_BOOK: usize = 1_000;
const OPEN_UNRESOLVED: usize = 1_000;
const OPEN_ANONYMOUS: usize = 500;
/// Acknowledgements one address gets in a day.
const ACKNOWLEDGEMENTS_PER_DAY: u32 = 3;
/// Notices announced to the operator one by one in an hour; the others in one mail.
const ANNOUNCED_PER_HOUR: u32 = 20;
/// Codes looked up at the core in an hour, for all notices together: the public form must
/// not become a way to try codes.
const LOOKUPS_PER_HOUR: u32 = 60;

/// The notice form.
#[derive(Debug, Clone, Default)]
pub(crate) struct NoticeForm {
    pub(crate) category: String,
    pub(crate) location: String,
    pub(crate) explanation: String,
    pub(crate) name: String,
    pub(crate) email: String,
    pub(crate) exception: bool,
    pub(crate) good_faith: bool,
}

/// Why a notice was not recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoticeError {
    Invalid,
    /// Only a card's code was given, and codes cannot be read now.
    CodeUnreadable,
    TooMany(i64),
    /// Too many notices of this kind wait: the contact address is the way.
    Full,
    Internal,
}

/// What the operator decides when upholding a notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Uphold {
    /// The noticed book.
    pub(crate) book_id: String,
    /// Facts and reasons, sent to the owner.
    pub(crate) statement: String,
    pub(crate) false_declaration: bool,
    /// Other books to remove with it, ticked one by one.
    pub(crate) also: Vec<String>,
    /// ISBNs to block, ticked one by one.
    pub(crate) block_isbns: Vec<String>,
    /// Erase at once instead of keeping the file until the decision is final.
    pub(crate) erase_now: bool,
}

/// A decision on a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    Uphold(Uphold),
    Reject { reason: String },
}

/// Why a decision was not recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecideError {
    Invalid,
    Internal,
}

impl From<WriteError<DecideError>> for DecideError {
    fn from(error: WriteError<DecideError>) -> Self {
        match error {
            WriteError::Refused(e) => e,
            WriteError::Storage(_) => Self::Internal,
        }
    }
}

/// The other hosted books that share the file or an ISBN with `book`.
pub(crate) fn other_copies<'a>(db: &'a Db, book: &Book) -> Vec<&'a Book> {
    db.books
        .iter()
        .filter(|b| b.is_live() && b.id != book.id)
        .filter(|b| b.sha256 == book.sha256 || b.isbns().any(|i| book.isbns().any(|j| i == j)))
        .collect()
}

/// Until when `account_id` can contest the decision on `notice`; `None` when there is
/// nothing to contest. The time runs from the sending of the statement of reasons, not
/// from a decision nobody was told about yet.
pub(crate) fn complaint_deadline(
    db: &Db,
    notice: &Notice,
    account_id: &str,
    appeal_days: i64,
) -> Option<i64> {
    let NoticeDecision::Upheld { at, .. } = &notice.decision else { return None };
    if !notice.affected_accounts().contains(&account_id) {
        return None;
    }
    let unsent = db
        .outbox
        .iter()
        .any(|m| m.statement_for.as_ref().is_some_and(|(n, a)| *n == notice.id && a == account_id));
    if unsent {
        return Some(i64::MAX);
    }
    let told = notice.told.get(account_id).copied().unwrap_or(*at).max(*at);
    Some(told + appeal_days * DAY)
}

/// Whether `account_id` can complain about the decision on `notice` now.
pub(crate) fn can_complain(
    db: &Db,
    notice: &Notice,
    account_id: &str,
    appeal_days: i64,
    now: i64,
) -> bool {
    complaint_deadline(db, notice, account_id, appeal_days).is_some_and(|d| now <= d)
        && !db.appeals.iter().any(|a| a.notice_id == notice.id && a.account_id == account_id)
}

/// Whether nothing can change the decision on `notice` for `account_id` any more.
fn is_final(db: &Db, notice: &Notice, account_id: &str, appeal_days: i64, now: i64) -> bool {
    let complaint =
        db.appeals.iter().find(|a| a.notice_id == notice.id && a.account_id == account_id);
    match complaint {
        Some(appeal) => appeal.granted == Some(false),
        None => complaint_deadline(db, notice, account_id, appeal_days).is_none_or(|d| now > d),
    }
}

/// Finds the book a text points at by identifier: a book (`b_…`, also inside a URL), or a
/// gift (`c_…`, or the core's id). Codes are looked up at the core.
pub(crate) fn resolve_location(db: &Db, location: &str) -> Option<String> {
    let separator = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | ';' | '(' | ')' | '<' | '>' | '"' | '\'' | '?' | '&' | '=' | '/' | '«' | '»'
            )
    };
    location
        .split(separator)
        .map(|t| t.trim_matches(|c: char| matches!(c, '.' | ':' | '#')))
        .filter(|t| !t.is_empty())
        .find_map(|token| {
            let book = db.books.iter().find(|b| b.id == token).map(|b| b.id.clone());
            book.or_else(|| {
                db.gifts
                    .iter()
                    .find(|g| g.id == token || g.core_id.as_deref() == Some(token))
                    .map(|g| g.book_id.clone())
            })
        })
}

impl AppState {
    /// The address where `account_id` reads the decision on `notice_id` and contests it.
    /// It works without signing in, so that a suspended, banned or closed account keeps its
    /// recourse; whoever holds the mail holds the link.
    pub(crate) fn decision_path(&self, notice_id: &str, account_id: &str) -> String {
        format!("/decisions/{notice_id}/{account_id}/{}", self.decision_key(notice_id, account_id))
    }

    /// The key at the end of [`AppState::decision_path`] (128 bits).
    pub(crate) fn decision_key(&self, notice_id: &str, account_id: &str) -> String {
        self.keyed("decision", &format!("{notice_id}.{account_id}"))[..32].to_owned()
    }

    /// The book a card's code belongs to, asked from the core.
    async fn book_of_code(&self, code: &str) -> Result<Option<String>, NoticeError> {
        let now = self.now();
        self.counters
            .hit("lookup", LOOKUPS_PER_HOUR, 3_600, now)
            .map_err(|_| NoticeError::CodeUnreadable)?;
        let found = self.core.lookup(code, now).await.map_err(|error| {
            tracing::warn!(%error, "a code quoted in a notice could not be looked up");
            NoticeError::CodeUnreadable
        })?;
        Ok(found.and_then(|gift| {
            self.read(|db| {
                db.gifts
                    .iter()
                    .find(|g| g.core_id.as_deref() == Some(gift.id.as_str()))
                    .map(|g| g.book_id.clone())
            })
        }))
    }

    /// Records a notice (art. 16), acknowledges it (art. 16(4)) and tells the operator.
    /// Codes quoted in it are looked up, then masked: they are neither stored nor mailed.
    /// The answer never says whether a code or an address exists.
    pub(crate) async fn file_notice(
        &self,
        form: NoticeForm,
        locale: Locale,
        client: &str,
    ) -> Result<String, NoticeError> {
        let now = self.now();
        self.counters
            .hit(&format!("notice:{client}"), self.config.rate_notices_per_hour, 3_600, now)
            .map_err(NoticeError::TooMany)?;
        let category = match form.category.as_str() {
            "copyright" => NoticeCategory::Copyright,
            "other" => NoticeCategory::OtherIllegal,
            _ => return Err(NoticeError::Invalid),
        };
        let typed = clean(&form.location, 2_000, true).ok_or(NoticeError::Invalid)?;
        let explanation = clean(&form.explanation, MAX_LONG, true).ok_or(NoticeError::Invalid)?;
        if !form.good_faith {
            return Err(NoticeError::Invalid);
        }
        let name = optional(&form.name, 200, false).map_err(|()| NoticeError::Invalid)?;
        let email = match form.email.trim() {
            "" => None,
            text => Some(normalise_email(text).ok_or(NoticeError::Invalid)?),
        };
        if !form.exception && (name.is_none() || email.is_none()) {
            return Err(NoticeError::Invalid);
        }
        let location = codes::mask(&typed);
        let mut book_id = self.read(|db| resolve_location(db, &location));
        if book_id.is_none()
            && let Some(code) = codes::find(&typed).first()
        {
            match self.book_of_code(&code.compact()).await {
                Ok(found) => book_id = found,
                Err(error) => {
                    // The code is about to be masked: without a title nobody could tell
                    // later which book is meant.
                    let words = location
                        .split_whitespace()
                        .filter(|w| !w.contains(codes::MASK) && !w.contains("://"))
                        .flat_map(str::chars)
                        .filter(|c| c.is_alphabetic())
                        .count();
                    if words < 8 {
                        return Err(error);
                    }
                }
            }
        }
        let id = self.new_id("n_").map_err(|_| NoticeError::Internal)?;
        let notice = Notice {
            id: id.clone(),
            received_at: now,
            locale: locale.code().to_owned(),
            category,
            location,
            book_id: book_id.clone(),
            explanation: codes::mask(&explanation),
            notifier_name: name.unwrap_or_default(),
            notifier_email: email.clone().unwrap_or_default(),
            exception: form.exception,
            good_faith: true,
            decision: NoticeDecision::Open,
            own_initiative: false,
            told: BTreeMap::new(),
        };
        let anonymous = email.is_none();
        let kind = |n: &Notice| (n.book_id.is_some(), n.notifier_email.is_empty());
        let limit = match (book_id.is_some(), anonymous) {
            (true, _) => OPEN_ABOUT_A_BOOK,
            (false, false) => OPEN_UNRESOLVED,
            (false, true) => OPEN_ANONYMOUS,
        };
        let acknowledge = email
            .filter(|to| self.may_mail_stranger("notice", to, ACKNOWLEDGEMENTS_PER_DAY, DAY))
            .map(|to| OutgoingMail {
                to,
                subject: sf(
                    locale,
                    S::MailNoticeAckSubject,
                    &[("id", &id), ("shelf", &self.config.name)],
                ),
                // Nothing the sender typed is repeated: the form is not a way to write to
                // somebody else's mailbox.
                text: sf(
                    locale,
                    S::MailNoticeAckBody,
                    &[("id", &id), ("date", &iso_date(now)), ("shelf", &self.config.name)],
                ),
            });
        let announce = self.counters.hit("announce-notice", ANNOUNCED_PER_HOUR, 3_600, now).is_ok();
        self.write(|db| {
            let open = db.notices.iter().filter(|n| {
                matches!(n.decision, NoticeDecision::Open)
                    && match kind(n) {
                        (true, _) => book_id.is_some(),
                        other => other == (book_id.is_some(), anonymous),
                    }
            });
            if open.count() >= limit {
                return Err(NoticeError::Full);
            }
            db.notices.push(notice);
            if let Some(mail) = acknowledge {
                db.push_mail(mail, now, None);
            }
            if announce {
                self.announce(
                    db,
                    now,
                    S::MailNewNoticeSubject,
                    S::MailNewNoticeBody,
                    &id,
                    &format!("moderation/signalements/{id}"),
                );
            } else {
                db.unannounced_notices = db.unannounced_notices.saturating_add(1);
            }
            Ok(())
        })
        .map_err(|e| match e {
            WriteError::Refused(e) => e,
            WriteError::Storage(_) => NoticeError::Internal,
        })?;
        tracing::info!(notice = %id, "notice received");
        self.settle().await;
        Ok(id)
    }

    /// The operator decides a notice. The records, the mails (statement of reasons, art.
    /// 17; decision, art. 16(5)) and what the core must be told are written together:
    /// whatever fails afterwards is retried.
    pub(crate) async fn decide_notice(
        &self,
        notice_id: &str,
        decision: Decision,
    ) -> Result<(), DecideError> {
        let now = self.now();
        let erased = self.write(|db| {
            let notice = db
                .notices
                .iter()
                .find(|n| n.id == notice_id && matches!(n.decision, NoticeDecision::Open))
                .cloned()
                .ok_or(DecideError::Invalid)?;
            let erased = match &decision {
                Decision::Reject { reason } => {
                    let reason =
                        clean(&codes::mask(reason), MAX_LONG, true).ok_or(DecideError::Invalid)?;
                    if let Some(n) = db.notices.iter_mut().find(|n| n.id == notice_id) {
                        n.decision = NoticeDecision::Rejected { at: now, reason: reason.clone() };
                    }
                    self.tell_notifier(db, &notice, Some(&reason), now);
                    Vec::new()
                }
                Decision::Uphold(uphold) => {
                    let erased = self.uphold(db, &notice, uphold, now)?;
                    self.tell_notifier(db, &notice, None, now);
                    erased
                }
            };
            Ok(erased)
        })?;
        tracing::info!(notice = notice_id, "notice decided");
        self.after_decision(notice_id, &erased).await;
        Ok(())
    }

    /// The operator refuses a book held for review: the same decision as on a notice, at
    /// the shelf's own initiative, with the same statement of reasons and recourse.
    pub(crate) async fn refuse_review(
        &self,
        book_id: &str,
        statement: &str,
        false_declaration: bool,
    ) -> Result<(), DecideError> {
        let now = self.now();
        let id = self.new_id("n_").map_err(|_| DecideError::Internal)?;
        let erased = self.write(|db| {
            let held = db
                .book(book_id)
                .filter(|b| b.is_live() && !b.review.is_empty())
                .ok_or(DecideError::Invalid)?;
            let notice = Notice {
                id: id.clone(),
                received_at: now,
                locale: Locale::default().code().to_owned(),
                category: NoticeCategory::Copyright,
                location: held.id.clone(),
                book_id: Some(held.id.clone()),
                explanation: String::new(),
                notifier_name: String::new(),
                notifier_email: String::new(),
                exception: false,
                good_faith: false,
                decision: NoticeDecision::Open,
                own_initiative: true,
                told: BTreeMap::new(),
            };
            db.notices.push(notice.clone());
            let uphold = Uphold {
                book_id: book_id.to_owned(),
                statement: statement.to_owned(),
                false_declaration,
                ..Uphold::default()
            };
            self.uphold(db, &notice, &uphold, now)
        })?;
        self.after_decision(&id, &erased).await;
        Ok(())
    }

    async fn after_decision(&self, notice_id: &str, erased: &[(String, String)]) {
        let removed: Vec<String> = self.read(|db| {
            db.books
                .iter()
                .filter(|b| b.restorable_after() == Some(notice_id))
                .map(|b| b.id.clone())
                .collect()
        });
        self.drop_links_of(&removed);
        self.finish_removals(erased);
        self.settle().await;
    }

    /// Applies an upheld notice to the records and queues the statements of reasons.
    /// Returns the `(book, sha)` pairs to erase now.
    fn uphold(
        &self,
        db: &mut Db,
        notice: &Notice,
        uphold: &Uphold,
        now: i64,
    ) -> Result<Vec<(String, String)>, DecideError> {
        let statement =
            clean(&codes::mask(&uphold.statement), MAX_LONG, true).ok_or(DecideError::Invalid)?;
        let book = db
            .book(uphold.book_id.trim())
            .filter(|b| b.is_live())
            .cloned()
            .ok_or(DecideError::Invalid)?;
        // Another account's book goes only if the operator ticked it: the same file or ISBN
        // does not make it unlawful there.
        let mut removed = vec![book.clone()];
        for other in other_copies(db, &book) {
            if uphold.also.contains(&other.id) {
                removed.push(other.clone());
            }
        }
        let ids: Vec<String> = removed.iter().map(|b| b.id.clone()).collect();
        for copy in db.books.iter_mut().filter(|b| ids.contains(&b.id)) {
            copy.removed = Some(Removal::TakenDown { notice_id: notice.id.clone() });
            copy.removed_at = Some(now);
            // A refusal is the review; anything else leaves it to be done, should the book
            // come back.
            if notice.own_initiative && copy.id == book.id {
                copy.review.clear();
            }
        }
        let mut block = |kind: BlockKind, value: &str| {
            if !db.blocklist.iter().any(|e| e.kind == kind && e.value == value) {
                db.blocklist.push(BlockEntry {
                    kind,
                    value: value.to_owned(),
                    added_at: now,
                    notice_id: notice.id.clone(),
                });
            }
        };
        block(BlockKind::Sha256, &book.sha256);
        for isbn in removed.iter().flat_map(Book::isbns) {
            if uphold.block_isbns.iter().any(|i| i == isbn) {
                block(BlockKind::Isbn, isbn);
            }
        }
        // The strike goes to the uploader of the noticed book, never to the operator, whose
        // sanction would leave the shelf without a moderator.
        let operator = db.account(&book.account_id).is_some_and(|a| self.is_operator(a));
        let strike = !operator && (!notice.own_initiative || uphold.false_declaration);
        let (mut suspended, mut banned) = (false, false);
        if strike && let Some(account) = db.account_mut(&book.account_id) {
            account.upheld_notices += 1;
            if uphold.false_declaration {
                account.false_declarations += 1;
            }
            match account.status {
                AccountStatus::Active if self.is_over(account) => {
                    account.status = AccountStatus::Suspended { at: now };
                    suspended = true;
                }
                AccountStatus::Suspended { .. } => {
                    // Recurrence after suspension.
                    account.status =
                        AccountStatus::Banned { at: now, notice_id: Some(notice.id.clone()) };
                    banned = true;
                }
                _ => {}
            }
        }
        let mut all = ids.clone();
        if banned {
            db.sessions.retain(|s| s.account_id != book.account_id);
            let live = db.books.iter_mut().filter(|b| b.is_live());
            for other in live.filter(|b| b.account_id == book.account_id) {
                other.removed = Some(Removal::Banned { notice_id: notice.id.clone() });
                other.removed_at = Some(now);
                all.push(other.id.clone());
            }
        }
        suspend_gifts_of(db, &all, now);
        let mut erased = Vec::new();
        if uphold.erase_now {
            cancel_gifts_of(db, &ids, now);
            for copy in db.books.iter_mut().filter(|b| ids.contains(&b.id)) {
                erase_book(copy, None, now);
                erased.push((copy.id.clone(), copy.sha256.clone()));
            }
        }
        if let Some(n) = db.notices.iter_mut().find(|n| n.id == notice.id) {
            n.decision = NoticeDecision::Upheld {
                at: now,
                book_id: book.id.clone(),
                account_id: book.account_id.clone(),
                statement: statement.clone(),
                false_declaration: uphold.false_declaration,
                suspended,
                strike,
                others: removed[1..]
                    .iter()
                    .map(|b| AffectedBook {
                        book_id: b.id.clone(),
                        account_id: b.account_id.clone(),
                    })
                    .collect(),
                erased: uphold.erase_now,
            };
            n.book_id = Some(book.id.clone());
        }
        for copy in &removed {
            self.queue_statement(db, notice, copy, &book, uphold, &statement, now);
        }
        Ok(erased)
    }

    /// Whether the counts of an account reach the suspension thresholds.
    fn is_over(&self, account: &Account) -> bool {
        account.upheld_notices >= self.config.suspend_after_upheld
            || account.false_declarations >= self.config.suspend_after_false_declarations
    }

    fn tell_notifier(&self, db: &mut Db, notice: &Notice, reason: Option<&str>, now: i64) {
        if notice.notifier_email.is_empty() {
            return;
        }
        let locale = locale_of(&notice.locale);
        let mut text = match reason {
            Some(reason) => {
                sf(locale, S::MailNoticeRejected, &[("id", &notice.id), ("reason", reason)])
            }
            None => sf(locale, S::MailNoticeUpheld, &[("id", &notice.id)]),
        };
        text.push_str(s(locale, S::MailNotifierRedress));
        let mail = OutgoingMail {
            to: notice.notifier_email.clone(),
            subject: sf(
                locale,
                S::MailNoticeDecisionSubject,
                &[("id", &notice.id), ("shelf", &self.config.name)],
            ),
            text,
        };
        db.push_mail(mail, now, None);
    }

    /// The statement of reasons (art. 17) for one removed book.
    #[allow(clippy::too_many_arguments)]
    fn queue_statement(
        &self,
        db: &mut Db,
        notice: &Notice,
        copy: &Book,
        noticed: &Book,
        uphold: &Uphold,
        statement: &str,
        now: i64,
    ) {
        let Some(owner) = db.account(&copy.account_id).filter(|a| !a.email.is_empty()).cloned()
        else {
            return;
        };
        let locale = locale_of(&owner.locale);
        let shelf = self.config.name.as_str();
        let ground = match notice.category {
            NoticeCategory::Copyright => s(locale, S::GroundCopyright),
            NoticeCategory::OtherIllegal => s(locale, S::GroundOther),
        };
        let main = copy.id == noticed.id;
        let false_text =
            if main && uphold.false_declaration { s(locale, S::FalseDeclaration) } else { "" };
        let facts = if notice.own_initiative {
            s(locale, S::FactsReview).to_owned()
        } else {
            let received = iso_date(notice.received_at);
            sf(locale, S::FactsNotice, &[("notice", &notice.id), ("received", &received)])
        };
        let effect = s(locale, if uphold.erase_now { S::EffectErased } else { S::EffectSuspended });
        let link =
            format!("{}{}", self.config.public_url, self.decision_path(&notice.id, &owner.id));
        let mut text = sf(
            locale,
            S::MailSorBody,
            &[
                ("title", &copy.title),
                ("book", &copy.id),
                ("shelf", shelf),
                ("date", &iso_date(now)),
                ("effect", effect),
                ("facts", &facts),
                ("statement", statement),
                ("ground", ground),
                ("false", false_text),
                ("days", &self.config.appeal_days.to_string()),
                ("link", &link),
            ],
        );
        let sanction = match owner.status {
            _ if !main => None,
            AccountStatus::Suspended { at } if at == now => Some(S::MailSuspended),
            AccountStatus::Banned { at, .. } if at == now => Some(S::MailBanned),
            _ => None,
        };
        if let Some(sanction) = sanction {
            text.push_str(&sf(
                locale,
                sanction,
                &[
                    ("upheld", &owner.upheld_notices.to_string()),
                    ("false", &owner.false_declarations.to_string()),
                ],
            ));
        }
        let mail = OutgoingMail {
            to: owner.email,
            subject: sf(locale, S::MailSorSubject, &[("title", &copy.title), ("shelf", shelf)]),
            text,
        };
        db.push_mail(mail, now, Some((notice.id.clone(), owner.id)));
    }

    /// An owner contests a decision about their book (internal complaint), signed in or
    /// with the link of the mail.
    pub(crate) async fn file_appeal(
        &self,
        account_id: &str,
        notice_id: &str,
        text: &str,
    ) -> Result<(), DecideError> {
        let now = self.now();
        let text = clean(&codes::mask(text), MAX_LONG, true).ok_or(DecideError::Invalid)?;
        let id = self.new_id("r_").map_err(|_| DecideError::Internal)?;
        let days = self.config.appeal_days;
        self.write(|db| {
            let allowed = db
                .notices
                .iter()
                .find(|n| n.id == notice_id)
                .is_some_and(|n| can_complain(db, n, account_id, days, now));
            if !allowed {
                return Err(DecideError::Invalid);
            }
            db.appeals.push(Appeal {
                id: id.clone(),
                notice_id: notice_id.to_owned(),
                account_id: account_id.to_owned(),
                filed_at: now,
                text,
                granted: None,
                answer: None,
                decided_at: None,
            });
            self.announce(
                db,
                now,
                S::MailNewComplaintSubject,
                S::MailNewComplaintBody,
                notice_id,
                "moderation",
            );
            Ok(())
        })?;
        self.settle().await;
        Ok(())
    }

    /// The operator answers a complaint. Granting it undoes the decision for the account
    /// that complained: its books and cards work again if the files were kept, the blocks
    /// on them go, and a strike with the sanction it caused is lifted. Dismissing it makes
    /// the decision final for that account.
    pub(crate) async fn decide_appeal(
        &self,
        appeal_id: &str,
        grant: bool,
        answer: &str,
    ) -> Result<(), DecideError> {
        let now = self.now();
        let answer = clean(&codes::mask(answer), MAX_LONG, true).ok_or(DecideError::Invalid)?;
        self.write(|db| {
            let appeal = db
                .appeals
                .iter_mut()
                .find(|a| a.id == appeal_id && a.granted.is_none())
                .ok_or(DecideError::Invalid)?;
            appeal.granted = Some(grant);
            appeal.answer = Some(answer.clone());
            appeal.decided_at = Some(now);
            let (account_id, notice_id) = (appeal.account_id.clone(), appeal.notice_id.clone());
            if grant {
                self.undo(db, &notice_id, &account_id, now);
            }
            if let Some(account) = db.account(&account_id).filter(|a| !a.email.is_empty()) {
                let locale = locale_of(&account.locale);
                let body = if grant { S::MailAppealGranted } else { S::MailAppealDismissed };
                let mail = OutgoingMail {
                    to: account.email.clone(),
                    subject: sf(locale, S::MailAppealSubject, &[("shelf", &self.config.name)]),
                    text: sf(locale, body, &[("notice", &notice_id), ("answer", &answer)]),
                };
                db.push_mail(mail, now, None);
            }
            Ok(())
        })?;
        self.finish_decisions();
        self.settle().await;
        Ok(())
    }

    /// Undoes the decision on a notice for one account.
    fn undo(&self, db: &mut Db, notice_id: &str, account_id: &str, now: i64) {
        let Some(notice) = db.notices.iter().find(|n| n.id == notice_id).cloned() else { return };
        let NoticeDecision::Upheld { account_id: noticed, strike, false_declaration, .. } =
            &notice.decision
        else {
            return;
        };
        let main = noticed == account_id;
        // Blocks: all of the decision's for the uploader of the noticed book; otherwise
        // those on the complainant's own books.
        let theirs: Vec<String> = db
            .books
            .iter()
            .filter(|b| b.account_id == account_id)
            .flat_map(|b| b.isbns().map(str::to_owned).chain([b.sha256.clone()]))
            .collect();
        db.blocklist.retain(|e| e.notice_id != notice_id || !(main || theirs.contains(&e.value)));
        let mut lifts_ban = false;
        if main && let Some(account) = db.account_mut(account_id) {
            if *strike {
                account.upheld_notices = account.upheld_notices.saturating_sub(1);
                if *false_declaration {
                    account.false_declarations = account.false_declarations.saturating_sub(1);
                }
            }
            let over = self.is_over(account);
            let after =
                if over { AccountStatus::Suspended { at: now } } else { AccountStatus::Active };
            match &account.status {
                AccountStatus::Suspended { .. } if !over => account.status = after,
                AccountStatus::Banned { notice_id: cause, .. }
                    if !over || cause.as_deref() == Some(notice_id) =>
                {
                    lifts_ban = true;
                    account.status = after;
                }
                _ => {}
            }
        }
        let mut restored = Vec::new();
        for book in db.books.iter_mut().filter(|b| b.account_id == account_id && b.keeps_file()) {
            let back = match &book.removed {
                Some(Removal::TakenDown { notice_id: by }) => by == notice_id,
                Some(Removal::Banned { .. }) => lifts_ban,
                _ => false,
            };
            if back {
                book.removed = None;
                book.removed_at = None;
                restored.push(book.id.clone());
            }
        }
        // A refusal undone is an acceptance by the operator.
        if main
            && notice.own_initiative
            && let Some(account) = db.account_mut(account_id)
        {
            account.accepted_at.get_or_insert(now);
        }
        resume_gifts_of(db, &restored);
    }

    /// Makes final the decisions that can no longer be contested: files erased, cards
    /// cancelled. Returns the number of books. Waits while the clock is not believed: none of
    /// it can be undone.
    pub(crate) fn finish_decisions(&self) -> usize {
        let now = self.now();
        if !self.read(|db| db.clock_is_believed(now)) {
            return 0;
        }
        let days = self.config.appeal_days;
        let due = self.read(|db| {
            db.books
                .iter()
                .filter(|b| {
                    b.restorable_after().is_some_and(|id| {
                        db.notices
                            .iter()
                            .find(|n| n.id == id)
                            .is_none_or(|n| is_final(db, n, &b.account_id, days, now))
                    })
                })
                .map(|b| (b.id.clone(), b.sha256.clone()))
                .collect::<Vec<_>>()
        });
        if due.is_empty() {
            return 0;
        }
        let ids: Vec<String> = due.iter().map(|(id, _)| id.clone()).collect();
        let result = self.write(|db| {
            for book in db.books.iter_mut().filter(|b| ids.contains(&b.id)) {
                erase_book(book, None, now);
            }
            cancel_gifts_of(db, &ids, now);
            Ok::<(), ()>(())
        });
        if result.is_err() {
            return 0;
        }
        self.finish_removals(&due);
        due.len()
    }

    /// The operator adds an ISBN or a publisher's prefix to the blocklist, or removes an
    /// entry. Existing books are not touched.
    pub(crate) fn edit_blocklist(
        &self,
        kind: BlockKind,
        value: &str,
        add: bool,
    ) -> Result<(), DecideError> {
        let now = self.now();
        let value = if add {
            let digits: String = value.chars().filter(char::is_ascii_alphanumeric).collect();
            let valid = match kind {
                BlockKind::Isbn => super::parse_isbn(value),
                BlockKind::IsbnPrefix => Some(digits).filter(|d| super::is_isbn_prefix(d)),
                BlockKind::Sha256 => None,
            };
            valid.ok_or(DecideError::Invalid)?
        } else {
            value.to_owned()
        };
        self.write(|db| {
            let known = db.blocklist.iter().position(|e| e.kind == kind && e.value == value);
            match (add, known) {
                (true, None) => db.blocklist.push(BlockEntry {
                    kind,
                    value,
                    added_at: now,
                    notice_id: crate::store::BLOCKED_BY_OPERATOR.to_owned(),
                }),
                (false, Some(at)) => {
                    db.blocklist.remove(at);
                }
                (true, Some(_)) => {}
                (false, None) => return Err(DecideError::Invalid),
            }
            Ok(())
        })?;
        Ok(())
    }
}
