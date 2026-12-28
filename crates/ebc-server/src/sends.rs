//! Limits of send-to-device (Send to Kindle). Every recipient is told to approve the same
//! sender address, so whoever could mail freely through it could push files to anybody's
//! device and get the sender blocked for everyone. Four daily budgets apply together —
//! per device address, per gift, per client network, per partner — under a global one,
//! and few files are held in memory at the same time.
//!
//! The counts live in memory only and device addresses only as HMACs under a key drawn at
//! start-up: nothing about them reaches the disk, and a restart forgets them (the limit
//! per gift is also kept with the gift).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ebc_partner::hmac_sha256;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Files sent for one gift per 24 hours.
pub(crate) const PER_GIFT: usize = 3;
/// Files sent on requests of one client network per 24 hours.
pub(crate) const PER_CLIENT: usize = 20;
const DAY: i64 = 86_400;

/// One sending, as counted.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    id: u64,
    at: i64,
    address: [u8; 32],
    gift: String,
    client: String,
    partner: String,
}

/// Who is sending what where.
pub(crate) struct Sending<'a> {
    pub(crate) address: &'a str,
    pub(crate) gift: &'a str,
    pub(crate) client: &'a str,
    pub(crate) partner: &'a str,
}

/// The configured budgets per 24 hours.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budgets {
    pub(crate) per_address: usize,
    pub(crate) per_partner: usize,
    pub(crate) global: usize,
}

/// Why a sending is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// As many files as allowed are being sent right now.
    Busy,
    /// A daily budget is spent.
    Spent,
}

/// The counts and the places.
#[derive(Debug)]
pub(crate) struct SendLimits {
    key: [u8; 32],
    places: Arc<Semaphore>,
    counted: Mutex<(u64, VecDeque<Entry>)>,
}

/// A counted sending and its place in memory. Dropped without
/// [`delivered`](Self::delivered), it is no longer counted.
#[derive(Debug)]
pub(crate) struct Admission<'a> {
    limits: &'a SendLimits,
    id: u64,
    delivered: bool,
    _place: OwnedSemaphorePermit,
}

impl Admission<'_> {
    /// The mail left: the sending stays counted.
    pub(crate) fn delivered(mut self) {
        self.delivered = true;
    }
}

impl Drop for Admission<'_> {
    fn drop(&mut self) {
        if !self.delivered {
            self.limits.lock().1.retain(|entry| entry.id != self.id);
        }
    }
}

impl SendLimits {
    pub(crate) fn new(key: [u8; 32], places: u32) -> Self {
        Self {
            key,
            places: Arc::new(Semaphore::new(usize::try_from(places.max(1)).unwrap_or(1))),
            counted: Mutex::new((0, VecDeque::new())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (u64, VecDeque<Entry>)> {
        self.counted.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Counts a sending and takes a place, or says why not.
    pub(crate) fn admit(
        &self,
        sending: &Sending<'_>,
        budgets: Budgets,
        now: i64,
    ) -> Result<Admission<'_>, Refusal> {
        let address = hmac_sha256(&self.key, sending.address.to_ascii_lowercase().as_bytes());
        let mut counted = self.lock();
        counted.1.retain(|entry| now.saturating_sub(entry.at) < DAY);
        let count = |same: &dyn Fn(&Entry) -> bool| counted.1.iter().filter(|e| same(e)).count();
        if counted.1.len() >= budgets.global
            || count(&|e| e.address == address) >= budgets.per_address
            || count(&|e| e.gift == sending.gift) >= PER_GIFT
            || count(&|e| e.client == sending.client) >= PER_CLIENT
            || count(&|e| e.partner == sending.partner) >= budgets.per_partner
        {
            return Err(Refusal::Spent);
        }
        let place = Arc::clone(&self.places).try_acquire_owned().map_err(|_| Refusal::Busy)?;
        counted.0 += 1;
        let id = counted.0;
        counted.1.push_back(Entry {
            id,
            at: now,
            address,
            gift: sending.gift.to_owned(),
            client: sending.client.to_owned(),
            partner: sending.partner.to_owned(),
        });
        drop(counted);
        Ok(Admission { limits: self, id, delivered: false, _place: place })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const BUDGETS: Budgets = Budgets { per_address: 2, per_partner: 4, global: 5 };

    fn sending<'a>(
        address: &'a str,
        gift: &'a str,
        client: &'a str,
        partner: &'a str,
    ) -> Sending<'a> {
        Sending { address, gift, client, partner }
    }

    #[test]
    fn each_budget_applies_and_comes_back_after_a_day() {
        let limits = SendLimits::new([1; 32], 10);
        let send = |s: Sending<'_>, now| limits.admit(&s, BUDGETS, now).map(Admission::delivered);
        assert!(send(sending("a@kindle.com", "g1", "c1", "p"), 0).is_ok());
        assert!(send(sending("A@Kindle.com", "g2", "c2", "p"), 0).is_ok());
        assert_eq!(
            send(sending("a@kindle.com", "g3", "c3", "q"), 0),
            Err(Refusal::Spent),
            "address"
        );
        assert!(send(sending("b@kindle.com", "g4", "c4", "p"), 0).is_ok());
        assert!(send(sending("c@kindle.com", "g5", "c5", "p"), 0).is_ok());
        assert_eq!(
            send(sending("d@kindle.com", "g6", "c6", "p"), 0),
            Err(Refusal::Spent),
            "partner"
        );
        assert!(send(sending("d@kindle.com", "g6", "c6", "q"), 0).is_ok());
        assert_eq!(
            send(sending("e@kindle.com", "g7", "c7", "r"), 0),
            Err(Refusal::Spent),
            "global"
        );
        assert!(send(sending("a@kindle.com", "g1", "c1", "p"), DAY).is_ok());
    }

    #[test]
    fn a_failed_sending_is_handed_back_and_places_are_limited() {
        let limits = SendLimits::new([1; 32], 1);
        let one = sending("a@kindle.com", "g", "c", "p");
        let held = limits.admit(&one, BUDGETS, 0).unwrap();
        assert_eq!(limits.admit(&one, BUDGETS, 0).unwrap_err(), Refusal::Busy);
        drop(held);
        for _ in 0..10 {
            assert!(limits.admit(&one, BUDGETS, 0).is_ok(), "never delivered, never counted");
        }
    }
}
