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

#[tokio::test]
async fn a_restore_keeps_a_block_urgent_that_became_so_after_the_backup() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |_| {});
    let gift = h.file_gift(json!({})).await;
    let block = |urgent: bool| json!({ "isbn": "9782070360024", "urgent": urgent }).to_string();
    h.shelf(Method::POST, &format!("{API}/blocks"), block(false)).await;
    let backup = std::fs::read(dir.path().join("db.json")).unwrap();
    h.shelf(Method::POST, &format!("{API}/blocks"), block(true)).await;
    let path = format!("/k/{}/download", text(&gift, "code"));
    assert_eq!(h.post_form(&path, &[]).await.status, StatusCode::FORBIDDEN);
    drop(h);
    std::fs::write(dir.path().join("db.json"), backup).unwrap();
    let restored = Harness::with_store(open(dir.path()), |_| {});
    assert_eq!(restored.post_form(&path, &[]).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_restore_does_not_bring_back_the_card_with_erased_names() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |_| {});
    let id = text(&h.file_gift(json!({})).await, "id");
    let base = format!("{API}/gifts/{id}");
    h.shelf(Method::PUT, &format!("{base}/card.pdf"), "%PDF-1.6 Sacha Camille").await;
    let backup = std::fs::read(dir.path().join("db.json")).unwrap();
    let files = dir.path().join("files");
    let name = std::fs::read_dir(&files).unwrap().next().unwrap().unwrap().path();
    h.shelf(Method::POST, &format!("{base}/forget"), "").await;
    assert!(!name.exists());
    drop(h);
    std::fs::write(dir.path().join("db.json"), backup).unwrap();
    std::fs::write(&name, "%PDF-1.6 Sacha Camille").unwrap();
    let restored = Harness::with_store(open(dir.path()), |_| {});
    restored.state.maintain().unwrap();
    assert!(restored.state.db.view(|db| db.gifts[&id].giver_name.is_none()));
    assert!(!name.exists());
}

/// What a log rotation does to a file that grows.
#[tokio::test]
async fn an_event_log_taken_away_does_not_prevent_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |_| {});
    h.file_gift(json!({})).await;
    std::fs::rename(dir.path().join("audit.log"), dir.path().join("audit.log.1")).unwrap();
    h.file_gift(json!({ "order_ref": "2" })).await;
    let config = h.state.config.clone();
    drop(h);
    let started = ebc_server::AppState::new(config, open(dir.path())).map(|_| ());
    assert!(started.is_ok(), "{}", started.unwrap_err());
}

/// The service may start; what is deleted by age still waits seven days.
#[tokio::test]
async fn accepting_a_gap_says_nothing_about_the_clock() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    h.state.maintain().unwrap();
    h.clock.advance(3 * 365 * DAY);
    assert!(h.state.check_before_serving().is_err());
    h.state.accept_gap().unwrap();
    h.state.check_before_serving().unwrap();
    h.state.maintain().unwrap();
    h.clock.set(T0 + 600);
    let kept = h.state.db.view(|db| db.gifts[&text(&gift, "id")].message.is_some());
    assert!(kept, "README: after a stop that long, nothing is deleted for 7 days");
}

#[tokio::test]
async fn small_corrections_of_the_clock_do_not_put_deletions_off_for_ever() {
    let h = Harness::new();
    let id = text(&h.file_gift(json!({})).await, "id");
    for _ in 0..150 {
        h.live(6);
        h.clock.advance(-120);
        h.state.maintain().unwrap();
    }
    let days = (h.state.now() - T0) / DAY;
    let kept = h.state.db.view(|db| db.gifts[&id].message.is_some());
    assert!(!kept, "names still there after {days} days (limit: 730)");
}

/// The log goes on in a new file every month; whole files are deleted at the end of the
/// retention, and what remains still verifies.
#[tokio::test]
async fn the_event_log_is_archived_by_the_month_and_deleted_by_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(open(dir.path()), |c| c.retention_log_secs = 90 * DAY);
    let archives = || h.state.db.store().event_archives().unwrap();
    let lines = || ebc_server::audit::verify(&h.state.db.store().read_events().unwrap()).unwrap();
    h.file_gift(json!({})).await;
    let early = h.state.db.view(|db| db.audit_head.clone());
    h.live(31);
    assert_eq!(archives().len(), 1);
    let gift = text(&h.file_gift(json!({ "order_ref": "2" })).await, "id");
    assert_eq!(ebc_server::audit::gaps(&lines()), []);
    assert!(lines().iter().any(|line| line.seq == early.seq && line.hash == early.hash));
    // A backup made now is older than the next archives, and is brought up to date.
    let backup = std::fs::read(dir.path().join("db.json")).unwrap();
    h.shelf(Method::POST, &format!("/api/partner/v1/gifts/{gift}/cancel"), "").await;
    let noted = h.state.db.view(|db| db.audit_head.clone());
    h.live(95);
    let (first, last) = ebc_server::audit::gaps(&lines())[0];
    assert!(first == 1 && last >= early.seq, "the oldest file is gone");
    assert!(lines().iter().any(|line| line.seq == noted.seq && line.hash == noted.hash));
    let config = h.state.config.clone();
    drop(h);
    drop(ebc_server::AppState::new(config, open(dir.path())).unwrap());
    std::fs::write(dir.path().join("db.json"), backup).unwrap();
    let restored = Harness::with_store(open(dir.path()), |_| {});
    let status = restored.state.db.view(|db| db.gifts[&gift].status);
    assert_eq!(status, ebc_model::GiftStatus::Cancelled);
}

/// A store must find its order as long as it has to serve the card: until the end of the
/// validity, also once the book is in an account; five years when the gift says nothing.
/// In the end the record itself goes, and its code is an unknown one.
#[tokio::test]
async fn the_order_reference_stays_until_the_validity_ends_and_then_the_record_goes() {
    let h = Harness::with(|c| {
        loopback(c);
        c.retention_log_secs = 2_000 * DAY;
    });
    let fulfilled = async |overrides: serde_json::Value| {
        let id = text(&account_gift(&h, overrides).await, "id");
        let path = format!("{API}/gifts/{id}/fulfilled");
        h.partner_json(Method::POST, &path, &json!({ "account_ref": "x" }), &[]).await;
        id
    };
    let limited = fulfilled(json!({ "valid_days": 1_000 })).await;
    let open = fulfilled(json!({ "order_ref": "2" })).await;
    let gift = account_gift(&h, json!({ "order_ref": "3" })).await;
    let cancelled = text(&gift, "id");
    h.partner(Method::POST, &format!("{API}/gifts/{cancelled}/cancel"), "", &[]).await;
    let has_ref =
        |id: &str| h.state.db.view(|db| db.gifts.get(id).map(|gift| gift.order_ref.is_some()));
    h.live(731);
    assert_eq!(has_ref(&cancelled), Some(false), "nothing is served any more");
    assert_eq!((has_ref(&limited), has_ref(&open)), (Some(true), Some(true)));
    h.live(270);
    assert_eq!((has_ref(&limited), has_ref(&open)), (Some(false), Some(true)));
    h.live(826);
    assert_eq!(has_ref(&open), Some(false));
    h.live(180);
    assert_eq!((has_ref(&cancelled), has_ref(&open)), (None, None));
    let page = h.get(&format!("/k/{}", text(&gift, "code"))).await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}
