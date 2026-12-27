//! What survives a crash, a full disk, a wrong mount, a restored backup and a wrong clock;
//! and what is deleted in time.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common::*;
use axum::http::{Method, StatusCode};
use ebc_server::store::{Blob, Db};
use ebc_server::{FileStore, MemoryStore, Store, StoreError, audit};
use serde_json::json;

const DAY: i64 = 86_400;

fn text(value: &serde_json::Value, key: &str) -> String {
    value[key].as_str().unwrap().to_owned()
}

fn open(dir: &std::path::Path) -> Arc<dyn Store> {
    Arc::new(FileStore::open(dir).unwrap())
}

#[tokio::test]
async fn a_second_process_on_the_same_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let first = Harness::with_store(open(dir.path()), |_| {});
    let code = text(&first.file_gift(json!({})).await, "code");
    assert!(matches!(FileStore::open(dir.path()), Err(StoreError::Locked(_))));
    drop(first);
    let second = Harness::with_store(open(dir.path()), |_| {});
    assert_eq!(second.get(&format!("/k/{code}")).await.status, StatusCode::OK);
}

#[test]
fn a_damaged_missing_or_foreign_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    // Never initialised: probably the wrong mount.
    assert!(matches!(FileStore::open_existing(dir.path()), Err(StoreError::NotInitialised(_))));
    let store = FileStore::open(dir.path()).unwrap();
    store.save(&Db::default()).unwrap();
    drop(store);
    let store = FileStore::open_existing(dir.path()).unwrap();
    let path = dir.path().join("db.json");
    let bytes = std::fs::read(&path).unwrap();
    for damaged in [&bytes[..bytes.len() / 2], b""] {
        std::fs::write(&path, damaged).unwrap();
        assert!(matches!(store.load(), Err(StoreError::Corrupt(_))));
    }
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(store.load(), Err(StoreError::Missing(_))));
}

#[cfg(unix)]
#[tokio::test]
async fn data_files_are_private_to_the_service() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let config = ebc_server::Config::from_lookup(|name| match name {
        "EBC_DATA_DIR" => Some(data.to_str().unwrap().to_owned()),
        "EBC_DEV_MODE" => Some("1".to_owned()),
        _ => None,
    });
    assert!(config.is_ok());
    let h = Harness::with_store(open(&data), |_| {});
    let id = text(&h.file_gift(json!({})).await, "id");
    let png = [&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], &[0u8; 64][..]].concat();
    h.shelf(Method::PUT, &format!("/api/partner/v1/gifts/{id}/cover"), png).await;
    let mode =
        |path: std::path::PathBuf| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for name in ["db.json", "code-secret", "audit.log", "initialised", "lock"] {
        assert_eq!(mode(data.join(name)), 0o600, "{name}");
    }
    let blob = std::fs::read_dir(data.join("files")).unwrap().next().unwrap().unwrap().path();
    assert_eq!((mode(blob), mode(data.join("files")), mode(data)), (0o600, 0o700, 0o700));
}

/// A disk that can be made to fail.
#[derive(Default)]
struct FailingStore(MemoryStore, AtomicBool);

impl Store for FailingStore {
    fn load(&self) -> Result<Db, StoreError> {
        self.0.load()
    }
    fn save(&self, db: &Db) -> Result<(), StoreError> {
        if self.1.load(Ordering::SeqCst) {
            Err(StoreError::Io("disk full".to_owned()))
        } else {
            self.0.save(db)
        }
    }
    fn append_events(&self, lines: &str) -> Result<(), StoreError> {
        self.0.append_events(lines)
    }
    fn undo_events(&self, length: usize) {
        self.0.undo_events(length);
    }
    fn read_events(&self) -> Result<String, StoreError> {
        self.0.read_events()
    }
    fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
        self.0.put_blob(sha256, bytes)
    }
    fn open_blob(&self, sha256: &str) -> Result<Option<Blob>, StoreError> {
        self.0.open_blob(sha256)
    }
    fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
        self.0.delete_blob(sha256)
    }
}

#[tokio::test]
async fn a_full_disk_changes_nothing_and_shows_in_the_health_check() {
    let store = Arc::new(FailingStore::default());
    let h = Harness::with_store(store.clone(), |_| {});
    let shop = start_shop().await;
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({})).await;
    let code = text(&gift, "code");
    let events = store.read_events().unwrap();
    store.1.store(true, Ordering::SeqCst);

    let body = json!({ "order_ref": "X", "book": { "title": "Le Horla" },
        "delivery": { "type": "partner_file", "format": "epub", "url": shop.url("/ebc/file") } });
    let refused = h.shelf(Method::POST, "/api/partner/v1/gifts", body.to_string()).await;
    assert_eq!(refused.status, StatusCode::SERVICE_UNAVAILABLE, "{}", refused.text());
    assert!(refused.text().contains("storage_unavailable") && refused.has_header("retry-after"));
    let claim = h.post_form(&format!("/k/{code}/download"), &[]).await;
    assert_eq!(claim.status, StatusCode::SERVICE_UNAVAILABLE);
    let (gifts, claims) =
        h.state.db.view(|db| (db.gifts.len(), db.gifts.values().map(|g| g.claims).sum::<u32>()));
    assert_eq!((gifts, claims), (1, 0), "no phantom gift, no phantom claim");
    assert_eq!(store.read_events().unwrap(), events, "no phantom event");
    assert_eq!(h.get("/healthz").await.status, StatusCode::SERVICE_UNAVAILABLE);

    store.1.store(false, Ordering::SeqCst);
    assert_eq!(h.get("/healthz").await.status, StatusCode::OK, "healthy by itself");
    let claim = h.post_form(&format!("/k/{code}/download"), &[]).await;
    assert_eq!(claim.status, StatusCode::SEE_OTHER);
    audit::verify(&store.read_events().unwrap()).unwrap();
}

/// Restoring an older `db.json` next to the current event log brings nothing back to life.
#[tokio::test]
async fn a_restored_backup_revives_no_cancelled_suspended_or_replaced_code() {
    let dir = tempfile::tempdir().unwrap();
    let shop = start_shop().await;
    let h = Harness::with_store(open(dir.path()), |_| {});
    let mut gifts = Vec::new();
    for n in 0..5 {
        let overrides = json!({ "order_ref": format!("O-{n}"), "max_claims": 1 });
        gifts.push(h.file_gift_at(&shop, "/ebc/file", overrides).await);
    }
    let backup = std::fs::read(dir.path().join("db.json")).unwrap();
    let act = |n: usize, action: &str| {
        let path = format!("/api/partner/v1/gifts/{}/{action}", text(&gifts[n], "id"));
        let h = &h;
        async move { h.shelf(Method::POST, &path, "").await }
    };
    let codes: Vec<String> = gifts.iter().map(|g| text(g, "code")).collect();
    assert_eq!(act(0, "cancel").await.status, StatusCode::OK);
    assert_eq!(act(1, "suspend").await.status, StatusCode::OK);
    assert_eq!(act(2, "reissue").await.status, StatusCode::OK);
    h.post_form(&format!("/k/{}/download", codes[3]), &[]).await.location();
    let block = json!({ "isbn_prefix": "97899", "urgent": true });
    h.shelf(Method::POST, "/api/partner/v1/blocks", block.to_string()).await;
    let lost = h.file_gift_at(&shop, "/ebc/file", json!({ "order_ref": "LATER" })).await;
    drop(h);

    std::fs::write(dir.path().join("db.json"), backup).unwrap();
    let restored = Harness::with_store(open(dir.path()), |_| {});
    for (n, expected) in [
        (0, StatusCode::GONE),
        (1, StatusCode::FORBIDDEN),
        (2, StatusCode::GONE),
        (3, StatusCode::GONE),
        (4, StatusCode::SEE_OTHER),
    ] {
        let reply = restored.post_form(&format!("/k/{}/download", codes[n]), &[]).await;
        assert_eq!(reply.status, expected, "gift {n}");
    }
    assert_eq!(restored.state.db.view(|db| db.blocks.len()), 1);
    assert!(restored.state.db.view(|db| db.gifts[&text(&gifts[0], "id")].message.is_none()));
    // What a snapshot cannot give back is not invented: the later gift is unknown, and the
    // partner gives the replaced code a successor.
    let later = restored.get(&format!("/k/{}", text(&lost, "code"))).await;
    assert_eq!(later.status, StatusCode::NOT_FOUND);
    let path = format!("/api/partner/v1/gifts/{}/reissue", text(&gifts[2], "id"));
    let new = restored.shelf(Method::POST, &path, "").await.json();
    assert_eq!(restored.get(&format!("/k/{}", text(&new, "code"))).await.status, StatusCode::OK);
    drop(restored);
    // The log goes on, intact, and a restart finds nothing to do.
    let log = std::fs::read_to_string(dir.path().join("audit.log")).unwrap();
    let lines = audit::verify(&log).unwrap();
    assert!(lines.iter().any(|l| l.event.event == "data.restored"));
    drop(Harness::with_store(open(dir.path()), |_| {}));
    assert_eq!(std::fs::read_to_string(dir.path().join("audit.log")).unwrap(), log);
}

#[tokio::test]
async fn a_changed_event_log_or_one_of_another_service_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |_| {});
    h.file_gift(json!({})).await;
    h.file_gift(json!({ "order_ref": "2" })).await;
    let config = h.state.config.clone();
    drop(h);
    let path = dir.path().join("audit.log");
    let log = std::fs::read_to_string(&path).unwrap();
    let start = || ebc_server::AppState::new(config.clone(), open(dir.path())).map(|_| ());
    let last_line = log.trim_end().rfind('\n').unwrap() + 1;
    for tampered in [
        log.replace("gift.created", "gift.claimed"),
        log[last_line..].to_owned(),
        log[..last_line].to_owned(),
    ] {
        std::fs::write(&path, tampered).unwrap();
        assert!(start().is_err());
    }
    // A torn last line, as a power cut leaves it, is cut off.
    std::fs::write(&path, format!("{log}{{\"seq\":3,\"pr")).unwrap();
    start().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), log);
    // A log put away for inspection: a new one starts, and says so.
    std::fs::remove_file(&path).unwrap();
    start().unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("log.restarted"));
    start().unwrap();
}

/// Restoring db.json *and* its log leaves no trace of what happened since — but the data
/// say when they were last alive.
#[tokio::test]
async fn data_older_than_a_day_need_a_decision_before_they_are_served() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |_| {});
    h.file_gift(json!({})).await;
    h.state.maintain().unwrap();
    h.state.check_before_serving().unwrap();
    h.clock.advance(DAY - 1);
    h.state.check_before_serving().unwrap();
    h.clock.advance(3 * DAY);
    let error = h.state.check_before_serving().unwrap_err().to_string();
    assert!(error.contains("accept-gap") && error.contains("audit.log"), "{error}");
    h.state.accept_gap().unwrap();
    h.state.check_before_serving().unwrap();
}

#[tokio::test]
async fn names_go_in_time_on_a_service_nobody_visits() {
    let h = Harness::new();
    let claimed = h.file_gift(json!({})).await;
    let unclaimed = h.file_gift(json!({ "order_ref": "2" })).await;
    let code = text(&claimed, "code");
    h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let message = |h: &Harness, gift: &serde_json::Value| {
        h.state.db.view(|db| db.gifts[&text(gift, "id")].message.clone())
    };
    h.live(364);
    assert!(message(&h, &claimed).is_some());
    h.live(1);
    assert!(message(&h, &claimed).is_none() && message(&h, &unclaimed).is_some());
    h.live(364);
    assert!(message(&h, &unclaimed).is_some());
    h.live(1);
    assert!(message(&h, &unclaimed).is_none(), "24 months after the creation");
    // Both still work.
    for gift in [&claimed, &unclaimed] {
        assert_eq!(h.get(&format!("/k/{}", text(gift, "code"))).await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_clock_that_jumps_deletes_nothing_and_shows_nothing_it_should_not() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    h.state.maintain().unwrap();
    let stored = |h: &Harness| h.state.db.view(|db| db.gifts[&id].message.clone());

    h.clock.advance(400 * DAY);
    h.state.maintain().unwrap();
    h.file_gift(json!({ "order_ref": "OTHER" })).await;
    assert!(stored(&h).is_some(), "not deleted because of a jump");
    let page = h.get(&format!("/k/{code}")).await.text();
    assert!(!page.contains("Camille") && !page.contains("anniversaire"), "but not shown either");
    // The clock is put right: everything is as before.
    h.clock.set(T0 + 60);
    h.state.maintain().unwrap();
    assert!(h.get(&format!("/k/{code}")).await.text().contains("anniversaire"));
    // A clock that stays there was right after all (the service had been stopped).
    h.clock.advance(400 * DAY);
    h.state.maintain().unwrap();
    h.live(6);
    assert!(stored(&h).is_some());
    h.live(1);
    assert!(stored(&h).is_none());
}

#[tokio::test]
async fn an_uploaded_card_is_deleted_once_ordered_and_after_a_month_anyway() {
    let printer = Receiver::start(|_| {
        (StatusCode::CREATED, br#"{"order_id":"po_1","status":"accepted"}"#.to_vec())
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let url = printer.url("");
    let h = Harness::with_store(open(dir.path()), |c| c.printer_url = Some(url));
    let files = || std::fs::read_dir(dir.path().join("files")).unwrap().count();
    let gift = h.file_gift(json!({})).await;
    let base = format!("/api/partner/v1/gifts/{}", text(&gift, "id"));
    let pdf = "%PDF-1.6\n(Sacha) (Camille)\n%%EOF\n";
    let put = h.shelf(Method::PUT, &format!("{base}/card.pdf"), pdf).await.json();
    assert_eq!(files(), 1);
    let order = json!({ "product": "card-poche", "pdf_sha256": put["sha256"],
        "address": { "name": "Sacha", "line1": "1 rue X", "postal_code": "75001", "city": "Paris" } });
    let placed = h.shelf(Method::POST, &format!("{base}/print-orders"), order.to_string()).await;
    assert_eq!(placed.status, StatusCode::CREATED, "{}", placed.text());
    assert_eq!(files(), 0, "deleted with the order");
    // Uploaded and never ordered.
    h.shelf(Method::PUT, &format!("{base}/card.pdf"), pdf).await;
    h.live(29);
    assert_eq!(files(), 1);
    h.live(1);
    assert_eq!(files(), 0, "deleted after 30 days");
    // A crash between two steps leaves a file nobody knows: deleted at the next start.
    std::fs::write(dir.path().join("files").join("ab".repeat(32)), pdf).unwrap();
    drop(h);
    drop(Harness::with_store(open(dir.path()), |_| {}));
    assert_eq!(files(), 0);
}

#[tokio::test]
async fn the_order_reference_goes_when_the_gift_can_no_longer_be_used() {
    let h = Harness::with(|c| c.retention_order_ref_secs = 60 * DAY);
    let cancelled = h.file_gift(json!({ "order_ref": "CANCELLED" })).await;
    let expiring = h.file_gift(json!({ "order_ref": "EXPIRING", "valid_days": 10 })).await;
    let open = h.file_gift(json!({ "order_ref": "OPEN" })).await;
    let path = format!("/api/partner/v1/gifts/{}/cancel", text(&cancelled, "id"));
    h.shelf(Method::POST, &path, "").await;
    let reference = |gift: &serde_json::Value| {
        let (h, path) = (&h, format!("/api/partner/v1/gifts/{}", text(gift, "id")));
        async move { h.shelf(Method::GET, &path, "").await.json()["order_ref"].clone() }
    };
    h.live(59);
    assert_eq!(reference(&cancelled).await, "CANCELLED");
    h.live(1);
    assert!(reference(&cancelled).await.is_null());
    assert_eq!(reference(&expiring).await, "EXPIRING");
    h.live(10);
    // The gift still answers by its id.
    assert!(reference(&expiring).await.is_null());
    assert_eq!(reference(&open).await, "OPEN");
}
