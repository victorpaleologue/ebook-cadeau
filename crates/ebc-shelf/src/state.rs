//! The shared state of the service: configuration, records, the core client, the mailer,
//! the in-memory download links and the rate limits.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use ebc_partner::{CoreInbox, hex, hmac_sha256};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::clock::{Clock, Entropy, EntropyError, OsEntropy, SystemClock};
use crate::config::Config;
use crate::core::{CoreClient, CoreError};
use crate::mail::{Mailer, MemoryMailer, NoMailer, SmtpMailer};
use crate::store::{Account, Db, DeliveryEvent, MemoryStore, Store, StoreError};

/// A problem that stops the service from starting.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ShelfError {
    /// The configuration is unusable.
    #[error("configuration: {0}")]
    Config(String),
    /// The data directory cannot be used.
    #[error("storage: {0}")]
    Storage(String),
    /// The core client cannot be built.
    #[error("core client: {0}")]
    Core(String),
    /// Listening failed.
    #[error("I/O: {0}")]
    Io(String),
}

impl From<std::io::Error> for ShelfError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// A download link handed to the core (§4.5), kept in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) gift_id: String,
    pub(crate) book_id: String,
    /// The served file: the uploaded one, or this gift's marked copy.
    pub(crate) sha256: String,
    /// Whether the served file is a marked copy, deleted with its last link.
    pub(crate) marked: bool,
    pub(crate) claim: u32,
    pub(crate) file_name: String,
    pub(crate) media_type: &'static str,
    pub(crate) expires_at: i64,
    /// Requests answered so far.
    pub(crate) requests: u32,
    /// Client networks already written in the delivery log for this link.
    pub(crate) seen: Vec<String>,
}

/// Networks written in the delivery log for one link, which lives five minutes. One passed
/// around in public has more; the log then holds enough to see it.
const LOGGED_NETWORKS: usize = 1_000;

/// Fixed-window counters keyed by client, address or account.
#[derive(Debug, Default)]
pub(crate) struct Counters {
    map: Mutex<HashMap<String, (i64, u32)>>,
}

impl Counters {
    fn map(&self) -> MutexGuard<'_, HashMap<String, (i64, u32)>> {
        self.map.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Counts one more event for `key` and says whether it is within `limit` per
    /// `window` seconds (`0` = unlimited). Returns the seconds to wait when it is not.
    pub(crate) fn hit(&self, key: &str, limit: u32, window: i64, now: i64) -> Result<(), i64> {
        if limit == 0 {
            return Ok(());
        }
        let mut map = self.map();
        if map.len() > 100_000 {
            map.retain(|_, (start, _)| now - *start < window);
        }
        let entry = map.entry(key.to_owned()).or_insert((now, 0));
        if now - entry.0 >= window {
            *entry = (now, 0);
        }
        if entry.1 >= limit {
            return Err((entry.0 + window - now).max(1));
        }
        entry.1 += 1;
        Ok(())
    }
}

/// Things being worked on, so that two tasks do not send the same mail or tell the core
/// the same thing twice.
#[derive(Debug, Default)]
pub(crate) struct Busy(Mutex<HashSet<String>>);

/// Releases its key when dropped, also when the task is cancelled.
pub(crate) struct BusyGuard<'a>(&'a Busy, String);

impl Busy {
    fn set(&self) -> MutexGuard<'_, HashSet<String>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Takes `key`, unless somebody else has it.
    pub(crate) fn take(&self, key: &str) -> Option<BusyGuard<'_>> {
        self.set().insert(key.to_owned()).then(|| BusyGuard(self, key.to_owned()))
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.set().remove(&self.1);
    }
}

/// Uploads one account may have waiting or running.
const UPLOADS_IN_LINE: u32 = 8;

/// One upload at a time per account, the others in line.
#[derive(Debug, Default)]
pub(crate) struct UploadLine(Mutex<HashMap<String, (Arc<Semaphore>, u32)>>);

/// A place in the line; leaves it when dropped.
pub(crate) struct UploadPlace<'a> {
    line: &'a UploadLine,
    account: String,
    permit: Option<OwnedSemaphorePermit>,
}

impl UploadLine {
    fn map(&self) -> MutexGuard<'_, HashMap<String, (Arc<Semaphore>, u32)>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Waits for the account's turn; `None` when too many are waiting already.
    pub(crate) async fn enter(&self, account: &str) -> Option<UploadPlace<'_>> {
        let turn = {
            let mut map = self.map();
            let entry =
                map.entry(account.to_owned()).or_insert_with(|| (Arc::new(Semaphore::new(1)), 0));
            if entry.1 >= UPLOADS_IN_LINE {
                return None;
            }
            entry.1 += 1;
            Arc::clone(&entry.0)
        };
        let mut place = UploadPlace { line: self, account: account.to_owned(), permit: None };
        place.permit = Some(turn.acquire_owned().await.ok()?);
        Some(place)
    }
}

impl Drop for UploadPlace<'_> {
    fn drop(&mut self) {
        self.permit = None;
        let mut map = self.line.map();
        if let Some(entry) = map.get_mut(&self.account) {
            entry.1 = entry.1.saturating_sub(1);
            if entry.1 == 0 {
                map.remove(&self.account);
            }
        }
    }
}

/// Everything a request needs.
pub struct Inner {
    /// The configuration.
    pub config: Config,
    pub(crate) store: Arc<dyn Store>,
    db: Mutex<Db>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) entropy: Arc<dyn Entropy>,
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) core: CoreClient,
    /// Checks the core's link requests (signature, window, single use).
    pub(crate) inbox: CoreInbox,
    links: Mutex<HashMap<String, Link>>,
    pub(crate) counters: Counters,
    /// Uploads read and checked at once.
    pub(crate) uploads: Arc<Semaphore>,
    pub(crate) upload_line: UploadLine,
    /// Marked copies made at once.
    pub(crate) marking: Semaphore,
    pub(crate) busy: Busy,
    /// Whether the last write succeeded, and when the disk was last probed.
    storage_ok: AtomicBool,
    probed_at: AtomicI64,
    /// Mails that left but are still in the outbox, because the disk refused the change.
    sent_mails: Mutex<HashSet<String>>,
    /// When the core was last asked which gifts are used up.
    pub(crate) finished_asked_at: AtomicI64,
    /// When the delivery log was last rewritten.
    pub(crate) log_purged_at: AtomicI64,
    /// Whether the operator was warned about an undeclared reverse proxy.
    pub(crate) proxy_warned: AtomicBool,
    /// Whether the operator was warned about an unreadable proxy header.
    pub(crate) address_warned: AtomicBool,
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inner").field("config", &self.config).finish_non_exhaustive()
    }
}

/// The service state (cheap to clone).
#[derive(Debug, Clone)]
pub struct AppState(pub(crate) Arc<Inner>);

impl std::ops::Deref for AppState {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.0
    }
}

/// Builds an [`AppState`].
pub struct AppStateBuilder {
    config: Config,
    store: Option<Arc<dyn Store>>,
    clock: Option<Arc<dyn Clock>>,
    entropy: Option<Arc<dyn Entropy>>,
    mailer: Option<Arc<dyn Mailer>>,
}

impl std::fmt::Debug for AppStateBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppStateBuilder").field("config", &self.config).finish_non_exhaustive()
    }
}

impl AppStateBuilder {
    /// Where records and files live (default: in memory).
    #[must_use]
    pub fn store(mut self, store: Arc<dyn Store>) -> Self {
        self.store = Some(store);
        self
    }

    /// The clock (default: the system clock).
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// The random source (default: the OS).
    #[must_use]
    pub fn entropy(mut self, entropy: Arc<dyn Entropy>) -> Self {
        self.entropy = Some(entropy);
        self
    }

    /// The mailer (default: SMTP to `EBC_SMTP_URL`, or none).
    #[must_use]
    pub fn mailer(mut self, mailer: Arc<dyn Mailer>) -> Self {
        self.mailer = Some(mailer);
        self
    }

    /// Loads the records and builds the state.
    ///
    /// # Errors
    /// [`ShelfError::Config`] when the secret is missing, [`ShelfError::Storage`] when the
    /// records cannot be read, [`ShelfError::Core`] when the HTTP client cannot be built.
    pub fn build(self) -> Result<AppState, ShelfError> {
        let config = self.config;
        config.check().map_err(|e| ShelfError::Config(e.to_string()))?;
        let store = self.store.unwrap_or_else(|| Arc::new(MemoryStore::new()));
        let clock = self.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let entropy: Arc<dyn Entropy> = self.entropy.unwrap_or_else(|| Arc::new(OsEntropy));
        let storage = |e: StoreError| ShelfError::Storage(e.to_string());
        let mut db = store.load().map_err(storage)?;
        prepare(&mut db, store.as_ref(), &config, clock.now_unix()).map_err(storage)?;
        let timeout = Duration::from_millis(config.outbound_timeout_ms.max(1));
        let wrong = |e: crate::config::ConfigError| ShelfError::Config(e.to_string());
        let core = CoreClient::new(
            &config.core_url,
            &config.core_public_url,
            &config.partner_id,
            config.signer().map_err(wrong)?,
            Arc::clone(&entropy),
            timeout,
        )
        .map_err(|e| ShelfError::Core(e.to_string()))?;
        let inbox = CoreInbox::new(
            &config.partner_id,
            &config.public_url,
            config.keyring().map_err(wrong)?,
        )
        .map_err(|e| ShelfError::Config(e.to_string()))?;
        let mailer: Arc<dyn Mailer> = match (self.mailer, &config.smtp_url) {
            (Some(mailer), _) => mailer,
            (None, Some(url)) => Arc::new(SmtpMailer::new(url, &config.mail_from, timeout)),
            (None, None) => Arc::new(NoMailer),
        };
        let uploads = Arc::new(Semaphore::new(
            usize::try_from(config.max_concurrent_uploads.max(1)).unwrap_or(1),
        ));
        Ok(AppState(Arc::new(Inner {
            config,
            store,
            db: Mutex::new(db),
            clock,
            entropy,
            mailer,
            core,
            inbox,
            links: Mutex::new(HashMap::new()),
            counters: Counters::default(),
            uploads,
            upload_line: UploadLine::default(),
            marking: Semaphore::new(2),
            busy: Busy::default(),
            storage_ok: AtomicBool::new(true),
            probed_at: AtomicI64::new(i64::MIN),
            sent_mails: Mutex::new(HashSet::new()),
            finished_asked_at: AtomicI64::new(i64::MIN),
            log_purged_at: AtomicI64::new(i64::MIN),
            proxy_warned: AtomicBool::new(false),
            address_warned: AtomicBool::new(false),
        })))
    }
}

/// Brings loaded records to the present form and the store in line with them: migrates
/// (which scrubs what older versions kept, see [`Db::migrate`]), frees the operator's
/// account from a sanction. **It deletes no file**: one that no record names may belong to
/// records newer than these, when a backup of `db.json` was put in place.
fn prepare(db: &mut Db, store: &dyn Store, config: &Config, now: i64) -> Result<(), StoreError> {
    let old_log = db.version < Db::VERSION && !db.deliveries.is_empty();
    let mut changed = db.migrate(now);
    for account in db.accounts.iter_mut().filter(|a| a.email == config.operator_email) {
        // The operator moderates: were the account closed, nobody could any more.
        if account.status != crate::store::AccountStatus::Active {
            tracing::warn!("the operator's account was suspended or closed; reopened");
            account.status = crate::store::AccountStatus::Active;
            changed = true;
        }
    }
    if old_log {
        store.replace_deliveries(&db.deliveries)?;
    }
    if changed {
        store.save(db)?;
    }
    let orphans = orphans(db, store)?.len();
    if orphans > 0 {
        tracing::error!(
            files = orphans,
            "stored files that no record names: is db.json older than the files? Put the right \
             one back. If this is the right one, `ebc-shelf delete-orphans` removes them \
             (README, \"The data directory\")"
        );
    }
    Ok(())
}

/// The stored files no record names. Copies marked for one gift are not among them: they are
/// made again when asked for, and were deleted with their last link or at the last start.
///
/// # Errors
/// When the store cannot be read.
pub fn orphans(db: &Db, store: &dyn Store) -> Result<Vec<String>, StoreError> {
    let named = |name: &String| db.books.iter().any(|b| b.keeps_file() && b.sha256 == *name);
    Ok(store.blob_names()?.into_iter().filter(|name| !named(name)).collect())
}

/// Why a write failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum WriteError<E> {
    /// The change was refused (nothing was written).
    #[error("refused")]
    Refused(E),
    /// The change could not be persisted (nothing was changed).
    #[error("storage: {0}")]
    Storage(StoreError),
}

impl AppState {
    /// A builder for `config`.
    #[must_use]
    pub fn builder(config: Config) -> AppStateBuilder {
        AppStateBuilder { config, store: None, clock: None, entropy: None, mailer: None }
    }

    /// An in-memory state with the test configuration and an in-memory outbox.
    ///
    /// # Panics
    /// Never with the test configuration (the builder cannot fail on it).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn for_tests() -> (Self, Arc<MemoryMailer>) {
        let mailer = Arc::new(MemoryMailer::new());
        let state = Self::builder(Config::for_tests())
            .mailer(mailer.clone())
            .build()
            .expect("the test configuration is valid");
        (state, mailer)
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> i64 {
        self.clock.now_unix()
    }

    /// `n` random bytes as hex.
    pub(crate) fn random_hex(&self, n: usize) -> Result<String, EntropyError> {
        let mut bytes = vec![0u8; n];
        self.entropy.fill(&mut bytes)?;
        Ok(hex(&bytes))
    }

    /// A new record id: `prefix` + 16 hex digits.
    pub(crate) fn new_id(&self, prefix: &str) -> Result<String, EntropyError> {
        Ok(format!("{prefix}{}", self.random_hex(8)?))
    }

    fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Reads the records.
    pub(crate) fn read<T>(&self, f: impl FnOnce(&Db) -> T) -> T {
        f(&self.db())
    }

    /// A copy of every record (tests and white-box checks).
    #[must_use]
    pub fn snapshot(&self) -> Db {
        self.db().clone()
    }

    /// Changes the records: `f` works on a copy, which is persisted and then replaces the
    /// records; if `f` refuses or the store fails, nothing changes. `f` does not see the
    /// delivery log ([`AppState::append_delivery`], [`AppState::rewrite_deliveries`]).
    pub(crate) fn write<T, E>(
        &self,
        f: impl FnOnce(&mut Db) -> Result<T, E>,
    ) -> Result<T, WriteError<E>> {
        let mut db = self.db();
        let deliveries = std::mem::take(&mut db.deliveries);
        let mut copy = db.clone();
        let result = f(&mut copy).map_err(WriteError::Refused).and_then(|value| {
            let saved = self.store.save(&copy);
            self.storage_ok.store(saved.is_ok(), Ordering::Relaxed);
            saved.map(|()| value).map_err(WriteError::Storage)
        });
        if result.is_ok() {
            *db = copy;
        }
        db.deliveries = deliveries;
        result
    }

    /// Adds a record to the delivery log.
    pub(crate) fn append_delivery(&self, event: DeliveryEvent) -> Result<(), StoreError> {
        let mut db = self.db();
        self.store.append_delivery(&event)?;
        db.deliveries.push(event);
        Ok(())
    }

    /// Changes the delivery log; rewrites it only if `f` says that something changed.
    pub(crate) fn rewrite_deliveries(
        &self,
        f: impl FnOnce(&mut Vec<DeliveryEvent>) -> usize,
    ) -> Result<usize, StoreError> {
        let mut db = self.db();
        let mut copy = db.deliveries.clone();
        let changed = f(&mut copy);
        if changed > 0 {
            self.store.replace_deliveries(&copy)?;
            db.deliveries = copy;
        }
        Ok(changed)
    }

    /// Whether the shelf can store things: the last write succeeded, and a small probe
    /// does (at most one every 30 seconds).
    pub(crate) fn storage_works(&self) -> bool {
        let now = self.now();
        let last = self.probed_at.load(Ordering::Relaxed);
        if now.saturating_sub(last) >= 30 || !self.storage_ok.load(Ordering::Relaxed) {
            self.probed_at.store(now, Ordering::Relaxed);
            let probe = self.store.probe();
            if let Err(error) = &probe {
                tracing::error!(%error, "the data directory cannot be written");
            }
            self.storage_ok.store(probe.is_ok(), Ordering::Relaxed);
        }
        self.storage_ok.load(Ordering::Relaxed)
    }

    /// A keyed value for `purpose` (form tokens, decision links, pseudonyms): each purpose
    /// has its own label.
    pub(crate) fn keyed(&self, purpose: &str, text: &str) -> String {
        hex(&hmac_sha256(self.config.secret.as_bytes(), format!("{purpose}.{text}").as_bytes()))
    }

    /// The pseudonym of a client network.
    pub(crate) fn pseudonym(&self, client_network: &str) -> String {
        self.keyed("client", client_network)[..16].to_owned()
    }

    /// Whether this is the operator's account. Decided by the configuration on every
    /// request, never by the records: a former operator has no rights left.
    pub(crate) fn is_operator(&self, account: &Account) -> bool {
        !account.email.is_empty() && account.email == self.config.operator_email
    }

    pub(crate) fn sent_mails(&self) -> MutexGuard<'_, HashSet<String>> {
        self.sent_mails.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn links(&self) -> MutexGuard<'_, HashMap<String, Link>> {
        self.links.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Drops the links `keep` refuses, with the marked copies no other link uses.
    fn retain_links(&self, keep: impl Fn(&Link) -> bool) {
        let mut copies: Vec<String> = Vec::new();
        self.links().retain(|_, link| {
            let kept = keep(link);
            if !kept && link.marked {
                copies.push(link.sha256.clone());
            }
            kept
        });
        for sha in copies {
            self.delete_blob_if_unused(&sha);
        }
    }

    /// Deletes a stored file unless a book or a link still needs it.
    pub(crate) fn delete_blob_if_unused(&self, sha256: &str) {
        let used = self.links().values().any(|l| l.marked && l.sha256 == sha256)
            || self.read(|db| db.books.iter().any(|b| b.keeps_file() && b.sha256 == sha256));
        if !used && let Err(error) = self.store.delete_blob(sha256) {
            tracing::error!(%error, "cannot delete a stored file");
        }
    }

    /// Records a download link.
    pub(crate) fn add_link(&self, token_hash: String, link: Link) {
        self.links().insert(token_hash, link);
        self.drop_expired_links();
    }

    /// Forgets expired links.
    pub(crate) fn drop_expired_links(&self) {
        let now = self.now();
        self.retain_links(|l| l.expires_at > now);
    }

    /// The live link behind `token_hash`, one request being counted, and whether this
    /// `client` network is new to it.
    pub(crate) fn use_link(
        &self,
        token_hash: &str,
        file_name: &str,
        client: &str,
    ) -> Option<(Link, bool)> {
        let now = self.now();
        let mut links = self.links();
        let link =
            links.get_mut(token_hash).filter(|l| l.expires_at > now && l.file_name == file_name)?;
        link.requests = link.requests.saturating_add(1);
        let new = !link.seen.iter().any(|c| c == client) && link.seen.len() < LOGGED_NETWORKS;
        if new {
            link.seen.push(client.to_owned());
        }
        Some((link.clone(), new))
    }

    /// The marked copy already made for a gift that still has a link.
    pub(crate) fn marked_copy(&self, gift_id: &str) -> Option<String> {
        let now = self.now();
        self.links()
            .values()
            .find(|l| l.marked && l.gift_id == gift_id && l.expires_at > now)
            .map(|l| l.sha256.clone())
    }

    /// Forgets every link to these books (takedown, deletion).
    pub(crate) fn drop_links_of(&self, book_ids: &[String]) {
        self.retain_links(|l| !book_ids.contains(&l.book_id));
    }

    /// Forgets every link of one gift (cancellation).
    pub(crate) fn drop_links_of_gift(&self, gift_id: &str) {
        self.retain_links(|l| l.gift_id != gift_id);
    }

    /// Number of live download links (tests).
    #[must_use]
    pub fn live_links(&self) -> usize {
        let now = self.now();
        self.links().values().filter(|l| l.expires_at > now).count()
    }
}

impl From<CoreError> for ShelfError {
    fn from(error: CoreError) -> Self {
        Self::Core(error.to_string())
    }
}
