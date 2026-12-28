//! Remembering the nonces of verified messages, so that each is accepted once.

use std::collections::HashMap;
use std::sync::Mutex;

/// A bounded, in-memory set of used nonces with an expiry each.
///
/// Only nonces of messages whose signature was already verified are recorded, so a
/// stranger cannot fill it; if it is full all the same, new messages are refused rather
/// than accepted unchecked. A restart forgets it: a message captured in the last seconds
/// before a restart could then be used once more, within its validity.
#[derive(Debug)]
pub struct NonceCache {
    capacity: usize,
    used: Mutex<HashMap<String, i64>>,
}

impl Default for NonceCache {
    fn default() -> Self {
        Self::new(100_000)
    }
}

impl NonceCache {
    /// A cache of at most `capacity` live nonces.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self { capacity, used: Mutex::new(HashMap::new()) }
    }

    /// Whether `key` is recorded at `now`. Records nothing.
    #[must_use]
    pub fn contains(&self, key: &str, now: i64) -> bool {
        let used = self.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        used.get(key).is_some_and(|expiry| *expiry > now)
    }

    /// Whether no other nonce can be recorded at `now`: the reason of a refusal that is not
    /// a replay.
    #[must_use]
    pub fn is_full(&self, now: i64) -> bool {
        let used = self.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        used.len() >= self.capacity
            && used.values().filter(|expiry| **expiry > now).count() >= self.capacity
    }

    /// Records `key` until `until`. `false` when it was already recorded (a replay) or
    /// when the cache is full.
    pub fn use_once(&self, key: &str, now: i64, until: i64) -> bool {
        let mut used = self.used.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if used.len() >= self.capacity || used.len().is_multiple_of(256) {
            used.retain(|_, expiry| *expiry > now);
        }
        if used.get(key).is_some_and(|expiry| *expiry > now) || used.len() >= self.capacity {
            return false;
        }
        used.insert(key.to_owned(), until);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nonce_is_accepted_once_until_it_expires() {
        let cache = NonceCache::new(2);
        assert!(!cache.contains("a", 0));
        assert!(cache.use_once("a", 0, 10) && cache.contains("a", 9) && !cache.contains("a", 10));
        assert!(!cache.use_once("a", 9, 20));
        assert!(cache.use_once("a", 10, 20), "expired");
        assert!(cache.use_once("b", 10, 20) && !cache.use_once("c", 10, 20), "full: refused");
        assert!(cache.is_full(10) && !cache.is_full(20));
        assert!(cache.use_once("c", 20, 30), "room again");
    }
}
