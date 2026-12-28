//! Periodic work: retention, inactive accounts, final decisions, mails and messages to the
//! core that failed. The binary runs [`AppState::maintain`] every five minutes, whether or
//! not anybody uses the shelf.

use std::sync::atomic::Ordering;

use super::gifts::{close_record, erase_book};
use super::{DAY, locale_of};
use crate::clock::iso_date;
use crate::mail::OutgoingMail;
use crate::state::{AppState, WriteError};
use crate::store::{AccountStatus, Db, Gift, GiftState, NoticeDecision, OutboxMail, Removal};
use crate::text::{S, sf};

/// A mail is tried for this long, then left for the operator to see.
const MAIL_RETRY: i64 = 7 * DAY;
/// Notice of the closing of an inactive account.
const INACTIVITY_NOTICE: i64 = 30 * DAY;

/// Whether the shelf has given up sending this mail.
pub(crate) fn is_undeliverable(mail: &OutboxMail) -> bool {
    mail.attempts > 0 && mail.next_at >= mail.created_at + MAIL_RETRY
}

impl AppState {
    /// Sends the mails that are due. Each is removed once the mail server has taken it; a
    /// failure is tried again after 5 minutes, then at longer intervals for a week.
    pub(crate) async fn flush_outbox(&self) {
        let now = self.now();
        let due: Vec<OutboxMail> = self.read(|db| {
            db.outbox.iter().filter(|m| m.next_at <= now && !is_undeliverable(m)).cloned().collect()
        });
        for mail in due {
            let Some(_guard) = self.busy.take(&mail.id) else { continue };
            // Sent before, but the disk was full and it could not be crossed off: not again.
            let already = self.sent_mails().contains(&mail.id);
            // Another task may have sent it since the list was made.
            if !self.read(|db| db.outbox.iter().any(|m| m.id == mail.id && m.next_at <= now)) {
                continue;
            }
            let outgoing = OutgoingMail {
                to: mail.to.clone(),
                subject: mail.subject.clone(),
                text: mail.text.clone(),
            };
            let sent = if already { Ok(()) } else { self.mailer.send(outgoing, now).await };
            if sent.is_ok() {
                self.sent_mails().insert(mail.id.clone());
            }
            let crossed_off = self.write(|db| {
                match &sent {
                    Ok(()) => {
                        db.outbox.retain(|m| m.id != mail.id);
                        if let Some((notice, account)) = &mail.statement_for
                            && let Some(n) = db.notices.iter_mut().find(|n| n.id == *notice)
                        {
                            n.told.entry(account.clone()).or_insert(now);
                        }
                    }
                    Err(_) => {
                        if let Some(m) = db.outbox.iter_mut().find(|m| m.id == mail.id) {
                            m.attempts = m.attempts.saturating_add(1);
                            m.next_at = now + (300_i64 << m.attempts.min(7).saturating_sub(1));
                        }
                    }
                }
                Ok::<(), ()>(())
            });
            if crossed_off.is_ok() {
                self.sent_mails().remove(&mail.id);
            }
            if let Err(error) = sent {
                tracing::warn!(mail = %mail.id, %error, "a mail was not sent; will retry");
            }
        }
    }

    /// Applies the retention periods (`Config::retention`): expired sign-in links and
    /// sessions; connection data; download pseudonyms and old delivery records; recipients'
    /// names; files of books whose gifts were all cancelled; declarations of erased books;
    /// old decided notices; identities of closed accounts; inactive accounts; decisions
    /// that became final. Returns the number of records changed.
    ///
    /// Nothing at all while the clock is not believed ([`Db::clock_is_believed`]): after a
    /// jump, or a start with a time far from the last one noted, it waits seven days.
    pub fn purge(&self) -> usize {
        self.drop_expired_links();
        let now = self.now();
        let mut noted = self.read(Db::clone_times);
        if noted.note_time(now) {
            let kept = self.write(|db| {
                db.note_time(now);
                Ok::<(), ()>(())
            });
            if kept.is_err() {
                return 0;
            }
        }
        if !self.read(|db| db.clock_is_believed(now)) {
            return 0;
        }
        let mut changed = self.purge_deliveries(now) + self.finish_decisions();
        let result = self.write(|db| {
            let (count, erased) = self.purge_records(db, now);
            if count == 0 { Err(()) } else { Ok((count, erased)) }
        });
        match result {
            Ok((count, erased)) => {
                self.finish_removals(&erased);
                changed += count;
            }
            // Nothing to purge: nothing was written.
            Err(WriteError::Refused(())) => {}
            Err(WriteError::Storage(error)) => {
                tracing::error!(%error, "retention purge failed");
            }
        }
        changed
    }

    /// The delivery log is a file of its own: it is rewritten at most once a day.
    fn purge_deliveries(&self, now: i64) -> usize {
        if now.saturating_sub(self.log_purged_at.load(Ordering::Relaxed)) < DAY {
            return 0;
        }
        self.log_purged_at.store(now, Ordering::Relaxed);
        let r = &self.config.retention;
        let result = self.rewrite_deliveries(|events| {
            let mut changed = 0;
            for event in events.iter_mut() {
                if event.client.is_some() && event.at + r.security_log_days * DAY <= now {
                    event.client = None;
                    changed += 1;
                }
            }
            let before = events.len();
            events.retain(|e| e.at + r.delivery_days * DAY > now);
            changed + before - events.len()
        });
        result.unwrap_or_else(|error| {
            tracing::error!(%error, "the delivery log could not be purged");
            0
        })
    }

    #[allow(clippy::too_many_lines)]
    fn purge_records(&self, db: &mut Db, now: i64) -> (usize, Vec<(String, String)>) {
        let r = &self.config.retention;
        let mut changed = 0usize;
        let mut erased = Vec::new();
        let before = db.login_tokens.len() + db.sessions.len() + db.outbox.len();
        db.login_tokens.retain(|t| t.expires_at > now);
        db.sessions.retain(|s| s.expires_at > now);
        // Mails nobody could be sent stay visible to the operator for a month.
        db.outbox.retain(|m| m.created_at + 30 * DAY > now);
        changed += before - db.login_tokens.len() - db.sessions.len() - db.outbox.len();
        for event in &mut db.content_log {
            if event.connection.is_some() && event.at + r.connection_days * DAY <= now {
                event.connection = None;
                event.port = None;
                event.protocol = None;
                changed += 1;
            }
        }
        let before = db.content_log.len();
        db.content_log.retain(|e| e.at + r.declaration_days.max(r.connection_days) * DAY > now);
        changed += before - db.content_log.len();
        for gift in &mut db.gifts {
            if gift.recipient_name.is_some()
                && !matches!(gift.state, GiftState::Pending { .. })
                && gift.created_at + r.recipient_days * DAY <= now
            {
                gift.recipient_name = None;
                changed += 1;
            }
        }
        // Books whose gifts were all cancelled: the file goes after the idle period.
        let mut idle = Vec::new();
        for book in db.books.iter().filter(|b| b.is_live()) {
            let gifts: Vec<&Gift> = db.gifts.iter().filter(|g| g.book_id == book.id).collect();
            let times: Option<Vec<i64>> = gifts
                .iter()
                .map(|g| match g.state {
                    GiftState::Cancelled { at } => Some(at),
                    _ => None,
                })
                .collect();
            if let Some(last) = times.and_then(|t| t.into_iter().max())
                && last + r.idle_file_days * DAY <= now
            {
                idle.push(book.id.clone());
            }
        }
        for book in db.books.iter_mut().filter(|b| idle.contains(&b.id)) {
            erase_book(book, Some(Removal::Expired), now);
            erased.push((book.id.clone(), book.sha256.clone()));
            changed += 1;
        }
        changed += self.close_inactive(db, now, &mut erased);
        // Erased books keep their declaration for the limitation period.
        let gone: Vec<String> = db
            .books
            .iter()
            .filter(|b| b.erased_at.is_some_and(|at| at + r.declaration_days * DAY <= now))
            .map(|b| b.id.clone())
            .collect();
        db.books.retain(|b| !gone.contains(&b.id));
        db.gifts.retain(|g| !gone.contains(&g.book_id));
        changed += gone.len();
        // Decided notices (and their complaints) after the notice period, unless a book
        // still depends on the decision.
        let old: Vec<String> = db
            .notices
            .iter()
            .filter(|n| {
                !matches!(n.decision, NoticeDecision::Open)
                    && n.received_at + r.notice_days * DAY <= now
                    && !db.books.iter().any(|b| b.restorable_after() == Some(n.id.as_str()))
            })
            .map(|n| n.id.clone())
            .collect();
        db.notices.retain(|n| !old.contains(&n.id));
        db.appeals.retain(|a| !old.contains(&a.notice_id));
        changed += old.len();
        for account in &mut db.accounts {
            let ended = match account.status {
                AccountStatus::Closed { at } | AccountStatus::Banned { at, .. } => Some(at),
                _ => None,
            };
            if let Some(at) = ended
                && account.erased_at.is_none()
                && at + r.identity_days * DAY <= now
            {
                account.identity = None;
                account.email.clear();
                account.known_networks.clear();
                account.erased_at = Some(now);
                changed += 1;
            }
        }
        if db.unannounced_notices > 0 && self.counters.hit("announce-digest", 1, 3_600, now).is_ok()
        {
            let count = db.unannounced_notices.to_string();
            self.announce(
                db,
                now,
                S::MailManyNoticesSubject,
                S::MailManyNoticesBody,
                &count,
                "moderation",
            );
            db.unannounced_notices = 0;
            changed += 1;
        }
        (changed, erased)
    }

    /// Accounts nobody has signed in to for the configured time, and without any gift that
    /// can still be used, are warned, then closed a month later. Without this rule their
    /// identities would be kept for ever.
    fn close_inactive(&self, db: &mut Db, now: i64, erased: &mut Vec<(String, String)>) -> usize {
        let limit = self.config.retention.inactive_account_days * DAY;
        let mut changed = 0;
        let due: Vec<(String, Option<i64>)> = db
            .accounts
            .iter()
            .filter(|a| {
                matches!(a.status, AccountStatus::Active | AccountStatus::Suspended { .. })
                    && !self.is_operator(a)
                    && a.last_seen_at + limit - INACTIVITY_NOTICE <= now
                    && !db.gifts.iter().any(|g| {
                        g.account_id == a.id && !g.is_cancelled() && g.finished_at.is_none()
                    })
            })
            .map(|a| (a.id.clone(), a.inactivity_warned_at))
            .collect();
        for (id, warned) in due {
            match warned {
                Some(at) if at + INACTIVITY_NOTICE <= now => {
                    erased.extend(close_record(db, &id, now));
                    tracing::info!(account = %id, "inactive account closed");
                    changed += 1;
                }
                Some(_) => {}
                None => {
                    let Some(account) = db.account_mut(&id) else { continue };
                    account.inactivity_warned_at = Some(now);
                    let locale = locale_of(&account.locale);
                    let date = iso_date(now + INACTIVITY_NOTICE);
                    let link = format!("{}/connexion", self.config.public_url);
                    let values =
                        [("shelf", self.config.name.as_str()), ("date", &date), ("link", &link)];
                    let mail = OutgoingMail {
                        to: account.email.clone(),
                        subject: sf(locale, S::MailInactiveSubject, &values),
                        text: sf(locale, S::MailInactiveBody, &values),
                    };
                    db.push_mail(mail, now, None);
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Periodic work: [`AppState::purge`], then the mails and the messages to the core that
    /// are still waiting.
    pub async fn maintain(&self) {
        self.refresh_finished().await;
        let _ = self.purge();
        self.flush_outbox().await;
        self.sync_core().await;
    }
}
