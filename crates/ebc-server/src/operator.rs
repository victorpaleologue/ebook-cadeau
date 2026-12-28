//! What the operator can do by hand to one gift, one cover or one notice, while the service
//! runs: `ebc-server suspend g_…` and the like (`README.md`, "Operator commands").
//!
//! The data belongs to the running process, so a command is an order put in the data
//! directory (`commands/`): the service carries it out within a second or two, notes it in
//! the event log and leaves the answer next to it. There is no network interface and no
//! password: whoever may write in the data directory may do everything anyway. An order
//! given while the service is stopped waits for its next start.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::audit::AuditEvent;
use crate::error::{ApiError, ServerError};
use crate::files;
use crate::state::AppState;
use crate::store::EVERY_PARTNER;

/// Directory of the orders, under the data directory.
const DIR: &str = "commands";
/// Largest order read.
const MAX_ORDER_BYTES: u64 = 4 * 1024;
/// Time the command line waits for the answer.
const PATIENCE: Duration = Duration::from_secs(15);

/// An order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Command {
    /// Suspends one gift. Its partner cannot lift it.
    Suspend {
        /// The gift id.
        gift: String,
    },
    /// Lifts the operator's own suspension.
    Resume {
        /// The gift id.
        gift: String,
    },
    /// Withdraws a cover: of an ISBN for all partners, or of one gift.
    WithdrawCover {
        /// An ISBN, or a gift id (`g_…`).
        what: String,
    },
    /// Lets the cover of an ISBN be sent again (images must be sent anew).
    RestoreCover {
        /// The ISBN.
        isbn: String,
    },
    /// The lines of one partner's gifts for the books of one publisher, as CSV and without
    /// what concerns the store alone (`docs/api.md` §4.8).
    Extract {
        /// The partner id.
        partner: String,
        /// An ISBN, or the first digits of ISBNs.
        isbn: String,
    },
    /// Deletes a notice that was dealt with, or that is noise.
    RemoveNotice {
        /// Its reference (`n_…`).
        notice: String,
    },
}

/// What became of an order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// Whether it was carried out.
    pub done: bool,
    /// What happened, in words.
    pub message: String,
}

impl AppState {
    /// Carries out an order of the operator and notes it in the event log.
    ///
    /// # Errors
    /// What is wrong, in words; nothing has changed then.
    pub fn obey(&self, command: &Command) -> Result<String, ApiError> {
        let now = self.now();
        let unknown = || ApiError::not_found("no such gift");
        match command {
            Command::Suspend { gift: id } | Command::Resume { gift: id } => {
                let suspend = matches!(command, Command::Suspend { .. });
                self.db.update(|db| {
                    let gift = db.gifts.get_mut(id).ok_or_else(unknown)?;
                    if gift.operator_suspended_at.is_some() == suspend {
                        return Ok(());
                    }
                    gift.operator_suspended_at = suspend.then_some(now);
                    let event = if suspend { "operator.suspended" } else { "operator.resumed" };
                    let event = AuditEvent::of_gift(event, now, gift);
                    if suspend {
                        db.end_sessions(id);
                    }
                    db.log(event);
                    Ok::<(), ApiError>(())
                })??;
                self.forget_links(id);
                Ok(match suspend {
                    true => format!("{id} is suspended; only `resume` lifts it"),
                    false => {
                        let still = self.gift(id).is_some_and(|gift| self.is_suspended(&gift));
                        let rest =
                            if still { ", but its partner or a block still stops it" } else { "" };
                        format!("{id} is no longer suspended by the operator{rest}")
                    }
                })
            }
            Command::WithdrawCover { what } if what.starts_with("g_") => {
                self.db.update(|db| {
                    let gift = db.gifts.get_mut(what).ok_or_else(unknown)?;
                    gift.cover_refused = true;
                    let files = gift.take_files();
                    let event = AuditEvent::of_gift("gift.cover_refused", now, gift);
                    db.released.extend(files);
                    db.log(event);
                    Ok::<(), ApiError>(())
                })??;
                Ok(format!("the cover of {what} is deleted and refused from now on"))
            }
            Command::WithdrawCover { what: isbn } | Command::RestoreCover { isbn } => {
                let isbn = crate::blocklist::parse_isbn_or_prefix(isbn, false)
                    .map_err(|reason| ApiError::unprocessable("invalid_isbn", reason))?;
                let withdraw = matches!(command, Command::WithdrawCover { .. });
                let gifts = self.db.update(|db| {
                    let gifts = if withdraw {
                        db.withdraw_cover(EVERY_PARTNER, &isbn, now)
                    } else {
                        db.withdrawn_covers
                            .retain(|w| w.partner != EVERY_PARTNER || w.isbn != isbn);
                        0
                    };
                    let event = if withdraw { "cover.withdrawn" } else { "cover.restored" };
                    db.log(AuditEvent {
                        partner: Some(EVERY_PARTNER.to_owned()),
                        isbn: Some(isbn.clone()),
                        ..AuditEvent::new(event, now)
                    });
                    gifts
                })?;
                Ok(if withdraw {
                    format!("the cover of {isbn} is withdrawn for every partner ({gifts} gifts)")
                } else {
                    format!("the cover of {isbn} may be sent again, unless its partner withdrew it")
                })
            }
            Command::Extract { partner, isbn } => {
                crate::routes::statement::extract(self, partner, isbn)
            }
            Command::RemoveNotice { notice } => {
                let removed = self.db.update(|db| {
                    let removed = db.notices.remove(notice).is_some();
                    if removed {
                        db.log(AuditEvent {
                            detail: Some(notice.clone()),
                            ..AuditEvent::new("notice.removed", now)
                        });
                    }
                    removed
                })?;
                if removed {
                    Ok(format!("{notice} is deleted"))
                } else {
                    Err(ApiError::not_found("no such notice"))
                }
            }
        }
    }

    /// Drops the answers nobody came back for. Runs when the service starts.
    pub(crate) fn clear_answers(&self) {
        let Ok(entries) = std::fs::read_dir(self.config.data_dir.join(DIR)) else { return };
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            if path.extension().is_some_and(|e| e == "done") {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Carries out the orders waiting in the data directory. Runs every second or so.
    pub(crate) fn obey_waiting(&self) {
        let dir = self.config.data_dir.join(DIR);
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        let mut orders: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|e| e == "json"))
            .collect();
        orders.sort();
        for path in orders {
            let answer = match read_order(&path) {
                Ok(command) => match self.obey(&command) {
                    Ok(message) => {
                        tracing::warn!(?command, "an order of the operator was carried out");
                        Answer { done: true, message }
                    }
                    Err(error) => Answer { done: false, message: error.message.clone() },
                },
                Err(message) => Answer { done: false, message },
            };
            if !answer.done {
                tracing::error!(path = %path.display(), "an order could not be carried out");
            }
            let text = serde_json::to_vec(&answer).unwrap_or_default();
            // The order goes first: it must not be carried out twice.
            if let Err(error) = std::fs::remove_file(&path)
                .and_then(|()| files::write_private(&path.with_extension("done"), &text))
            {
                tracing::error!(%error, path = %path.display(), "an order cannot be answered");
            }
        }
    }
}

fn read_order(path: &Path) -> Result<Command, String> {
    use std::io::Read as _;
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_ORDER_BYTES).read_to_string(&mut text))
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Hands `command` to the service that uses `data_dir` and waits for its answer. `name` is
/// unique and sorts by time.
///
/// # Errors
/// When the order cannot be written, was refused, or the service did not answer in time.
pub fn give(data_dir: &Path, name: &str, command: &Command) -> Result<String, ServerError> {
    let storage = |error: std::io::Error| ServerError::Storage(error.to_string());
    let dir = data_dir.join(DIR);
    let owner = std::fs::metadata(data_dir).map_err(storage)?;
    files::create_private_dir(&dir).map_err(storage)?;
    let path = dir.join(format!("{name}.json"));
    files::write_private(&path, &serde_json::to_vec(command).unwrap_or_default())
        .map_err(storage)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if std::fs::metadata(&path).map_err(storage)?.uid() != owner.uid() {
            let _ = std::fs::remove_file(&path);
            return Err(ServerError::Config(
                "run this command as the service's own account (sudo -u …): it could not read \
                 an order of another one"
                    .to_owned(),
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = owner;
    let answer = path.with_extension("done");
    let started = std::time::Instant::now();
    while started.elapsed() < PATIENCE {
        if let Ok(text) = std::fs::read(&answer) {
            let _ = std::fs::remove_file(&answer);
            let answer: Answer = serde_json::from_slice(&text)
                .map_err(|error| ServerError::Storage(error.to_string()))?;
            return if answer.done {
                Ok(answer.message)
            } else {
                Err(ServerError::Config(answer.message))
            };
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(ServerError::Storage(format!(
        "no answer: the order waits in {} and is carried out when the service starts",
        path.display()
    )))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The command line and the running service meet in the data directory.
    #[test]
    fn an_order_is_carried_out_once_answered_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = crate::Config::for_tests();
        config.data_dir = dir.path().to_path_buf();
        let state = AppState::builder(config).build().unwrap();
        let running = state.clone();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let service = std::thread::spawn(move || {
            while stopped.try_recv().is_err() {
                running.obey_waiting();
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let withdraw = Command::WithdrawCover { what: "9782070360024".to_owned() };
        assert!(give(dir.path(), "1", &withdraw).unwrap().contains("9782070360024"));
        assert!(state.db.view(|db| db.cover_withdrawn("any", "9782070360024")));
        let unknown = Command::Suspend { gift: "g_404".to_owned() };
        assert!(give(dir.path(), "2", &unknown).unwrap_err().to_string().contains("no such gift"));
        // Something that is not an order is refused, not repeated.
        std::fs::write(dir.path().join(DIR).join("3.json"), "rm -rf /").unwrap();
        while dir.path().join(DIR).join("3.json").exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        stop.send(()).unwrap();
        service.join().unwrap();
        let left: Vec<_> = std::fs::read_dir(dir.path().join(DIR)).unwrap().collect();
        assert_eq!(left.len(), 1, "the answer nobody asked for");
    }
}
