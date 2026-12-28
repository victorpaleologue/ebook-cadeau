//! Shared state of the service: configuration, storage, clock, random source, rate
//! limiters, outbound clients and the card renderer.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::body::Bytes;
use ebc_partner::NonceCache;

use crate::blocklist;
use crate::card::CardRenderer;
use crate::clock::{Clock, Entropy, OsEntropy, SystemClock};
use crate::config::Config;
use crate::error::ServerError;
use crate::outbound::Outbound;
use crate::rate::{Pace, RateLimiter};
use crate::sends::SendLimits;
use crate::store::{Database, MemoryStore, Store};

/// What every request handler shares. Cheap to clone.
#[derive(Clone)]
pub struct AppState(Arc<Inner>);

/// The fields behind an [`AppState`].
pub struct Inner {
    /// Configuration.
    pub config: Config,
    /// The data set and the stored files.
    pub db: Database,
    /// Time source.
    pub clock: Arc<dyn Clock>,
    /// Random source.
    pub entropy: Arc<dyn Entropy>,
    /// Budgets for unknown gift codes and pair codes (per client and global).
    pub code_limiter: RateLimiter,
    /// Budget for failed partner authentications (per client network).
    pub partner_limiter: RateLimiter,
    /// Failed claims per gift: beyond, the partner is not asked again for a while.
    pub(crate) claim_failures: RateLimiter,
    /// Unknown codes looked up per partner.
    pub(crate) lookup_limiter: RateLimiter,
    /// Things that are allowed, but not without end: signed requests per partner, presses
    /// of a gift's buttons, notices, letters.
    pub(crate) pace: Pace,
    /// Limits of send-to-device.
    pub(crate) sends: SendLimits,
    /// Nonces of partners' `GET` and `HEAD` requests (those of `POST` and `PUT` are in the
    /// database), by partner: one cannot fill the store of the others.
    pub(crate) nonces: HashMap<String, NonceCache>,
    /// The operator's list of blocked ISBNs, as last read.
    pub(crate) blocklist: RwLock<Vec<blocklist::Rule>>,
    /// Consecutive failures of each partner's endpoint, and when the last one was.
    pub(crate) partner_failures: Mutex<HashMap<String, (u32, i64)>>,
    /// Claims being made right now: per gift, how many and the highest number given.
    pub(crate) pending_claims: Mutex<HashMap<String, (u32, u32)>>,
    /// Licences held for the sessions that fetched them, by session key, with their expiry.
    pub(crate) licences: Mutex<HashMap<String, (Bytes, i64)>>,
    /// The last press of `redeem` of each account gift that was counted: `(code hash, when)`.
    pub(crate) recent_redirects: Mutex<HashMap<String, (String, i64)>>,
    /// The pair code made last for each gift, so that a second press shows it again. In
    /// memory only: the database has its hash.
    pub(crate) recent_pairs: Mutex<HashMap<String, (ebc_model::PairCode, i64, i64)>>,
    /// Whether an unreadable forwarded address was already reported.
    pub(crate) address_warned: AtomicBool,
    /// Whether the missing `EBC_TRUST_PROXY` was already reported.
    pub(crate) proxy_warned: AtomicBool,
    /// Outbound HTTP (webhooks, licences, partner files, print provider).
    pub outbound: Outbound,
    /// Renders `card.pdf` for partners.
    pub card_renderer: Arc<dyn CardRenderer>,
    /// Idempotency keys of requests being processed right now.
    pub(crate) in_flight: Mutex<HashSet<String>>,
    /// Bytes of large request bodies all requests together may hold in memory
    /// (`EBC_MAX_INFLIGHT_BODY_MB`), one permit per byte. Only requests whose signature was
    /// verified take any.
    pub(crate) body_budget: Arc<tokio::sync::Semaphore>,
    /// The share of it one partner may take, by partner: half, so that there is room for
    /// the others.
    pub(crate) partner_bodies: HashMap<String, Arc<tokio::sync::Semaphore>>,
    /// Download links obtained from partners, by session key, reused until shortly
    /// before they expire. In memory only: a restart asks the partner again.
    pub(crate) partner_links: Mutex<HashMap<String, crate::service::CachedLink>>,
}

impl std::ops::Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState").field("config", &self.config).finish_non_exhaustive()
    }
}

/// Builds an [`AppState`]; everything but the configuration has a default.
pub struct AppStateBuilder {
    config: Config,
    store: Option<Arc<dyn Store>>,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    card_renderer: Arc<dyn CardRenderer>,
}

impl AppStateBuilder {
    /// Where data is persisted (default: [`MemoryStore`]).
    #[must_use]
    pub fn store(mut self, store: Arc<dyn Store>) -> Self {
        self.store = Some(store);
        self
    }

    /// The time source (default: the system clock).
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// The random source (default: the operating system's).
    #[must_use]
    pub fn entropy(mut self, entropy: Arc<dyn Entropy>) -> Self {
        self.entropy = entropy;
        self
    }

    /// The card renderer (default: [`crate::card::default_renderer`] — the card composer
    /// with the cargo feature `card`, `501` without it).
    #[must_use]
    pub fn card_renderer(mut self, renderer: Arc<dyn CardRenderer>) -> Self {
        self.card_renderer = renderer;
        self
    }

    /// Loads the data set and builds the outbound clients.
    ///
    /// # Errors
    /// [`ServerError::Storage`] when the store cannot be read, [`ServerError::Client`]
    /// when the HTTP client cannot be built.
    pub fn build(self) -> Result<AppState, ServerError> {
        let store = self.store.unwrap_or_else(|| Arc::new(MemoryStore::new()));
        let db = Database::open(store).map_err(|e| ServerError::Storage(e.to_string()))?;
        let timeout = Duration::from_millis(self.config.outbound_timeout_ms.max(1));
        let outbound = Outbound::new(self.config.dev_mode, timeout)?;
        let rules = match &self.config.blocklist {
            Some(path) => blocklist::load(path).map_err(ServerError::Config)?,
            None => Vec::new(),
        };
        let mut send_key = [0u8; 32];
        self.entropy.fill(&mut send_key).map_err(|e| ServerError::Config(e.to_string()))?;
        Ok(AppState(Arc::new(Inner {
            code_limiter: RateLimiter::new(
                self.config.rate_unknown_per_10min,
                self.config.rate_unknown_global_per_10min,
            ),
            partner_limiter: RateLimiter::new(self.config.rate_partner_fail_per_10min, 0),
            claim_failures: RateLimiter::new(self.config.failed_claims_per_10min, 0),
            lookup_limiter: RateLimiter::new(self.config.partner_lookups_per_10min, 0),
            pace: Pace::default(),
            sends: SendLimits::new(send_key, self.config.send_concurrency),
            nonces: self
                .config
                .partners
                .iter()
                .map(|partner| (partner.id.clone(), NonceCache::new(NONCES_PER_PARTNER)))
                .collect(),
            blocklist: RwLock::new(rules),
            partner_failures: Mutex::new(HashMap::new()),
            pending_claims: Mutex::new(HashMap::new()),
            licences: Mutex::new(HashMap::new()),
            recent_redirects: Mutex::new(HashMap::new()),
            recent_pairs: Mutex::new(HashMap::new()),
            address_warned: AtomicBool::new(false),
            proxy_warned: AtomicBool::new(false),
            body_budget: Arc::new(tokio::sync::Semaphore::new(body_budget(&self.config))),
            partner_bodies: self
                .config
                .partners
                .iter()
                .map(|partner| {
                    let share = (body_budget(&self.config) / 2).max(largest_body(&self.config));
                    (partner.id.clone(), Arc::new(tokio::sync::Semaphore::new(share)))
                })
                .collect(),
            config: self.config,
            db,
            clock: self.clock,
            entropy: self.entropy,
            outbound,
            card_renderer: self.card_renderer,
            in_flight: Mutex::new(HashSet::new()),
            partner_links: Mutex::new(HashMap::new()),
        })))
    }
}

/// Nonces of `GET` requests remembered per partner: ten minutes at its request rate
/// ([`PartnerPolicy::requests_per_minute`](crate::PartnerPolicy)), and more.
const NONCES_PER_PARTNER: usize = 20_000;

/// The largest single body the service accepts.
fn largest_body(config: &Config) -> usize {
    config.max_cover_bytes.max(config.max_card_pdf_bytes).max(crate::routes::MAX_JSON_BYTES)
}

/// Permits of the in-flight body budget: the configured bytes, but never less than the
/// largest single body (so that one such request always fits).
fn body_budget(config: &Config) -> usize {
    config
        .max_inflight_body_bytes
        .max(largest_body(config))
        .min(tokio::sync::Semaphore::MAX_PERMITS)
}

impl AppState {
    /// Starts building a state around `config`.
    #[must_use]
    pub fn builder(config: Config) -> AppStateBuilder {
        AppStateBuilder {
            config,
            store: None,
            clock: Arc::new(SystemClock),
            entropy: Arc::new(OsEntropy),
            card_renderer: crate::card::default_renderer(),
        }
    }

    /// A state with the given configuration and store, the system clock and the system
    /// random source.
    ///
    /// # Errors
    /// See [`AppStateBuilder::build`].
    pub fn new(config: Config, store: Arc<dyn Store>) -> Result<Self, ServerError> {
        Self::builder(config).store(store).build()
    }

    /// An in-memory state with [`Config::for_tests`] (public development secret, no
    /// partners, no SMTP): for tests and in-process demos, **never for production**.
    ///
    /// # Panics
    /// Only if the HTTP client cannot be initialised, which does not depend on input.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn for_tests() -> Self {
        Self::builder(Config::for_tests()).build().expect("in-memory state")
    }

    /// One round of maintenance, traffic or not: deletes what has outlived its purpose
    /// ([`Db::purge`](crate::store::Db::purge)), forgets expired links and licences and
    /// reads the operator's blocklist again.
    ///
    /// [`serve`](crate::serve) runs it every minute.
    ///
    /// # Errors
    /// When the data cannot be stored.
    pub fn maintain(&self) -> Result<(), ServerError> {
        let now = self.now();
        let policy = self.config.purge_policy();
        self.partner_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, link| link.expires_at > now);
        self.licences
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, (_, expires_at)| *expires_at > now);
        if let Some(path) = &self.config.blocklist {
            match blocklist::load(path) {
                Ok(rules) => {
                    *self.blocklist.write().unwrap_or_else(std::sync::PoisonError::into_inner) =
                        rules;
                }
                // The rules in force stay in force.
                Err(error) => tracing::error!(%error, "the blocklist was not read again"),
            }
        }
        let storage = |e: crate::store::StoreError| ServerError::Storage(e.to_string());
        self.apply_operator_blocks(now).map_err(storage)?;
        let trusted = self.db.update(|db| db.purge(now, &policy)).map_err(storage)?;
        if trusted {
            self.db.rotate_log(now, self.config.retention_log_secs).map_err(storage)?;
        }
        Ok(())
    }

    /// Notes in the log what changed in the operator's list, and ends the sessions and
    /// pair codes of the gifts that an urgent rule suspends: an address opened before
    /// leads nowhere any more. (A link the partner already gave to a device is the
    /// partner's, and lives as long as it decided.)
    fn apply_operator_blocks(&self, now: i64) -> Result<(), crate::store::StoreError> {
        let mut current = std::collections::BTreeMap::new();
        for rule in self.blocklist.read().unwrap_or_else(std::sync::PoisonError::into_inner).iter()
        {
            *current.entry(rule.prefix.clone()).or_insert(false) |= rule.urgent;
        }
        let ended = self.db.view(|db| {
            let mut open: std::collections::BTreeSet<String> =
                db.sessions.values().map(|s| s.gift_id.clone()).collect();
            open.extend(db.pairs.values().map(|p| p.gift_id.clone()));
            open.retain(|id| db.gifts.get(id).is_some_and(|gift| self.suspended_in(db, gift)));
            open
        });
        if ended.is_empty() && self.db.view(|db| db.operator_blocks == current) {
            return Ok(());
        }
        self.db.update(|db| {
            for id in &ended {
                db.end_sessions(id);
            }
            let event = |name: &str, prefix: &str, urgent: bool| crate::audit::AuditEvent {
                isbn: Some(prefix.to_owned()),
                detail: urgent.then(|| "urgent".to_owned()),
                ..crate::audit::AuditEvent::new(name, now)
            };
            let before = std::mem::replace(&mut db.operator_blocks, current.clone());
            for (prefix, urgent) in before.iter().filter(|(p, _)| !current.contains_key(*p)) {
                db.log(event("operator.block_removed", prefix, *urgent));
            }
            for (prefix, urgent) in current.iter().filter(|(p, u)| before.get(*p) != Some(u)) {
                db.log(event("operator.block_added", prefix, *urgent));
            }
        })?;
        for id in &ended {
            self.forget_links(id);
        }
        Ok(())
    }

    /// What must hold before the service starts for real: every live gift was issued under
    /// a code secret that is configured, and the data is not older than a day.
    ///
    /// # Errors
    /// [`ServerError::Config`] with what to do about it.
    pub fn check_before_serving(&self) -> Result<(), ServerError> {
        let now = self.now();
        let (orphans, on_previous, last_seen) = self.db.view(|db| {
            let live = db.gifts.values().filter(|g| !g.status_at(now).is_gone());
            let (mut orphans, mut previous) = (0u32, 0u32);
            let current = self.config.code_keys.current().key_id();
            for gift in live {
                if self.config.code_keys.find(&gift.code_key_id).is_none() {
                    orphans += 1;
                } else if gift.code_key_id != current {
                    previous += 1;
                }
            }
            (orphans, previous, db.last_seen_at)
        });
        if orphans > 0 {
            return Err(ServerError::Config(format!(
                "{orphans} live gifts were issued under a code secret that is neither \
                 EBC_CODE_SECRET nor EBC_CODE_SECRET_PREVIOUS: their cards would be dead; \
                 configure that secret"
            )));
        }
        if on_previous > 0 {
            tracing::info!(gifts = on_previous, "live gifts still need EBC_CODE_SECRET_PREVIOUS");
        }
        let gap = now.saturating_sub(last_seen);
        if last_seen != 0 && gap > 86_400 {
            return Err(ServerError::Storage(format!(
                "the data was last written {} hours ago. If the service was simply stopped, run \
                 `ebc-server accept-gap` and start again. If this is a restored backup, gifts \
                 cancelled since then would work again: put the newest audit.log next to db.json \
                 first (README, \"Backup and restore\")",
                gap / 3_600
            )));
        }
        Ok(())
    }

    /// Declares a long stop normal (`ebc-server accept-gap`): the service may start.
    ///
    /// It says nothing about the clock, which may be wrong: what is deleted by age still
    /// waits seven days, as after any jump.
    ///
    /// # Errors
    /// When the data cannot be stored.
    pub fn accept_gap(&self) -> Result<(), ServerError> {
        let now = self.now();
        self.db
            .update(|db| {
                db.last_seen_at = now;
                db.purge_hold_until = Some(now.saturating_add(crate::store::HOLD_SECS));
                db.log(crate::audit::AuditEvent::new("gap.accepted", now));
            })
            .map_err(|e| ServerError::Storage(e.to_string()))
    }

    /// The current time.
    #[must_use]
    pub fn now(&self) -> i64 {
        self.clock.now_unix()
    }
}
