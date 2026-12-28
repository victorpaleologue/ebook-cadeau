//! Throttling of code guesses (`docs/api.md` §2 and §6).
//!
//! A gift code has no user name: a guess is a guess against **every** live code, so
//! per-code lockout is useless (`docs/research/notes/ereader-ux.ux.md` §3.2). Two budgets
//! apply to *unknown* codes (well-formed but not issued — typos caught by the check
//! symbol never count), each over a sliding ten-minute window:
//!
//! * **per client** (`EBC_RATE_UNKNOWN_PER_10MIN`, default 10): once a client has used its
//!   attempts, every code it submits is answered `429` **without being looked up** until
//!   the oldest attempt leaves the window;
//! * **global** (`EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN`, default 500): once all clients
//!   together have exhausted it, the service is *under attack*: every further wrong guess
//!   is answered `429`, and a client that already guessed wrong inside the window is not
//!   looked up at all. Clients without a recent failure keep working, so a recipient
//!   scanning a valid card is not locked out by somebody else's attack.
//!
//! An IPv6 subscriber may hold thousands of /56 networks: the failures of the enclosing /48
//! and /32 are counted too, with four and sixteen times the budget of one client, so that
//! one allocation can neither guess on nor spend the global budget by itself.
//!
//! State is in memory only: a restart forgets recent failures.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// Length of the sliding window, in seconds.
pub const WINDOW_SECS: i64 = 600;

/// What the limiter says about a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The client may submit a code. `remaining` unknown codes are left in its budget
    /// (`None` when the per-client limit is disabled).
    Allowed {
        /// Attempts left before the client is blocked.
        remaining: Option<u32>,
    },
    /// The client must wait.
    Blocked {
        /// Seconds until a new attempt is accepted (at least 1).
        retry_after_secs: u64,
        /// Whether the global budget, rather than the client's own, is the reason.
        global: bool,
    },
}

impl Verdict {
    /// Whether the verdict is [`Verdict::Blocked`].
    #[must_use]
    pub const fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

#[derive(Debug, Default)]
struct State {
    per_client: HashMap<String, VecDeque<i64>>,
    global: VecDeque<i64>,
    calls_since_sweep: u32,
}

/// Sliding-window failure budgets, per client and global.
#[derive(Debug)]
pub struct RateLimiter {
    per_client_limit: u32,
    global_limit: u32,
    state: Mutex<State>,
}

/// Clients tracked before stale entries are swept on every call.
const SWEEP_EVERY: u32 = 256;

impl RateLimiter {
    /// A limiter with the given budgets; `0` disables a budget.
    #[must_use]
    pub fn new(per_client_limit: u32, global_limit: u32) -> Self {
        Self { per_client_limit, global_limit, state: Mutex::new(State::default()) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // A poisoned lock only means another request panicked while counting; the counters
        // are still usable.
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The keys a client's failures are counted under, with the budget of each: the client
    /// itself, and the /48 and /32 around an IPv6 /56.
    fn scopes(&self, client: &str) -> Vec<(String, u32)> {
        let limit = self.per_client_limit;
        let mut scopes = vec![(client.to_owned(), limit)];
        if let Some(network) = client.strip_suffix("::/56") {
            let mut parts = network.split(':');
            if let (Some(a), Some(b), Some(c)) = (parts.next(), parts.next(), parts.next()) {
                scopes.push((format!("{a}:{b}:{c}::/48"), limit.saturating_mul(4)));
                scopes.push((format!("{a}:{b}::/32"), limit.saturating_mul(16)));
            }
        }
        scopes
    }

    /// Whether `client` may submit a code now. Records nothing.
    #[must_use]
    pub fn check(&self, client: &str, now: i64) -> Verdict {
        let mut state = self.lock();
        self.verdict(&mut state, client, now)
    }

    /// When the global budget is spent: the seconds until it frees up again; `None` while
    /// there is room (or the global budget is disabled). Records nothing.
    ///
    /// Used where *every* client must be refused while the service is under attack, not
    /// only those that already failed: pair codes (6 letters, a far smaller space than
    /// gift codes) and the open creation API.
    #[must_use]
    pub fn global_exhausted(&self, now: i64) -> Option<u64> {
        if self.global_limit == 0 {
            return None;
        }
        let mut state = self.lock();
        prune(&mut state.global, now);
        (state.global.len() >= self.global_limit as usize)
            .then(|| retry_after(state.global.front().copied(), now))
    }

    /// Records one unknown code from `client` and returns the verdict that applies to this
    /// very attempt: [`Verdict::Blocked`] with `global: true` if the global budget was
    /// already exhausted (the wrong guess gets `429`), otherwise [`Verdict::Allowed`] with
    /// the attempts the client has left *after* this one.
    pub fn record_failure(&self, client: &str, now: i64) -> Verdict {
        let mut state = self.lock();
        prune(&mut state.global, now);
        let under_attack =
            self.global_limit > 0 && state.global.len() >= self.global_limit as usize;
        let global_retry = retry_after(state.global.front().copied(), now);

        state.global.push_back(now);
        let global_cap = self.global_limit.max(1) as usize;
        while state.global.len() > global_cap {
            state.global.pop_front();
        }
        let mut remaining = self.per_client_limit;
        for (key, limit) in self.scopes(client) {
            let entry = state.per_client.entry(key).or_default();
            prune(entry, now);
            entry.push_back(now);
            while entry.len() > limit.max(1) as usize {
                entry.pop_front();
            }
            let used = u32::try_from(entry.len()).unwrap_or(u32::MAX);
            remaining = remaining.min(limit.saturating_sub(used));
        }
        self.sweep(&mut state, now);

        if under_attack {
            return Verdict::Blocked { retry_after_secs: global_retry, global: true };
        }
        Verdict::Allowed { remaining: (self.per_client_limit > 0).then_some(remaining) }
    }

    fn verdict(&self, state: &mut State, client: &str, now: i64) -> Verdict {
        prune(&mut state.global, now);
        let under_attack =
            self.global_limit > 0 && state.global.len() >= self.global_limit as usize;
        let global_retry = retry_after(state.global.front().copied(), now);
        let mut remaining = self.per_client_limit;
        let mut failed_before = false;
        for (key, limit) in self.scopes(client) {
            let Some(entry) = state.per_client.get_mut(&key) else { continue };
            prune(entry, now);
            let used = u32::try_from(entry.len()).unwrap_or(u32::MAX);
            failed_before |= used > 0;
            if self.per_client_limit > 0 && used >= limit {
                let retry_after_secs = retry_after(entry.front().copied(), now);
                return Verdict::Blocked { retry_after_secs, global: false };
            }
            remaining = remaining.min(limit.saturating_sub(used));
        }
        if under_attack && failed_before {
            return Verdict::Blocked { retry_after_secs: global_retry, global: true };
        }
        Verdict::Allowed { remaining: (self.per_client_limit > 0).then_some(remaining) }
    }

    /// Drops clients whose failures have all left the window, every few calls.
    fn sweep(&self, state: &mut State, now: i64) {
        state.calls_since_sweep += 1;
        if state.calls_since_sweep < SWEEP_EVERY {
            return;
        }
        state.calls_since_sweep = 0;
        state.per_client.retain(|_, entry| {
            prune(entry, now);
            !entry.is_empty()
        });
    }

    /// Number of clients currently tracked (for tests and metrics).
    #[must_use]
    pub fn tracked_clients(&self) -> usize {
        self.lock().per_client.len()
    }
}

/// At most so many actions per key in a fixed window, for things that are allowed but not
/// without end. In memory only.
#[derive(Debug, Default)]
pub struct Pace(Mutex<HashMap<String, (i64, u32)>>);

/// Keys kept before the ended windows are swept.
const PACE_SWEEP: usize = 4_096;

impl Pace {
    /// Counts one action of `key`. `Err` with the seconds to wait when `limit` actions were
    /// counted within the window of `window_secs` that began with the first; that one is not
    /// counted.
    ///
    /// # Errors
    /// The seconds until the window ends (at least 1).
    pub fn admit(&self, key: &str, limit: u32, window_secs: i64, now: i64) -> Result<(), u64> {
        let mut windows = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if windows.len() >= PACE_SWEEP {
            windows.retain(|_, (until, _)| *until > now);
        }
        let window = windows.entry(key.to_owned()).or_insert((now + window_secs, 0));
        // Over, or from a time that a clock put right has made absurd.
        if window.0 <= now || window.0 > now + window_secs {
            *window = (now + window_secs, 0);
        }
        if window.1 >= limit {
            return Err(u64::try_from(window.0 - now).unwrap_or(1).max(1));
        }
        window.1 += 1;
        Ok(())
    }
}

/// Removes timestamps that have left the window (or lie in the future after a clock jump).
fn prune(entries: &mut VecDeque<i64>, now: i64) {
    while entries.front().is_some_and(|t| now - *t >= WINDOW_SECS) {
        entries.pop_front();
    }
    entries.retain(|t| *t <= now);
}

/// Seconds until the entry at `oldest` leaves the window.
fn retry_after(oldest: Option<i64>, now: i64) -> u64 {
    let wait = oldest.map_or(1, |t| t + WINDOW_SECS - now);
    u64::try_from(wait.clamp(1, WINDOW_SECS)).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_800_000_000;

    #[test]
    fn a_client_is_blocked_after_its_budget_and_recovers_when_the_window_slides() {
        let limiter = RateLimiter::new(3, 0);
        assert_eq!(limiter.check("a", T0), Verdict::Allowed { remaining: Some(3) });
        assert_eq!(limiter.record_failure("a", T0), Verdict::Allowed { remaining: Some(2) });
        assert_eq!(limiter.record_failure("a", T0 + 10), Verdict::Allowed { remaining: Some(1) });
        assert_eq!(limiter.check("a", T0 + 11), Verdict::Allowed { remaining: Some(1) });
        assert_eq!(limiter.record_failure("a", T0 + 20), Verdict::Allowed { remaining: Some(0) });
        // Blocked until the first failure (T0) leaves the ten-minute window.
        assert_eq!(
            limiter.check("a", T0 + 21),
            Verdict::Blocked { retry_after_secs: 579, global: false }
        );
        assert_eq!(
            limiter.check("a", T0 + 599),
            Verdict::Blocked { retry_after_secs: 1, global: false }
        );
        assert_eq!(limiter.check("a", T0 + 600), Verdict::Allowed { remaining: Some(1) });
        assert_eq!(limiter.check("a", T0 + 620), Verdict::Allowed { remaining: Some(3) });
        // Other clients are unaffected throughout.
        assert_eq!(limiter.check("b", T0 + 21), Verdict::Allowed { remaining: Some(3) });
    }

    #[test]
    fn a_pace_admits_so_many_per_window_and_key() {
        let pace = Pace::default();
        for _ in 0..3 {
            assert_eq!(pace.admit("a", 3, 60, T0), Ok(()));
        }
        assert_eq!(pace.admit("a", 3, 60, T0 + 10), Err(50));
        assert_eq!(pace.admit("b", 3, 60, T0 + 10), Ok(()));
        assert_eq!(pace.admit("a", 3, 60, T0 + 60), Ok(()));
        // A clock set back does not close the door for longer than a window.
        assert_eq!(pace.admit("a", 1, 60, T0 - 86_400), Ok(()));
    }

    #[test]
    fn checking_never_consumes_the_budget() {
        let limiter = RateLimiter::new(2, 5);
        for _ in 0..100 {
            assert_eq!(limiter.check("a", T0), Verdict::Allowed { remaining: Some(2) });
        }
        assert_eq!(limiter.tracked_clients(), 0);
    }

    #[test]
    fn the_global_budget_turns_wrong_guesses_into_429_for_everyone() {
        let limiter = RateLimiter::new(10, 4);
        for i in 0..4 {
            let verdict = limiter.record_failure(&format!("bot-{i}"), T0 + i);
            assert_eq!(verdict, Verdict::Allowed { remaining: Some(9) });
        }
        // The budget is spent: a fresh client may still present a code (it could be a
        // valid one)…
        assert_eq!(limiter.check("fresh", T0 + 5), Verdict::Allowed { remaining: Some(10) });
        // …but a wrong guess from anybody now gets 429,
        assert_eq!(
            limiter.record_failure("fresh", T0 + 5),
            Verdict::Blocked { retry_after_secs: 595, global: true }
        );
        // and a client that already guessed wrong is not even looked up.
        assert_eq!(
            limiter.check("bot-0", T0 + 6),
            Verdict::Blocked { retry_after_secs: 595, global: true }
        );
        assert!(limiter.check("fresh", T0 + 6).is_blocked());
        // The strict check refuses everybody, even a client that never failed.
        assert_eq!(limiter.global_exhausted(T0 + 6), Some(595));
        assert_eq!(limiter.check("never-seen", T0 + 6), Verdict::Allowed { remaining: Some(10) });
        // Sustained guessing keeps the service in that state…
        assert!(limiter.record_failure("bot-9", T0 + 300).is_blocked());
        // …and it recovers once the window has slid past the burst.
        assert_eq!(limiter.check("bot-0", T0 + 601), Verdict::Allowed { remaining: Some(10) });
        assert_eq!(limiter.global_exhausted(T0 + 901), None);
        assert_eq!(RateLimiter::new(1, 0).global_exhausted(T0), None);
        assert_eq!(
            limiter.record_failure("late", T0 + 901),
            Verdict::Allowed { remaining: Some(9) }
        );
    }

    #[test]
    fn zero_disables_a_budget() {
        let limiter = RateLimiter::new(0, 0);
        for i in 0..1_000 {
            assert_eq!(
                limiter.record_failure("a", T0 + i % 7),
                Verdict::Allowed { remaining: None }
            );
        }
        assert_eq!(limiter.check("a", T0 + 8), Verdict::Allowed { remaining: None });

        let global_only = RateLimiter::new(0, 2);
        assert!(!global_only.record_failure("a", T0).is_blocked());
        assert!(!global_only.record_failure("a", T0).is_blocked());
        assert!(global_only.record_failure("a", T0).is_blocked());
    }

    #[test]
    fn memory_stays_bounded_under_a_flood() {
        let limiter = RateLimiter::new(5, 50);
        for i in 0..20_000i64 {
            let _ = limiter.record_failure(&format!("10.0.{}.{}", i / 250, i % 250), T0 + i / 100);
        }
        {
            let state = limiter.lock();
            assert!(state.global.len() <= 50);
            assert!(state.per_client.values().all(|entry| entry.len() <= 5));
        }
        // Long after the flood a single call sweeps (almost) everything away.
        for i in 0..i64::from(SWEEP_EVERY) {
            let _ = limiter.record_failure("one-client", T0 + 10_000 + i);
        }
        assert!(limiter.tracked_clients() <= 2, "{}", limiter.tracked_clients());
    }

    #[test]
    fn a_clock_jumping_backwards_does_not_lock_clients_out_forever() {
        let limiter = RateLimiter::new(2, 0);
        let _ = limiter.record_failure("a", T0 + 5_000);
        let _ = limiter.record_failure("a", T0 + 5_000);
        assert!(limiter.check("a", T0 + 5_001).is_blocked());
        // The clock is set back: entries from "the future" are dropped.
        assert_eq!(limiter.check("a", T0), Verdict::Allowed { remaining: Some(2) });
    }

    #[test]
    fn one_ipv6_allocation_cannot_spend_the_global_budget() {
        let limiter = RateLimiter::new(10, 500);
        let mut recorded = 0;
        for i in 0..2_000u32 {
            let client = format!("2001:db8:77:{:x}::/56", (i % 256) << 8);
            if !limiter.check(&client, 0).is_blocked() {
                let _ = limiter.record_failure(&client, 0);
                recorded += 1;
            }
        }
        assert_eq!(recorded, 40, "four times one client");
        assert!(limiter.global_exhausted(0).is_none());
        // Its /32 neighbours have their own /48, up to sixteen times one client.
        for i in 0..2_000u32 {
            let client = format!("2001:db8:{:x}:0::/56", i);
            if !limiter.check(&client, 0).is_blocked() {
                let _ = limiter.record_failure(&client, 0);
                recorded += 1;
            }
        }
        assert_eq!(recorded, 160);
        assert!(!limiter.check("2001:db9:1:0::/56", 0).is_blocked(), "others are not concerned");
        assert!(!limiter.check("203.0.113.0/24", 0).is_blocked());
    }
}
