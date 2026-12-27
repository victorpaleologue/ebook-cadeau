//! What is on the disk, who can read it, how long it stays, and what a delivered copy
//! tells.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::http::StatusCode;
use common::*;
use ebc_partner::sha256_hex;
use ebc_shelf::store::{AccountStatus, Marking, StoreError};
use ebc_shelf::{AppState, Config, FileStore, ManualClock, MemoryMailer, MemoryStore, Store};
use serde_json::json;

/// A shelf over the data directory `dir`, with its own mock core.
async fn on_disk(dir: &Path, now: i64) -> Shelf {
    let mut config = Config::for_tests();
    let (base, core) = start_core(&config.partner_secret).await;
    config.core_url.clone_from(&base);
    config.core_public_url = base;
    let mail = Arc::new(MemoryMailer::new());
    let clock = Arc::new(ManualClock::new(now));
    let state = AppState::builder(config)
        .mailer(mail.clone())
        .clock(clock.clone())
        .store(Arc::new(FileStore::open(dir).unwrap()))
        .build()
        .unwrap();
    let store = Arc::new(MemoryStore::new());
    Shelf { router: ebc_shelf::app(state.clone()), state, mail, clock, store, core }
}

/// Every byte under `dir`, as text.
fn everything(dir: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.push_str(&everything(&path));
        } else {
            all.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap()));
        }
    }
    all
}

/// The data directory as version 1 of the shelf left it: codes in clear in gifts, notices
/// and complaints; telephone, date and place of birth; the delivery log in the snapshot.
fn old_directory(dir: &Path, code: &str) -> String {
    let compact = code.replace('-', "");
    let (live, removed) = (b"%PDF-1.7 the book".as_slice(), b"%PDF-1.7 removed".as_slice());
    let sha = sha256_hex(live);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files").join(&sha), live).unwrap();
    std::fs::write(dir.join("files").join(sha256_hex(b"orphan")), b"orphan").unwrap();
    let book = |id: &str, sha: &str, removed: serde_json::Value, at: serde_json::Value| {
        json!({ "id": id, "account_id": "a_1", "sha256": sha, "size_bytes": 17, "kind": "pdf",
            "file_name": "livre.pdf", "title": "Le Horla", "author": "G. M.", "isbn13": null,
            "language": null, "created_at": T0, "removed": removed, "removed_at": at,
            "declaration": { "basis": "own_work", "details": "", "text_version": "1",
                "declared_at": T0, "account_id": "a_1", "declarant": "x" } })
    };
    let gift = |id: &str, core: &str, state: serde_json::Value| {
        json!({ "id": id, "book_id": "b_1", "account_id": "a_1", "core_id": core, "code": code,
            "claim_url": format!("https://ebk.example/k/{compact}"), "giver_name": "Camille",
            "recipient_name": "Sacha", "message": "Un secret", "locale": "fr",
            "reveal_at": null, "created_at": T0, "state": state, "deliveries": 1,
            "last_delivery_at": T0 })
    };
    let account = |id: &str, email: &str, role: &str, status: serde_json::Value| {
        json!({ "id": id, "email": email, "role": role, "created_at": T0, "verified_at": T0,
            "locale": "fr", "status": status, "upheld_notices": 0, "false_declarations": 0,
            "identity": { "kind": "person", "name": "Jeanne Roy", "representative": null,
                "postal_address": "Lyon", "phone": "+33 6 00 00 00 00",
                "birth_date": "1980-02-03", "birth_place": "Oyonnax", "updated_at": T0 } })
    };
    let db = json!({
        "accounts": [
            account("a_1", AUTHOR, "rights_holder", json!({ "state": "active" })),
            account("a_2", OPERATOR, "operator", json!({ "state": "banned", "at": T0 })),
        ],
        "books": [
            book("b_1", &sha, json!(null), json!(null)),
            book("b_2", &sha256_hex(removed), json!({ "reason": "taken_down", "notice_id": "n_1" }),
                json!(T0)),
        ],
        "gifts": [gift("c_1", "g_1", json!({ "state": "live" })),
            gift("c_2", "g_2", json!({ "state": "pending", "error": null }))],
        "notices": [{ "id": "n_1", "received_at": T0, "locale": "fr", "category": "copyright",
            "location": format!("https://ebk.example/k/{compact}"), "book_id": "b_2",
            "explanation": format!("La carte {code} est à moi"), "notifier_name": "N",
            "notifier_email": "n@exemple.fr", "exception": false, "good_faith": true,
            "decision": { "decision": "upheld", "at": T0, "book_id": "b_2", "account_id": "a_1",
                "statement": "x", "false_declaration": false, "suspended": false } }],
        "appeals": [{ "id": "r_1", "notice_id": "n_1", "account_id": "a_1", "filed_at": T0,
            "text": format!("Mon code : {}", code.to_lowercase()), "granted": null,
            "answer": null, "decided_at": null }],
        "deliveries": [{ "at": T0, "gift_id": "c_1", "client": "0123456789abcdef" }],
    });
    std::fs::write(dir.join("db.json"), serde_json::to_vec(&db).unwrap()).unwrap();
    sha
}

#[tokio::test]
async fn starting_on_an_older_data_directory_removes_codes_and_needless_identity_data() {
    let dir = tempfile::tempdir().unwrap();
    let code = ebc_model::GiftCode::from_payload(1_001).unwrap().grouped();
    let sha = old_directory(dir.path(), &code);
    let before = everything(dir.path());
    assert!(before.contains(&code) && before.contains("Oyonnax"));
    let shelf = on_disk(dir.path(), T0 + DAY).await;
    let after = everything(dir.path());
    for gone in [
        code.as_str(),
        &code.replace('-', ""),
        &code.to_lowercase(),
        "claim_url",
        "Oyonnax",
        "1980-02-03",
        "+33 6",
        "orphan",
    ] {
        assert!(!after.contains(gone), "{gone} is still on the disk");
    }
    let db = shelf.state.snapshot();
    // What the shelf needs is still there.
    assert_eq!(db.gifts[0].core_id.as_deref(), Some("g_1"));
    assert!(db.gifts[0].is_live() && db.gifts[0].message.is_none());
    assert_eq!(db.gifts[1].message.as_deref(), Some("Un secret"), "not confirmed by the core yet");
    assert_eq!(db.accounts[0].identity.as_ref().unwrap().postal_address, "Lyon");
    assert_eq!(db.deliveries.len(), 1, "the delivery log moved to its own file");
    assert!(db.book("b_1").unwrap().keeps_file() && !db.book("b_2").unwrap().keeps_file());
    assert_eq!(shelf.state.snapshot().accounts[1].status, AccountStatus::Active, "the operator");
    let answer = link_request(&shelf, "g_1", "c_1", 2).await;
    assert_eq!(answer.json()["sha256"], sha);
    // The second start changes nothing.
    drop(shelf);
    let written = std::fs::read(dir.path().join("db.json")).unwrap();
    let shelf = on_disk(dir.path(), T0 + 2 * DAY).await;
    assert_eq!(shelf.state.snapshot().deliveries.len(), 1);
    drop(shelf);
    let again: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("db.json")).unwrap()).unwrap();
    let first: serde_json::Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(again["accounts"], first["accounts"]);
}

/// Through a whole life of a gift, nothing on the disk or in the mails holds its code.
#[tokio::test]
async fn no_code_is_ever_on_the_disk_or_in_a_mail() {
    let dir = tempfile::tempdir().unwrap();
    let shelf = on_disk(dir.path(), T0).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, core_id, code) = make_gift(&mut author, &book).await;
    author.post(&format!("/cadeaux/{gift}/code"), &[]).await;
    author.get(&format!("/cadeaux/{gift}/carte.pdf")).await;
    let url = format!("https://ebk.example/k/{}", code.replace('-', ""));
    let mut notifier = Browser::new(&shelf);
    let fields = [
        ("category", "copyright"),
        ("location", url.as_str()),
        ("explanation", &format!("carte {code}")),
        ("name", "N"),
        ("email", "n@exemple.fr"),
        ("good_faith", "1"),
    ];
    assert_eq!(notifier.post("/signaler", &fields).await.status, StatusCode::OK);
    let notice = shelf.state.snapshot().notices[0].clone();
    assert_eq!(notice.book_id.as_deref(), Some(book.as_str()));
    assert!(notice.location.contains("••••") && notice.explanation.contains("••••"));
    operator.get("/moderation").await;
    let statement = format!("La carte {code} porte un livre d’un tiers.");
    let decide = [("decision", "uphold"), ("statement", statement.as_str())];
    operator.post(&format!("/moderation/signalements/{}", notice.id), &decide).await;
    author.get("/compte").await;
    let text = format!("mon code {code}");
    author.post(&format!("/compte/decisions/{}", notice.id), &[("text", &text)]).await;
    assert_eq!(link_request(&shelf, &core_id, &gift, 1).await.status, StatusCode::GONE);
    let everywhere = everything(dir.path())
        + &shelf.mail.sent().iter().map(|m| format!("{}{}", m.subject, m.text)).collect::<String>();
    assert!(everywhere.contains(&gift));
    let compact = code.replace('-', "");
    for form in [code.clone(), code.to_lowercase(), compact.to_lowercase(), compact] {
        assert!(!everywhere.contains(&form));
    }
}

/// A code the core cannot look up is refused rather than masked and lost, unless the
/// notice also says which book it is about; the answer does not tell a real code from an
/// invented one.
#[tokio::test]
async fn a_code_that_cannot_be_looked_up_needs_a_title() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (_, _, code) = make_gift(&mut author, &book).await;
    let unknown = ebc_model::GiftCode::from_payload(77).unwrap().grouped();
    let mut answers = Vec::new();
    for (n, code) in [&code, &unknown].into_iter().enumerate() {
        let ip = format!("192.0.{n}.1");
        let reply = notice_from(&shelf, &ip, code, &format!("n{n}@exemple.fr")).await;
        let id = last_notice(&shelf);
        assert_eq!(reply.status, StatusCode::OK);
        answers.push(reply.text().replace(&id, "ID"));
        answers.push(shelf.mail.sent_to(&format!("n{n}@exemple.fr"))[0].text.replace(&id, "ID"));
    }
    assert_eq!((&answers[0], &answers[1]), (&answers[2], &answers[3]));
    *shelf.core.down.lock().unwrap() = true;
    let reply = notice_from(&shelf, "192.0.7.1", &code, "x@exemple.fr").await;
    assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(reply.text().contains("Ajoutez le titre"));
    let with_title = format!("{code} Les Vagues du soir de Jeanne Roy");
    let reply = notice_from(&shelf, "192.0.7.1", &with_title, "x@exemple.fr").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(shelf.state.snapshot().notices.last().unwrap().location.contains("Les Vagues"));
}

/// Books and identities are readable by the service's user only, and one process at a time
/// writes them.
#[cfg(unix)]
#[tokio::test]
async fn data_files_are_private_to_one_process_of_one_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(data.join("files")).unwrap();
    // What an older version left with the usual permissions.
    std::fs::write(data.join("old"), b"x").unwrap();
    std::fs::set_permissions(data.join("old"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let shelf = on_disk(&data, T0).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, core_id, _) = make_gift(&mut author, &book).await;
    let path = download_path(&shelf, &core_id, &gift).await;
    Browser::new(&shelf).get(&path).await;
    let mut checked = 0;
    for folder in [data.clone(), data.join("files")] {
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{folder:?}");
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600, "{path:?}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "db.json, the log, the lock, the old file, the book: {checked}");
    assert!(matches!(FileStore::open(&data), Err(StoreError::InUse { .. })));
}

/// A disk that refuses writes: the change is refused as a whole and the health check says
/// so; when it works again, so does the shelf.
#[tokio::test]
async fn a_failing_disk_changes_nothing_and_shows_in_the_health_check() {
    #[derive(Debug, Default)]
    struct Failing(MemoryStore, std::sync::atomic::AtomicBool);
    impl Failing {
        fn check(&self) -> Result<(), StoreError> {
            if self.1.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(StoreError::Full { path: "db.json".to_owned() });
            }
            Ok(())
        }
    }
    impl Store for Failing {
        fn load(&self) -> Result<ebc_shelf::Db, StoreError> {
            self.0.load()
        }
        fn save(&self, _: &ebc_shelf::Db) -> Result<(), StoreError> {
            self.check()
        }
        fn append_delivery(&self, _: &ebc_shelf::store::DeliveryEvent) -> Result<(), StoreError> {
            self.check()
        }
        fn replace_deliveries(
            &self,
            _: &[ebc_shelf::store::DeliveryEvent],
        ) -> Result<(), StoreError> {
            self.check()
        }
        fn put_blob(&self, sha256: &str, bytes: &[u8]) -> Result<(), StoreError> {
            self.0.put_blob(sha256, bytes)
        }
        fn open_blob(&self, sha256: &str) -> Result<Option<ebc_shelf::store::Blob>, StoreError> {
            self.0.open_blob(sha256)
        }
        fn delete_blob(&self, sha256: &str) -> Result<(), StoreError> {
            self.0.delete_blob(sha256)
        }
        fn blob_names(&self) -> Result<Vec<String>, StoreError> {
            Store::blob_names(&self.0)
        }
        fn probe(&self) -> Result<(), StoreError> {
            self.check()
        }
    }
    let full = |on: bool, store: &Failing| store.1.store(on, std::sync::atomic::Ordering::SeqCst);
    let store = Arc::new(Failing::default());
    let mail = Arc::new(MemoryMailer::new());
    let state = AppState::builder(Config::for_tests())
        .mailer(mail.clone())
        .clock(Arc::new(ManualClock::new(T0)))
        .store(store.clone())
        .build()
        .unwrap();
    let shelf = Shelf {
        router: ebc_shelf::app(state.clone()),
        state,
        mail,
        clock: Arc::new(ManualClock::new(T0)),
        store: Arc::new(MemoryStore::new()),
        core: start_core(&Config::for_tests().partner_secret).await.1,
    };
    let mut author = signed_in(&shelf, AUTHOR).await;
    full(true, &store);
    let before = shelf.state.snapshot();
    let reply = author.upload(&OWN_WORK, ("x.epub", &epub("Un", None, &[]))).await;
    assert_eq!(
        (reply.status, reply.header("x-ebc-refusal")),
        (StatusCode::INSUFFICIENT_STORAGE, "storage_full")
    );
    assert_eq!(shelf.state.snapshot(), before);
    assert!(store.0.blob_names().is_empty(), "no file without a record");
    let mut monitor = Browser::new(&shelf);
    assert_eq!(monitor.get("/healthz").await.status, StatusCode::SERVICE_UNAVAILABLE);
    full(false, &store);
    assert_eq!(monitor.get("/healthz").await.status, StatusCode::OK);
    author.get("/livres/nouveau").await;
    let reply = author.upload(&OWN_WORK, ("x.epub", &epub("Un", None, &[]))).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
}

// ----- traceability ---------------------------------------------------------------------------

/// The rights holder chooses: the file as uploaded for everybody, or a copy per gift.
#[tokio::test]
async fn copies_carry_the_identifier_of_their_gift_when_the_rights_holder_asks_for_it() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let bytes = epub("Un", None, &[]);
    let book = upload_ok(&mut author, "Un", "", &bytes).await;
    let mut gifts = Vec::new();
    for _ in 0..2 {
        gifts.push(make_gift(&mut author, &book).await);
    }
    let fetch = async |n: usize| {
        let (gift, core_id, _) = &gifts[n];
        let answer = link_request(&shelf, core_id, gift, 1).await.json();
        let path = path_of(answer["download_url"].as_str().unwrap());
        let file = Browser::new(&shelf).get(&path).await.body;
        assert_eq!(answer["sha256"], sha256_hex(&file), "announced as delivered");
        assert_eq!(answer["size_bytes"], file.len());
        file
    };
    // Off unless asked for: identical copies.
    assert!(fetch(0).await == bytes && fetch(1).await == bytes);
    let page = author.get(&format!("/livres/{book}")).await.text();
    assert!(page.contains("id=\"mark-form\" data-state=\"off\""));
    let on = author.post(&format!("/livres/{book}/exemplaires"), &[("mark", "1")]).await;
    assert_eq!(on.status, StatusCode::SEE_OTHER);
    assert_eq!(shelf.state.snapshot().content_log.last().unwrap().operation, "modify");
    let (one, two) = (fetch(0).await, fetch(1).await);
    assert!(one != bytes && one != two);
    assert_eq!(fetch(0).await, one, "the same copy each time");
    for (file, (gift, _, code)) in [(&one, &gifts[0]), (&two, &gifts[1])] {
        assert_eq!(ebc_epub::sniff(file), Ok(ebc_epub::FileKind::Epub));
        let text = unzipped(file);
        assert!(text.contains(&format!("eBook Cadeau {gift}")), "metadata");
        assert!(text.contains(&format!("Identifiant du cadeau\u{a0}: {gift}")), "last page");
        for private in ["Sacha", "Jeanne Roy", AUTHOR, code, &code.replace('-', "")] {
            assert!(!text.contains(private), "{private} in a delivered copy");
        }
    }
    let log = shelf.state.snapshot().deliveries;
    assert!(log.iter().any(|d| d.marked) && log.iter().any(|d| !d.marked));
    // The copies go with their links; the uploaded file stays.
    assert_eq!(shelf.store.blob_names().len(), 3);
    shelf.clock.advance(301);
    shelf.state.maintain().await;
    assert_eq!(shelf.store.blob_names(), [sha256_hex(&bytes)]);
    // A marked copy that comes back as an upload is recognised.
    let back = upload_ok(&mut author, "Deux", "", &one).await;
    assert!(!shelf.state.snapshot().book(&back).unwrap().is_deliverable());
}

/// The text of every entry of an archive.
fn unzipped(bytes: &[u8]) -> String {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut all = String::new();
    for index in 0..archive.len() {
        let mut entry = Vec::new();
        archive.by_index(index).unwrap().read_to_end(&mut entry).unwrap();
        all.push_str(&String::from_utf8_lossy(&entry));
    }
    all
}

#[tokio::test]
async fn a_file_that_cannot_be_marked_is_delivered_unchanged_and_the_page_says_so() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let fields = [OWN_WORK.to_vec(), vec![("mark", "1")]].concat();
    let signature: [(&str, &[u8]); 1] = [("META-INF/signatures.xml", b"<signatures/>")];
    for file in [b"%PDF-1.7 livre".to_vec(), epub("Signé", None, &signature)] {
        author.get("/livres/nouveau").await;
        let reply = author.upload(&fields, ("livre", &file)).await;
        let book = reply.location().trim_start_matches("/livres/").to_owned();
        let marking = shelf.state.snapshot().book(&book).unwrap().marking.clone();
        assert!(matches!(marking, Marking::Impossible { .. }), "{marking:?}");
        let page = author.get(&format!("/livres/{book}")).await.text();
        assert!(page.contains("id=\"mark-impossible\""));
        let (gift, core_id, _) = make_gift(&mut author, &book).await;
        let path = download_path(&shelf, &core_id, &gift).await;
        assert_eq!(Browser::new(&shelf).get(&path).await.body, file);
    }
}

/// One line per link and client network, whatever is asked for first; asking again, in any
/// way, neither hides a download nor fills the disk.
#[tokio::test]
async fn every_download_leaves_one_trace_whatever_its_form() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, core_id, _) = make_gift(&mut author, &book).await;
    let log = |shelf: &Shelf| shelf.state.snapshot().deliveries;
    // The end of the file only: what a reader that already has the first byte would ask.
    let path = download_path(&shelf, &core_id, &gift).await;
    let part = Browser::new(&shelf).get_with(&path, ("range", "bytes=1-")).await;
    assert_eq!(part.status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(log(&shelf).last().unwrap().method, "GET range");
    // `HEAD`, then five hundred small requests.
    let path = download_path(&shelf, &core_id, &gift).await;
    let mut device = Browser::new(&shelf);
    let head = device.request("HEAD", &path).body(axum::body::Body::empty()).unwrap();
    device.send(head).await;
    for _ in 0..500 {
        device.get_with(&path, ("range", "bytes=0-0")).await;
    }
    assert_eq!(log(&shelf).len(), 2);
    assert_eq!(log(&shelf).last().unwrap().method, "HEAD");
    // The same link used from elsewhere shows.
    Browser::at(&shelf, "203.0.113.4").get(&path).await;
    let events = log(&shelf);
    assert_eq!(events.len(), 3);
    assert_eq!(events[1].link, events[2].link);
    assert_ne!(events[1].client, events[2].client);
    for event in &events {
        assert_eq!((event.gift_id.as_str(), event.claim), (gift.as_str(), 1));
        let client = event.client.as_deref().unwrap();
        assert!(client.len() == 16 && !client.contains('.'), "a pseudonym, not an address");
    }
    // Pseudonyms go after the security-log period, the rest after the longer one.
    shelf.clock.advance(181 * DAY);
    shelf.state.purge();
    assert!(log(&shelf).iter().all(|e| e.client.is_none()) && log(&shelf).len() == 3);
    shelf.clock.advance(1_826 * DAY);
    shelf.state.purge();
    assert!(log(&shelf).is_empty());
}

// ----- accounts nobody uses ---------------------------------------------------------------------

#[tokio::test]
async fn an_inactive_account_is_warned_then_closed_unless_a_card_is_still_out() {
    let shelf = shelf().await;
    let mut idle = signed_in(&shelf, "partie@exemple.fr").await;
    upload_ok(&mut idle, "Un", "", &epub("Un", None, &[])).await;
    let mut giving = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut giving, "Deux", "", &epub("Deux", None, &[])).await;
    let (gift, _, _) = make_gift(&mut giving, &book).await;
    signed_in(&shelf, OPERATOR).await;
    let state_of = |email: &str| {
        let db = shelf.state.snapshot();
        db.accounts.iter().find(|a| a.email == email).unwrap().status.clone()
    };
    shelf.clock.advance(699 * DAY);
    shelf.state.maintain().await;
    let sent = shelf.mail.sent_to("partie@exemple.fr").len();
    shelf.clock.advance(2 * DAY);
    shelf.state.maintain().await;
    let mails = shelf.mail.sent_to("partie@exemple.fr");
    assert_eq!(mails.len(), sent + 1);
    assert!(mails.last().unwrap().text.contains("sera fermé"));
    shelf.clock.advance(31 * DAY);
    shelf.state.maintain().await;
    assert!(matches!(state_of("partie@exemple.fr"), AccountStatus::Closed { .. }));
    assert_eq!(shelf.store.blob_names().len(), 1);
    // A card that can still be used keeps its account; the recipient's name does not stay.
    assert_eq!(state_of(AUTHOR), AccountStatus::Active);
    let record = shelf.state.snapshot().gift(&gift).unwrap().clone();
    assert!(record.is_live() && record.recipient_name.is_none());
    assert_eq!(state_of(OPERATOR), AccountStatus::Active);
}
