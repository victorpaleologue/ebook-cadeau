//! Signed webhooks to partners (`docs/api.md` §4.4).
//!
//! An event is written to the outbox (so it survives a restart), then delivered by a
//! background task: `POST {webhook_url}` with the JSON event, signed like a partner
//! request (§4.1) with a fresh timestamp and nonce on every attempt. Anything but a `2xx` answer is
//! retried with exponential backoff ([`WebhookPolicy`](crate::config::WebhookPolicy));
//! after the last attempt the event is dropped and logged. Events may arrive more than
//! once and out of order: receivers must be idempotent (each event carries an `id`).

use std::time::Duration;

use ebc_partner::{Purpose, Request, Signer};

use crate::codes;
use crate::state::AppState;
use crate::store::{GiftRecord, WebhookRecord};

impl AppState {
    /// Queues `event` (`gift.redeemed`, `gift.downloaded`, `gift.cancelled`) for the
    /// partner of `gift`, if it has one with a webhook URL. Never fails the request that
    /// caused the event.
    pub(crate) fn emit(&self, gift: &GiftRecord, event: &'static str) {
        let Some(partner) = self.partner_of(gift) else { return };
        if partner.webhook_url.is_none() {
            return;
        }
        let Ok(token) = codes::random_hex(self.entropy.as_ref(), 12) else { return };
        let id = format!("evt_{token}");
        let now = self.now();
        let body = serde_json::json!({
            "id": id,
            "event": event,
            "gift_id": gift.id,
            "order_ref": gift.order_ref,
            "at": now,
        })
        .to_string();
        let record = WebhookRecord { partner: partner.id.clone(), body, created_at: now };
        let limit = partner.policy.pending_webhooks as usize;
        let queued = self.db.update(|db| {
            let waiting = db.webhooks.values().filter(|w| w.partner == partner.id).count();
            (waiting < limit).then(|| db.webhooks.insert(id.clone(), record))
        });
        match queued {
            Ok(Some(_)) => {}
            Ok(None) => {
                tracing::warn!(partner = %partner.id, "webhook dropped: too many are waiting");
                return;
            }
            Err(error) => {
                tracing::error!(%error, "could not queue a webhook");
                return;
            }
        }
        self.spawn_delivery(id);
    }

    /// Starts delivering every event left in the outbox (call once at start-up).
    pub fn resume_webhooks(&self) {
        for id in self.db.view(|db| db.webhooks.keys().cloned().collect::<Vec<_>>()) {
            self.spawn_delivery(id);
        }
    }

    /// Number of events waiting for delivery (for tests and metrics).
    #[must_use]
    pub fn pending_webhooks(&self) -> usize {
        self.db.view(|db| db.webhooks.len())
    }

    fn spawn_delivery(&self, id: String) {
        // Outside a runtime (synchronous unit tests) the event stays in the outbox.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(deliver(self.clone(), id));
        }
    }

    fn forget_webhook(&self, id: &str) {
        if let Err(error) = self.db.update(|db| db.webhooks.remove(id)) {
            tracing::error!(%error, "could not update the webhook outbox");
        }
    }
}

/// Delivers one event, retrying with backoff.
async fn deliver(state: AppState, id: String) {
    let policy = state.config.webhook;
    for attempt in 1..=policy.max_attempts.max(1) {
        let Some(record) = state.db.view(|db| db.webhooks.get(&id).cloned()) else { return };
        let target = state
            .config
            .partner(&record.partner)
            .and_then(|p| Some((p, reqwest::Url::parse(p.webhook_url.as_deref()?).ok()?)));
        let Some((partner, url)) = target else {
            // The partner or its webhook was removed from the configuration.
            state.forget_webhook(&id);
            return;
        };
        let target = Request::target_of(&url);
        let mut nonce = [0u8; 16];
        if state.entropy.fill(&mut nonce).is_err() {
            return;
        }
        let body = record.body.as_bytes();
        let request =
            Request::new(Purpose::Webhook, &partner.id, &target, "POST", body, state.now(), &nonce);
        let outcome = match (
            Signer::Shared(partner.keys.current().clone()).sign(&request),
            state.outbound.request(reqwest::Method::POST, url.as_str()),
        ) {
            (Ok(headers), Ok(mut post)) => {
                for (name, value) in headers.pairs() {
                    post = post.header(name, value);
                }
                post.timeout(Duration::from_millis(policy.timeout_ms.max(1)))
                    .header("Content-Type", "application/json")
                    .body(record.body.clone())
                    .send()
                    .await
                    .map_err(|error| crate::outbound::OutboundError::from(error).to_string())
            }
            (Err(error), _) => Err(error.to_string()),
            (_, Err(error)) => Err(error.to_string()),
        };
        match outcome {
            Ok(response) if response.status().is_success() => {
                state.forget_webhook(&id);
                return;
            }
            Ok(response) => {
                tracing::warn!(event = %id, attempt, status = %response.status(), "webhook refused");
            }
            Err(error) => {
                tracing::warn!(event = %id, attempt, %error, "webhook not delivered");
            }
        }
        if attempt < policy.max_attempts {
            tokio::time::sleep(policy.delay_after(attempt)).await;
        }
    }
    tracing::error!(event = %id, "webhook given up after the last attempt");
    state.forget_webhook(&id);
}
