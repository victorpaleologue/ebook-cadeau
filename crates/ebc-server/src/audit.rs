//! The event log (`audit.log`): one JSON line per action, in order, each carrying the
//! SHA-256 of the previous one, so that a line cannot be changed, removed or inserted
//! without breaking the chain from there on.
//!
//! It answers "who created, claimed, reissued, cancelled or blocked what, and when", and
//! it is what protects a restore: events newer than a restored `db.json` are applied to
//! it again ([`replay`]). It never contains a code, a name, a message, an e-mail address
//! or an IP address. It does contain gift ids, times and device classes, which together
//! are pseudonymous data; the service never deletes it (`README.md`, "The event log").

use ebc_partner::{Evidence, sha256_hex};
use serde::{Deserialize, Serialize};

use crate::store::Db;

/// `prev` of the first line.
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// What happened, before it gets its place in the log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    /// Unix seconds.
    pub at: i64,
    /// `gift.created`, `gift.claimed`, `gift.sent`, `gift.redirected`, `gift.fulfilled`,
    /// `gift.reissued`, `gift.cancelled`, `gift.suspended`, `gift.resumed`, `gift.forgotten`,
    /// `gift.printed`, `block.added`, `block.removed`, `cover.withdrawn`,
    /// `cover.restored`, `export`, `notice.received`, `log.restarted`, `data.restored`,
    /// `gap.accepted`.
    pub event: String,
    /// The partner concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner: Option<String>,
    /// The gift concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gift: Option<String>,
    /// The ISBN (or prefix) concerned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    /// The claim: its number for this gift, the one the partner got as `ebc_claim`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<u32>,
    /// Device class of the claim (`kobo`, `mobile`…): what the browser said or the
    /// visitor chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// A detail with a fixed vocabulary per event (delivery type, block id, a count).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The signed request that caused the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<Evidence>,
}

impl AuditEvent {
    /// An event of the service itself.
    #[must_use]
    pub fn new(event: &str, at: i64) -> Self {
        Self { at, event: event.to_owned(), ..Self::default() }
    }

    /// An event about a gift.
    #[must_use]
    pub fn of_gift(event: &str, at: i64, gift: &crate::store::GiftRecord) -> Self {
        Self {
            partner: gift.partner.clone(),
            gift: Some(gift.id.clone()),
            isbn: gift.book.isbn13.as_ref().map(ebc_isbn::Isbn13::to_plain),
            ..Self::new(event, at)
        }
    }
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLine {
    /// Position, from 1.
    pub seq: u64,
    /// `hash` of the previous line ([`GENESIS`] for the first).
    pub prev: String,
    /// What happened.
    #[serde(flatten)]
    pub event: AuditEvent,
    /// SHA-256 of `"{seq}\n{prev}\n{event as JSON}"`.
    pub hash: String,
}

/// The end of the log, as `db.json` remembers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditHead {
    /// `seq` of the last line.
    pub seq: u64,
    /// Its hash.
    pub hash: String,
}

impl Default for AuditHead {
    fn default() -> Self {
        Self { seq: 0, hash: GENESIS.to_owned() }
    }
}

fn line_hash(seq: u64, prev: &str, event: &AuditEvent) -> String {
    let json = serde_json::to_string(event).unwrap_or_default();
    sha256_hex(format!("{seq}\n{prev}\n{json}").as_bytes())
}

/// Chains `events` after `head`; returns the lines to append and the new head.
#[must_use]
pub fn chain(head: &AuditHead, events: &[AuditEvent]) -> (String, AuditHead) {
    let mut head = head.clone();
    let mut text = String::new();
    for event in events {
        let seq = head.seq + 1;
        let hash = line_hash(seq, &head.hash, event);
        let line = AuditLine { seq, prev: head.hash, event: event.clone(), hash: hash.clone() };
        text.push_str(&serde_json::to_string(&line).unwrap_or_default());
        text.push('\n');
        head = AuditHead { seq, hash };
    }
    (text, head)
}

/// Why a log is not intact.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("event log: line {line} {reason}")]
pub struct BrokenLog {
    /// Line number, from 1.
    pub line: usize,
    /// What is wrong.
    pub reason: &'static str,
}

/// Parses a log and checks its chain. The chain shows that lines were not changed, removed
/// or inserted *after* somebody else noted a head (partners get it with every list,
/// `docs/api.md` §4.8); whoever can write the file can also write a new chain. A last line without a line break is what a power cut
/// leaves of an interrupted write: it is ignored.
///
/// # Errors
/// [`BrokenLog`] at the first line that does not follow from the previous one.
pub fn verify(text: &str) -> Result<Vec<AuditLine>, BrokenLog> {
    let complete = text.rfind('\n').map_or("", |end| &text[..=end]);
    let mut lines: Vec<AuditLine> = Vec::new();
    let mut previous = AuditHead::default();
    for (index, raw) in complete.lines().enumerate() {
        let broken = |reason| BrokenLog { line: index + 1, reason };
        let line: AuditLine = serde_json::from_str(raw).map_err(|_| broken("is not a log line"))?;
        // A log started again after its predecessor was put away says so, and goes on from
        // the head that `db.json` knew.
        let restarted = index == 0 && line.event.event == "log.restarted";
        if !restarted && (line.prev != previous.hash || line.seq != previous.seq + 1) {
            return Err(broken("does not follow the previous line"));
        }
        if line.hash != line_hash(line.seq, &line.prev, &line.event) {
            return Err(broken("was changed"));
        }
        previous = AuditHead { seq: line.seq, hash: line.hash.clone() };
        lines.push(line);
    }
    Ok(lines)
}

/// What [`replay`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replayed {
    /// Events applied again.
    pub applied: usize,
    /// Gifts created after the backup: they are lost, their codes unknown.
    pub lost_gifts: Vec<String>,
    /// Gifts whose code was replaced after the backup. The new code is lost and the old
    /// one stays void: the partner must reissue.
    pub to_reissue: Vec<String>,
}

/// Applies to a restored data set the events that are newer than it: cancellations,
/// suspensions, blocks, withdrawn covers and claims happen again; a code replaced since is
/// void again. Nothing a partner had stopped comes back to life.
pub fn replay(db: &mut Db, lines: &[AuditLine]) -> Replayed {
    use ebc_model::GiftStatus;
    let mut outcome = Replayed::default();
    let from = db.audit_head.seq;
    for line in lines.iter().filter(|line| line.seq > from) {
        outcome.applied += 1;
        let event = &line.event;
        match event.event.as_str() {
            "block.added" => {
                if let (Some(isbn), Some(detail)) = (&event.isbn, &event.detail) {
                    let (id, urgent) = detail
                        .split_once(' ')
                        .map_or((detail.as_str(), false), |(id, rest)| (id, rest == "urgent"));
                    db.blocks.entry(id.to_owned()).or_insert_with(|| crate::store::BlockRecord {
                        id: id.to_owned(),
                        partner: event.partner.clone().unwrap_or_default(),
                        prefix: isbn.clone(),
                        urgent,
                        reason: None,
                        created_at: event.at,
                    });
                }
            }
            "block.removed" => {
                if let Some(id) = &event.detail {
                    db.blocks.remove(id);
                }
            }
            "cover.withdrawn" | "cover.restored" => {
                if let (Some(partner), Some(isbn)) = (&event.partner, &event.isbn) {
                    if event.event == "cover.withdrawn" {
                        db.withdraw_cover(partner, isbn, event.at);
                    } else {
                        db.withdrawn_covers.retain(|w| (&w.partner, &w.isbn) != (partner, isbn));
                    }
                }
            }
            _ => {}
        }
        let Some(id) = &event.gift else { continue };
        let Some(gift) = db.gifts.get_mut(id) else {
            if event.event == "gift.created" {
                outcome.lost_gifts.push(id.clone());
            }
            continue;
        };
        match event.event.as_str() {
            "gift.cancelled" => {
                gift.status = GiftStatus::Cancelled;
                gift.ended_at.get_or_insert(event.at);
                gift.forget_personal_data();
                let _ = gift.take_files();
                db.end_sessions(id);
            }
            "gift.reissued" => {
                let old = std::mem::take(&mut gift.code_hash);
                gift.code_nonce = None;
                gift.reissues = gift.reissues.saturating_add(1);
                gift.claims = 0;
                db.codes.remove(&old);
                db.voided.insert(old, event.at);
                db.end_sessions(id);
                if !outcome.to_reissue.contains(id) {
                    outcome.to_reissue.push(id.clone());
                }
            }
            "gift.forgotten" => {
                (gift.giver_name, gift.recipient_name, gift.message) = (None, None, None);
                gift.personal_data_deleted_at = Some(event.at);
            }
            "gift.suspended" => gift.suspended_at = Some(event.at),
            "gift.resumed" => gift.suspended_at = None,
            "gift.fulfilled" => gift.status = GiftStatus::Fulfilled,
            "gift.claimed" | "gift.sent" | "gift.redirected" => {
                gift.count_claim(event.claim.unwrap_or(0), event.at);
            }
            _ => {}
        }
    }
    outcome
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample(n: i64) -> Vec<AuditEvent> {
        (0..n)
            .map(|i| AuditEvent {
                gift: Some(format!("g_{i}")),
                ..AuditEvent::new("gift.created", i)
            })
            .collect()
    }

    #[test]
    fn a_chain_verifies_and_continues() {
        let (first, head) = chain(&AuditHead::default(), &sample(3));
        let (second, head2) = chain(&head, &sample(2));
        let lines = verify(&format!("{first}{second}")).unwrap();
        assert_eq!((lines.len(), lines[4].seq, &lines[4].hash), (5, 5, &head2.hash));
        assert_eq!(verify("").unwrap(), []);
        // A torn last write is ignored.
        assert_eq!(verify(&format!("{first}{}", &second[..second.len() / 3])).unwrap().len(), 3);
    }

    #[test]
    fn changes_removals_and_insertions_are_found() {
        let (text, _) = chain(&AuditHead::default(), &sample(4));
        let lines: Vec<&str> = text.lines().collect();
        let join = |lines: &[&str]| lines.join("\n") + "\n";
        assert_eq!(verify(&text.replace("g_1", "g_9")).unwrap_err().line, 2);
        assert_eq!(verify(&join(&[lines[0], lines[2], lines[3]])).unwrap_err().line, 2);
        assert_eq!(verify(&join(&[lines[0], lines[0], lines[1]])).unwrap_err().line, 2);
        assert_eq!(verify(&join(&[lines[1], lines[2]])).unwrap_err().line, 1);
        assert_eq!(verify("not json\n").unwrap_err().line, 1);
    }
}
