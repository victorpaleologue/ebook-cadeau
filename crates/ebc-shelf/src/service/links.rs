//! Download links (`docs/api.md` §4.5): the core asks for one on each claim; the shelf
//! answers with a 128-bit address on its own host that lives a few minutes.

use ebc_epub::FileKind;
use ebc_partner::{LinkRequest, sha256_hex};

use super::locale_of;
use super::upload::mark_copy;
use crate::state::{AppState, Link};
use crate::store::{Book, DeliveryEvent, Gift, Marking};

/// Why a genuine link request is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkRefusal {
    /// Not a gift of this shelf.
    Unknown,
    /// Stopped by a decision that can still be contested.
    Suspended,
    /// Cancelled, or its book is gone.
    Gone,
    /// Storage or randomness.
    Internal,
}

/// The JSON answer of §4.5.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct LinkAnswer {
    pub(crate) download_url: String,
    pub(crate) file_name: String,
    pub(crate) media_type: &'static str,
    pub(crate) size_bytes: u64,
    pub(crate) sha256: String,
    pub(crate) expires_at: i64,
}

impl AppState {
    /// Answers a link request whose signature was verified: the gift must be ours (the
    /// core's id **and** the order reference match), live, and its book deliverable.
    /// Mints a token valid `EBC_SHELF_LINK_TTL_SECS` and counts the claim.
    pub(crate) async fn issue_link(&self, ask: &LinkRequest) -> Result<LinkAnswer, LinkRefusal> {
        let now = self.now();
        let (gift, book) = self
            .read(|db| {
                let gift = db.gifts.iter().find(|g| {
                    g.id == ask.order_ref && g.core_id.as_deref() == Some(ask.gift_id.as_str())
                })?;
                Some((gift.clone(), db.book(&gift.book_id)?.clone()))
            })
            .ok_or(LinkRefusal::Unknown)?;
        if gift.is_cancelled() || !book.keeps_file() {
            return Err(LinkRefusal::Gone);
        }
        if !gift.is_live() || !book.is_deliverable() {
            return Err(LinkRefusal::Suspended);
        }
        let (sha256, marked) = self.file_for(&gift, &book).await?;
        let blob = self
            .store
            .open_blob(&sha256)
            .map_err(|_| LinkRefusal::Internal)?
            .ok_or(LinkRefusal::Gone)?;
        let token = self.random_hex(16).map_err(|_| LinkRefusal::Internal)?;
        let expires_at = now + self.config.link_ttl_secs;
        self.write(|db| {
            let gift = db.gifts.iter_mut().find(|g| g.id == gift.id && g.is_live()).ok_or(())?;
            if ask.claim > gift.last_claim {
                gift.last_claim = ask.claim;
                gift.deliveries = gift.deliveries.saturating_add(1);
            }
            gift.last_delivery_at = Some(now);
            Ok::<(), ()>(())
        })
        .map_err(|_| LinkRefusal::Internal)?;
        self.add_link(
            sha256_hex(token.as_bytes()),
            Link {
                gift_id: gift.id.clone(),
                book_id: book.id.clone(),
                sha256: sha256.clone(),
                marked,
                claim: ask.claim,
                file_name: book.file_name.clone(),
                media_type: book.kind.media_type(),
                expires_at,
                requests: 0,
                seen: Vec::new(),
            },
        );
        let encoded =
            percent_encoding::utf8_percent_encode(&book.file_name, crate::routes::PATH_SEGMENT)
                .to_string();
        Ok(LinkAnswer {
            download_url: format!("{}/f/{token}/{encoded}", self.config.public_url),
            file_name: book.file_name,
            media_type: book.kind.media_type(),
            size_bytes: blob.len(),
            sha256,
            expires_at,
        })
    }

    /// The stored file to deliver for a gift: the uploaded one, or a copy carrying the
    /// gift's identifier when the rights holder asked for it. A file that turns out not to
    /// be markable is delivered unchanged, which the delivery log shows.
    async fn file_for(&self, gift: &Gift, book: &Book) -> Result<(String, bool), LinkRefusal> {
        let original = (book.sha256.clone(), false);
        if book.marking != Marking::On || book.kind != FileKind::Epub {
            return Ok(original);
        }
        // Two at a time: each holds the book twice in memory.
        let _permit = self.marking.acquire().await.map_err(|_| LinkRefusal::Internal)?;
        if let Some(sha) = self.marked_copy(&gift.id)
            && matches!(self.store.open_blob(&sha), Ok(Some(_)))
        {
            return Ok((sha, true));
        }
        let (state, sha256) = (self.clone(), book.sha256.clone());
        let (gift_id, locale) = (gift.id.clone(), locale_of(&gift.locale));
        let made = tokio::task::spawn_blocking(move || {
            let blob = state
                .store
                .open_blob(&sha256)
                .map_err(|_| LinkRefusal::Internal)?
                .ok_or(LinkRefusal::Gone)?;
            let bytes = blob.read().map_err(|_| LinkRefusal::Internal)?;
            match mark_copy(&bytes, &gift_id, locale) {
                Ok(copy) => {
                    let sha = sha256_hex(&copy);
                    state.store.put_copy(&sha, &copy).map_err(|error| {
                        tracing::error!(%error, "cannot store a marked copy");
                        LinkRefusal::Internal
                    })?;
                    Ok(Some(sha))
                }
                Err(error) => {
                    tracing::warn!(gift = %gift_id, %error, "delivered without a mark");
                    Ok(None)
                }
            }
        })
        .await
        .map_err(|_| LinkRefusal::Internal)??;
        Ok(made.map_or(original, |sha| (sha, true)))
    }

    /// Writes one download in the log: one line per link and client network, whatever is
    /// asked for first (`GET`, `HEAD`, part of the file).
    pub(crate) fn record_download(&self, token_hash: &str, link: &Link, client: &str, what: &str) {
        let event = DeliveryEvent {
            at: self.now(),
            gift_id: link.gift_id.clone(),
            client: Some(client.to_owned()),
            link: token_hash.chars().take(8).collect(),
            claim: link.claim,
            method: what.to_owned(),
            marked: link.marked,
        };
        if let Err(error) = self.append_delivery(event) {
            // The reader gets the book all the same; the operator must know.
            tracing::error!(%error, gift = %link.gift_id, "a download could not be logged");
        }
    }
}
