//! What strangers, hostile account holders and outages cannot do to the shelf and to the
//! people who depend on it.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode, Uri};
use axum::response::IntoResponse;
use common::*;
use ebc_model::GiftCode;
use ebc_shelf::mail::{MailError, MailFuture, OutgoingMail};
use ebc_shelf::store::{AccountStatus, BlockKind, GiftState};
use ebc_shelf::{AppState, Config, FileStore, Invitations, Mailer, ManualClock, MemoryMailer};
use ebc_shelf::{MemoryStore, Mode};
use tower::ServiceExt;

/// A multipart upload whose body the test finishes when it wants.
fn slow_upload(
    browser: &Browser<'_>,
    csrf: &str,
    title: &str,
    file: &[u8],
) -> (tokio::sync::mpsc::Sender<Vec<u8>>, tokio::task::JoinHandle<StatusCode>, Vec<Vec<u8>>) {
    let boundary = "----slow";
    let mut first = Vec::new();
    for (name, value) in [
        ("csrf", csrf),
        ("title", title),
        ("author", "X"),
        ("basis", "own_work"),
        ("declared", "1"),
    ] {
        first.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    first.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"x.epub\"\r\n\r\n").as_bytes());
    let mut last = file.to_vec();
    last.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let (sender, receiver) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
    let request = browser
        .request("POST", "/livres")
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(Body::new(ReceiverBody(receiver)))
        .unwrap();
    let router = browser.shelf.router.clone();
    let task = tokio::spawn(async move { router.oneshot(request).await.unwrap().status() });
    (sender, task, vec![first, last])
}

struct ReceiverBody(tokio::sync::mpsc::Receiver<Vec<u8>>);

impl axum::body::HttpBody for ReceiverBody {
    type Data = Bytes;
    type Error = std::convert::Infallible;
    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Bytes>, Self::Error>>> {
        self.0
            .poll_recv(cx)
            .map(|item| item.map(|bytes| Ok(hyper::body::Frame::data(Bytes::from(bytes)))))
    }
}

// ----- outages --------------------------------------------------------------------------

/// The decision, the statement of reasons and the answer to the notifier do not depend on
/// the core: they are written together, and the core is told when it answers again.
#[tokio::test]
async fn a_core_that_does_not_answer_delays_neither_the_takedown_nor_its_mails() {
    let shelf = shelf_with(|c| {
        c.request_timeout_secs = 1;
        c.outbound_timeout_ms = 400;
    })
    .await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    author.get(&format!("/livres/{book}")).await;
    author.post(&format!("/livres/{book}/cadeaux"), &[("count", "6"), ("locale", "fr")]).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let before = shelf.mail.sent_to(AUTHOR).len();
    *shelf.core.hang_ms.lock().unwrap() = 60_000;
    // The operator's page may run into the time-out: the decision stands all the same.
    notice_from(&shelf, "198.51.100.9", &book, "notifiant@exemple.fr").await;
    let notice = last_notice(&shelf);
    operator.get("/moderation").await;
    let fields = [("decision", "uphold"), ("statement", "Contrefaçon.")];
    operator.post(&format!("/moderation/signalements/{notice}"), &fields).await;
    let gift = shelf.state.snapshot().gifts[0].clone();
    let refused = link_request(&shelf, gift.core_id.as_deref().unwrap(), &gift.id, 1).await;
    assert_eq!(refused.status, StatusCode::GONE, "stopped here whatever the core does");
    assert_eq!(shelf.mail.sent_to(AUTHOR).len() - before, 1, "statement of reasons");
    assert_eq!(shelf.mail.sent_to("notifiant@exemple.fr").len(), 2, "receipt and decision");
    let page = operator.get("/moderation").await.text();
    assert!(page.contains("id=\"waiting\""), "the operator sees that the core is not told yet");
    // The core is back.
    *shelf.core.hang_ms.lock().unwrap() = 0;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    shelf.state.maintain().await;
    assert!(shelf.core.gifts.lock().unwrap().iter().all(|g| g.status == "suspended"));
    assert!(!operator.get("/moderation").await.text().contains("id=\"waiting\""));
}

/// A mail server that can be switched off.
struct Flaky {
    down: AtomicBool,
    inner: MemoryMailer,
}

impl Mailer for Flaky {
    fn send(&self, mail: OutgoingMail, now: i64) -> MailFuture<'_> {
        if self.down.load(Ordering::SeqCst) {
            Box::pin(async { Err(MailError::Transport("timeout".to_owned())) })
        } else {
            self.inner.send(mail, now)
        }
    }
}

#[tokio::test]
async fn mails_wait_for_the_mail_server_and_the_time_to_complain_waits_for_the_mail() {
    let (base, core) = start_core(&Config::for_tests().partner_secret).await;
    let mut config = Config::for_tests();
    config.core_url.clone_from(&base);
    config.core_public_url = base;
    config.appeal_days = 10;
    let mailer = Arc::new(Flaky { down: AtomicBool::new(false), inner: MemoryMailer::new() });
    let clock = Arc::new(ManualClock::new(T0));
    let state =
        AppState::builder(config).mailer(mailer.clone()).clock(clock.clone()).build().unwrap();
    let store = Arc::new(MemoryStore::new());
    let mail = Arc::new(MemoryMailer::new());
    let shelf = Shelf { router: ebc_shelf::app(state.clone()), state, mail, clock, store, core };
    // Sign-in goes through the same mail server: read its outbox.
    let sign_in = async |email: &str, ip: &str| {
        let mut browser = Browser::at(&shelf, ip);
        browser.ask_link(email).await;
        let text = mailer.inner.sent_to(email).pop().unwrap().text;
        let link = path_of(text.split_whitespace().find(|w| w.contains("/connexion/")).unwrap());
        browser.get(&link).await;
        browser.post(&link, &[]).await;
        browser.get("/compte").await;
        let identity = [("kind", "person"), ("name", "Jeanne Roy"), ("address", "Lyon")];
        browser.post("/compte/identite", &identity).await;
        browser
    };
    let mut author = sign_in(AUTHOR, "192.0.2.10").await;
    let mut operator = sign_in(OPERATOR, "192.0.3.10").await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    mailer.down.store(true, Ordering::SeqCst);
    let notice = uphold(&shelf, &mut operator, &book, &[]).await;
    let waiting = shelf.state.snapshot().outbox.len();
    assert_eq!(waiting, 4, "receipt, announcement, decision, statement of reasons");
    // Eleven days without mail: nobody was told, so the decision is not final.
    for _ in 0..11 {
        shelf.clock.advance(DAY);
        shelf.state.maintain().await;
        if shelf.clock_days() == 5 {
            mailer.down.store(false, Ordering::SeqCst);
        }
    }
    assert!(shelf.state.snapshot().outbox.is_empty(), "sent once the server was back");
    let to_author = mailer.inner.sent_to(AUTHOR);
    let reasons: Vec<_> = to_author.iter().filter(|m| m.text.contains(&notice)).collect();
    assert_eq!(reasons.len(), 1, "sent once");
    assert!(shelf.state.snapshot().book(&book).unwrap().erased_at.is_none());
    // Ten days from the mail (sent on the sixth), not from the decision.
    shelf.live(4 * DAY).await;
    assert!(shelf.state.snapshot().book(&book).unwrap().erased_at.is_none());
    shelf.live(2 * DAY).await;
    assert!(shelf.state.snapshot().book(&book).unwrap().erased_at.is_some());
}

impl Shelf {
    fn clock_days(&self) -> i64 {
        (self.state.now() - T0) / DAY
    }
}

/// The core created the gift but its answer was lost: the shelf asks again with the same
/// key to learn which gift to cancel, so that no name stays at the core.
#[tokio::test]
async fn cancelling_an_unconfirmed_gift_also_cancels_it_at_the_core() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    *shelf.core.lose_answers.lock().unwrap() = true;
    author.get(&format!("/livres/{book}")).await;
    let fields = [("count", "1"), ("recipient", "Sacha"), ("message", "Secret"), ("locale", "fr")];
    author.post(&format!("/livres/{book}/cadeaux"), &fields).await;
    let gift = shelf.state.snapshot().gifts[0].id.clone();
    author.post(&format!("/cadeaux/{gift}/annuler"), &[]).await;
    assert_eq!(shelf.core.gifts.lock().unwrap()[0].status, "created", "not known yet");
    *shelf.core.lose_answers.lock().unwrap() = false;
    shelf.state.maintain().await;
    assert_eq!(shelf.core.gifts.lock().unwrap().len(), 1);
    assert_eq!(shelf.core.gifts.lock().unwrap()[0].status, "cancelled");
    let record = shelf.state.snapshot().gifts[0].clone();
    assert!(matches!(record.state, GiftState::Cancelled { .. }));
    assert!(record.message.is_none() && record.recipient_name.is_none());
}

// ----- a takedown is not a weapon -----------------------------------------------------------

/// Somebody who received a book has its bytes: they can upload them to an account of their
/// own and report that copy. The real owner's book is shown to the operator, not touched,
/// and can be contested if the operator removes it all the same.
#[tokio::test]
async fn reporting_ones_own_copy_does_not_remove_the_book_of_somebody_else() {
    let shelf = shelf().await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let file = epub("Le Livre", Some(ISBN), &[]);
    let mut victim = signed_in(&shelf, "victime@exemple.fr").await;
    let real = upload_reviewed(&mut victim, &mut operator, "Le Livre", ISBN, &file).await;
    let (gift, core_id, _) = make_gift(&mut victim, &real).await;
    let mut attacker = signed_in(&shelf, "concurrent@exemple.fr").await;
    let bait = upload_ok(&mut attacker, "Copie", "", &file).await;
    // The copy waits for a review; the uploader is not told whose book it resembles.
    let page = attacker.get(&format!("/livres/{bait}")).await.text();
    assert!(page.contains("id=\"review-status\"") && !page.contains(&real));
    assert!(operator.get(&format!("/livres/{bait}")).await.text().contains(&real));

    notice_from(&shelf, "198.51.100.9", &bait, "concurrent2@exemple.fr").await;
    let page = operator.get(&format!("/moderation/signalements/{}", last_notice(&shelf))).await;
    let page = page.text();
    assert!(page.contains(&format!(
        "id=\"also-{real}\" type=\"checkbox\" name=\"also\" value=\"{real}\">"
    )));
    assert!(page.contains("victime@exemple.fr") && page.contains("1 cadeau(x) actif(s)"));
    let isbn_box =
        format!("id=\"block-{ISBN}\" type=\"checkbox\" name=\"block_isbn\" value=\"{ISBN}\">");
    assert!(page.contains(&isbn_box), "not ticked in advance: somebody else hosts this ISBN");

    // Upheld as the operator would: the copy goes, the real book and its cards do not.
    uphold(&shelf, &mut operator, &bait, &[("false_declaration", "1")]).await;
    let db = shelf.state.snapshot();
    assert!(!db.book(&bait).unwrap().is_live() && db.book(&real).unwrap().is_deliverable());
    assert!(db.blocked(BlockKind::Isbn, ISBN).is_none());
    assert_eq!(link_request(&shelf, &core_id, &gift, 1).await.status, StatusCode::OK);
    assert!(shelf.mail.sent_to("victime@exemple.fr").iter().all(|m| !m.text.contains("art. 17")));

    // A second notice, and this time the operator ticks the other book.
    let copy = epub("Le Livre", Some(ISBN), &[("OEBPS/x.txt", b"x")]);
    let mut third = signed_in(&shelf, "tiers@exemple.fr").await;
    let bait = upload_ok(&mut third, "Copie 2", "", &copy).await;
    let extra = [("also", real.as_str()), ("block_isbn", ISBN)];
    let notice = uphold(&shelf, &mut operator, &bait, &extra).await;
    assert_eq!(link_request(&shelf, &core_id, &gift, 2).await.status, StatusCode::GONE);
    let accounts = shelf.state.snapshot().accounts;
    let owner = accounts.iter().find(|a| a.email == "victime@exemple.fr").unwrap();
    assert_eq!((owner.upheld_notices, &owner.status), (0, &AccountStatus::Active), "no strike");
    // The owner has a statement of reasons and both ways to contest.
    let path = link_in_mail(&shelf, "victime@exemple.fr", "/decisions/");
    for mut browser in [victim.clone(), Browser::new(&shelf)] {
        let path = if browser.session().is_some() {
            format!("/compte/decisions/{notice}")
        } else {
            path.clone()
        };
        let page = browser.get(&path).await;
        assert_eq!(page.status, StatusCode::OK);
        assert!(page.text().contains("id=\"appeal-form\""));
    }
    let mut anywhere = Browser::new(&shelf);
    anywhere.get(&path).await;
    anywhere.post(&path, &[("text", "Je suis l’autrice.")]).await;
    let appeal = shelf.state.snapshot().appeals[0].id.clone();
    operator.get("/moderation").await;
    let answer = [("grant", "1"), ("answer", "Vérifié.")];
    operator.post(&format!("/moderation/reclamations/{appeal}"), &answer).await;
    let db = shelf.state.snapshot();
    assert!(db.book(&real).unwrap().is_deliverable() && !db.book(&bait).unwrap().is_live());
    assert!(db.blocked(BlockKind::Isbn, ISBN).is_none(), "the owner's ISBN is free again");
    assert_eq!(link_request(&shelf, &core_id, &gift, 2).await.status, StatusCode::OK);
}

/// A decision link opens one account's side of one decision, and only if the shelf wrote it.
#[tokio::test]
async fn decision_links_cannot_be_made_up_or_moved() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let notice = uphold(&shelf, &mut operator, &book, &[]).await;
    let path = link_in_mail(&shelf, AUTHOR, "/decisions/");
    let parts: Vec<&str> = path.split('/').collect();
    let other =
        shelf.state.snapshot().accounts.iter().find(|a| a.email == OPERATOR).unwrap().id.clone();
    for forged in [
        format!("/decisions/{notice}/{}/{}", parts[3], "0".repeat(32)),
        format!("/decisions/{notice}/{other}/{}", parts[4]),
        format!("/decisions/n_1/{}/{}", parts[3], parts[4]),
    ] {
        let mut stranger = Browser::new(&shelf);
        assert_eq!(stranger.get(&forged).await.status, StatusCode::NOT_FOUND);
        assert_eq!(stranger.post(&forged, &[("text", "x")]).await.status, StatusCode::NOT_FOUND);
    }
    assert!(shelf.state.snapshot().appeals.is_empty());
}

// ----- uploads held for a person ------------------------------------------------------------

#[tokio::test]
async fn doubtful_uploads_wait_for_the_operator() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let book = upload_ok(&mut author, "Du commerce", ISBN, &epub("Un", Some(ISBN), &[])).await;
    let page = author.get(&format!("/livres/{book}")).await.text();
    assert!(page.contains("data-state=\"review\"") && !page.contains("id=\"gift-form\""));
    assert!(!page.contains("id=\"review-form\""), "not the uploader's to decide");
    let fields = [("count", "1"), ("locale", "fr")];
    let refused = author.post(&format!("/livres/{book}/cadeaux"), &fields).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let own = [("decision", "approve")];
    let refused = author.post(&format!("/moderation/livres/{book}"), &own).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert!(shelf.mail.sent_to(OPERATOR).pop().unwrap().text.contains(&format!("/livres/{book}")));
    // Accepted, the publisher's prefix remembered: the next ISBN of it does not wait.
    let page = operator.get(&format!("/livres/{book}")).await.text();
    assert!(page.contains("id=\"own-prefix-978207\""), "{page}");
    let accept = [("decision", "approve"), ("own_prefix", "978207"), ("own_prefix", "9791")];
    operator.post(&format!("/moderation/livres/{book}"), &accept).await;
    assert!(shelf.mail.sent_to(AUTHOR).pop().unwrap().subject.contains("peut être offert"));
    let accounts = shelf.state.snapshot().accounts;
    let account = accounts.iter().find(|a| a.email == AUTHOR).unwrap();
    assert_eq!(account.isbn_prefixes, ["978207"], "only a prefix of this very book");
    make_gift(&mut author, &book).await;
    let next = upload_ok(&mut author, "Deux", "", &epub("Deux", Some("9782070368228"), &[])).await;
    assert!(shelf.state.snapshot().book(&next).unwrap().is_deliverable());

    // A trace of a store: held; refused with a statement of reasons that can be contested.
    let trace: [(&str, &[u8]); 1] = [("iTunesMetadata.plist", b"<plist/>")];
    let bought = upload_ok(&mut author, "Trois", "", &epub("Trois", None, &trace)).await;
    assert!(author.get(&format!("/livres/{bought}")).await.text().contains("apple_books"));
    operator.get(&format!("/livres/{bought}")).await;
    let refuse = [("decision", "refuse"), ("statement", "Livre acheté.")];
    let done = operator.post(&format!("/moderation/livres/{bought}"), &refuse).await;
    assert_eq!(done.status, StatusCode::SEE_OTHER, "{}", done.text());
    assert!(!shelf.state.snapshot().book(&bought).unwrap().is_live());
    let reasons = shelf.mail.sent_to(AUTHOR).pop().unwrap().text;
    assert!(reasons.contains("Livre acheté.") && reasons.contains("/decisions/"));
    assert_eq!(author.get("/compte").await.status, StatusCode::OK);
    let accounts = shelf.state.snapshot().accounts;
    let account = accounts.iter().find(|a| a.email == AUTHOR).unwrap();
    assert_eq!(account.upheld_notices, 0, "a refused upload is not a strike by itself");
}

/// Outside tests, the first upload of an invited account waits, and so does whoever uploads
/// for a rights holder.
#[tokio::test]
async fn first_uploads_and_distributors_wait_when_the_shelf_is_configured_so() {
    let shelf = shelf_with(|c| c.review_first_upload = true).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    upload_reviewed(&mut author, &mut operator, "Un", "", &epub("Un", None, &[])).await;
    let second = upload_ok(&mut author, "Deux", "", &epub("Deux", None, &[])).await;
    assert!(shelf.state.snapshot().book(&second).unwrap().is_deliverable());
    author.get("/livres/nouveau").await;
    let fields = [
        ("title", "Trois"),
        ("author", "A"),
        ("basis", "licensed_distributor"),
        ("licensor", "Éditions X, contrat 12"),
        ("declared", "1"),
    ];
    author.upload(&fields, ("x.epub", &epub("Trois", None, &[]))).await;
    assert!(!shelf.state.snapshot().books.last().unwrap().is_deliverable());
    let own = upload_ok(&mut operator, "Le mien", "", &epub("Le mien", None, &[])).await;
    assert!(shelf.state.snapshot().book(&own).unwrap().is_deliverable());
}

/// The blocklist recognises the identical file and the exact ISBN, or a publisher's prefix
/// the operator blocked beforehand — nothing cleverer, as the terms and mails say.
#[tokio::test]
async fn the_blocklist_matches_exact_files_isbns_and_prefixes_only() {
    let shelf = shelf().await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let original = epub("Texte entier", None, &[]);
    let book = upload_ok(&mut author, "Un", "", &original).await;
    uphold(&shelf, &mut operator, &book, &[]).await;
    operator.get("/moderation").await;
    for (value, status) in [
        ("978-2-07", StatusCode::SEE_OTHER),
        ("9782", StatusCode::UNPROCESSABLE_ENTITY),
        ("978-2-07-036002-5", StatusCode::UNPROCESSABLE_ENTITY),
        ("979-10-95546-00-9", StatusCode::SEE_OTHER),
    ] {
        let fields = [("action", "add"), ("value", value)];
        let reply = operator.post("/moderation/blocage", &fields).await;
        assert_eq!(reply.status, status, "{value}");
    }
    let mut refusal = async |file: &[u8]| {
        author.get("/livres/nouveau").await;
        author.upload(&OWN_WORK, ("x.epub", file)).await.header("x-ebc-refusal").to_owned()
    };
    assert_eq!(refusal(&original).await, "blocked_file");
    assert_eq!(refusal(&epub("X", Some(ISBN), &[])).await, "blocked_isbn", "by its prefix");
    assert_eq!(refusal(&epub("X", Some("9791095546009"), &[])).await, "blocked_isbn");
    assert_eq!(refusal(&epub("Texte entier.", None, &[])).await, "", "one character more");
    // The operator can lift a block.
    let fields = [("action", "remove"), ("kind", "isbn_prefix"), ("value", "978207")];
    assert_eq!(operator.post("/moderation/blocage", &fields).await.status, StatusCode::SEE_OTHER);
    assert_eq!(refusal(&epub("X", Some(ISBN), &[])).await, "");
}

/// Without a readable package document the ISBN cannot be checked: that is a refusal.
#[tokio::test]
async fn an_unreadable_package_document_is_refused() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let padded = epub(&format!("Un<!--{}-->", "x".repeat(1 << 20)), Some(ISBN), &[]);
    let reply = author.upload(&OWN_WORK, ("x.epub", &padded)).await;
    assert_eq!(reply.header("x-ebc-refusal"), "invalid_epub");
}

// ----- account state ------------------------------------------------------------------------

#[tokio::test]
async fn an_upload_in_flight_does_not_survive_the_closing_of_its_account() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    author.get("/compte").await;
    let csrf = author.csrf.clone().unwrap();
    let file = epub("En vol", None, &[]);
    let (sender, task, parts) = slow_upload(&author, &csrf, "En vol", &file);
    sender.send(parts[0].clone()).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(author.post("/compte/fermer", &[("confirm", "1")]).await.status, StatusCode::OK);
    sender.send(parts[1].clone()).await.unwrap();
    drop(sender);
    assert_eq!(task.await.unwrap(), StatusCode::FORBIDDEN);
    assert!(shelf.state.snapshot().books.is_empty() && shelf.store.blob_names().is_empty());
}

#[tokio::test]
async fn a_suspended_uploader_cannot_mint_codes_with_retry() {
    let shelf = shelf_with(|c| c.suspend_after_upheld = 1).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let kept = upload_ok(&mut author, "Gardé", "", &epub("Gardé", None, &[])).await;
    let noticed = upload_ok(&mut author, "Signalé", "", &epub("Signalé", None, &[])).await;
    *shelf.core.down.lock().unwrap() = true;
    author.get(&format!("/livres/{kept}")).await;
    author.post(&format!("/livres/{kept}/cadeaux"), &[("count", "3"), ("locale", "fr")]).await;
    *shelf.core.down.lock().unwrap() = false;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    uphold(&shelf, &mut operator, &noticed, &[]).await;
    let gift = shelf.state.snapshot().gifts[0].id.clone();
    author.get("/compte").await;
    let reply = author.post(&format!("/cadeaux/{gift}/reessayer"), &[]).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert!(shelf.core.gifts.lock().unwrap().is_empty());
}

// ----- rate limits hit only those who earn them ----------------------------------------------

/// Genuine requests of the core are never limited, nor counted: neither the claims of a
/// gift that is gone nor the noise of others makes other gifts undeliverable.
#[tokio::test]
async fn the_core_is_never_locked_out() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let good = upload_ok(&mut author, "Bon", "", &epub("Bon", None, &[])).await;
    let (good_order, good_core, _) = make_gift(&mut author, &good).await;
    let dead = upload_ok(&mut author, "Mort", "", &epub("Mort", None, &[])).await;
    let (dead_order, dead_core, _) = make_gift(&mut author, &dead).await;
    author.get(&format!("/livres/{dead}")).await;
    author.post(&format!("/livres/{dead}/supprimer"), &[]).await;
    for _ in 0..40 {
        let reply = link_request(&shelf, &dead_core, &dead_order, 1).await;
        assert_eq!(reply.status, StatusCode::GONE);
    }
    // Invented requests and links from the core's own network are limited, by themselves.
    let mut neighbour = Browser::at(&shelf, "198.51.100.200");
    let mut last = StatusCode::OK;
    for _ in 0..40 {
        neighbour.get(&format!("/f/{}/x.epub", "0".repeat(32))).await;
        last = neighbour.get("/api/ebc/link?ebc_gift=x").await.status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let path = download_path(&shelf, &good_core, &good_order).await;
    assert_eq!(neighbour.get(&path).await.status, StatusCode::OK, "a real link always works");
}

#[tokio::test]
async fn the_notice_form_is_not_a_way_to_write_to_somebody() {
    let shelf = shelf().await;
    let text = "URGENT votre compte sera fermé\nConfirmez ici : https://hameconnage.example/";
    for n in 0..8 {
        for _ in 0..10 {
            notice_from(&shelf, &format!("203.0.{n}.7"), text, "cible@exemple.org").await;
        }
    }
    let mails = shelf.mail.sent_to("cible@exemple.org");
    assert_eq!(mails.len(), 3, "a day's worth for one address");
    assert!(mails.iter().all(|m| !m.text.contains("hameconnage") && !m.text.contains("URGENT")));
    assert_eq!(shelf.state.snapshot().notices.len(), 80, "all recorded");
    // The operator is not flooded either: twenty one by one, the others in one mail.
    assert_eq!(shelf.mail.sent_to(OPERATOR).len(), 20);
    shelf.state.maintain().await;
    let digest = shelf.mail.sent_to(OPERATOR).pop().unwrap();
    assert!(digest.subject.starts_with("60 autres signalements"), "{}", digest.subject);
}

#[tokio::test]
async fn strangers_cannot_lock_somebody_out_of_sign_in() {
    let shelf = shelf_with(|c| c.rate_login_address_per_hour = 8).await;
    signed_in_at(&shelf, OPERATOR, "192.0.2.10").await;
    for n in 0..4 {
        for _ in 0..5 {
            Browser::at(&shelf, &format!("203.0.{n}.5")).ask_link(OPERATOR).await;
        }
    }
    let mails = shelf.mail.sent_to(OPERATOR).len();
    assert!(mails <= 9, "a bounded number of unwanted mails: {mails}");
    let page = Browser::at(&shelf, "192.0.2.99").ask_link(OPERATOR).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(shelf.mail.sent_to(OPERATOR).len(), mails + 1, "the usual network still works");
}

/// The notice form stays open to those who say who they are or name a book, whatever the
/// number of anonymous notices.
#[tokio::test]
async fn a_flood_of_anonymous_notices_does_not_close_the_form() {
    let shelf = shelf_with(|c| c.rate_notices_per_hour = 0).await;
    let mut last = StatusCode::OK;
    for _ in 0..501 {
        let fields = [
            ("category", "other"),
            ("location", "spam"),
            ("explanation", "spam"),
            ("exception", "1"),
            ("good_faith", "1"),
        ];
        last = Browser::new(&shelf).post("/signaler", &fields).await.status;
    }
    assert_eq!(last, StatusCode::SERVICE_UNAVAILABLE);
    let reply = notice_from(&shelf, "192.0.2.77", "un titre", "ayantdroit@exemple.fr").await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn one_account_cannot_hold_every_upload_place() {
    let shelf = shelf().await;
    // Not identified: refused before the body is read.
    let nobody = signed_in_at(&shelf, "pirate@exemple.fr", "203.0.113.5").await;
    let (_sender, task, _) = slow_upload(&nobody, "x", "x", b"x");
    assert_eq!(task.await.unwrap(), StatusCode::FORBIDDEN);
    // Identified: one at a time, the others in line without holding a shared place.
    let pirate = signed_in(&shelf, "pirate2@exemple.fr").await;
    let mut held = Vec::new();
    for _ in 0..6 {
        let (sender, task, parts) = slow_upload(&pirate, "x", "x", b"x");
        sender.send(parts[0].clone()).await.unwrap();
        held.push((sender, task));
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let reply = author.upload(&OWN_WORK, ("x.epub", &epub("Un", None, &[]))).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
}

#[tokio::test]
async fn gifts_are_bounded_per_account_and_per_book() {
    let shelf = shelf_with(|c| {
        c.max_gifts_per_day = 60;
        c.max_gifts_per_book = 70;
    })
    .await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    author.get(&format!("/livres/{book}")).await;
    let path = format!("/livres/{book}/cadeaux");
    let mut make =
        async |count: &str| author.post(&path, &[("count", count), ("locale", "fr")]).await.status;
    assert_eq!(make("50").await, StatusCode::OK);
    assert_eq!(make("11").await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(make("10").await, StatusCode::OK);
    shelf.clock.advance(DAY + 1);
    assert_eq!(make("11").await, StatusCode::TOO_MANY_REQUESTS, "the limit of the book");
    assert_eq!(make("10").await, StatusCode::OK);
    assert_eq!(shelf.state.snapshot().gifts.len(), 70);
}

/// One upload at a time per account: the quota holds, and a refused file is not kept.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_uploads_never_exceed_the_quota() {
    let sample = epub("Livre 0", None, &[]).len() as u64;
    let shelf = shelf_with(|c| c.account_quota_bytes = sample * 2 + 60).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    author.get("/compte").await;
    let csrf = author.csrf.clone().unwrap();
    let mut tasks = Vec::new();
    for n in 0..4 {
        let file = epub(&format!("Livre {n}"), None, &[]);
        let (sender, task, parts) = slow_upload(&author, &csrf, "Livre", &file);
        for part in parts {
            sender.send(part).await.unwrap();
        }
        tasks.push(task);
    }
    for task in tasks {
        let _ = task.await.unwrap();
    }
    assert_eq!(shelf.state.snapshot().books.len(), 2);
    assert_eq!(shelf.store.blob_names().len(), 2, "a refused upload left its file");
}

// ----- the operator ---------------------------------------------------------------------------

#[tokio::test]
async fn the_only_moderator_cannot_be_suspended_banned_or_closed() {
    let shelf = shelf_with(|c| c.mode = Mode::Own).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut moderating = signed_in(&shelf, OPERATOR).await;
    for title in ["Un", "Deux", "Trois"] {
        let book = upload_ok(&mut operator, title, "", &epub(title, None, &[])).await;
        uphold(&shelf, &mut moderating, &book, &[("false_declaration", "1")]).await;
        assert!(!shelf.state.snapshot().book(&book).unwrap().is_live(), "the book does go");
    }
    let page = operator.get("/compte").await.text();
    assert!(page.contains("id=\"operator-account\"") && !page.contains("id=\"close-form\""));
    let closed = operator.post("/compte/fermer", &[("confirm", "1")]).await;
    assert_eq!(closed.status, StatusCode::FORBIDDEN);
    assert_eq!(shelf.state.snapshot().accounts[0].status, AccountStatus::Active);
    assert_eq!(operator.get("/moderation").await.status, StatusCode::OK);
}

/// The configuration says who moderates, on every request.
#[tokio::test]
async fn a_former_operator_loses_the_moderation_pages_and_the_new_one_gets_them() {
    let dir = tempfile::tempdir().unwrap();
    let start = |operator: &str| {
        let mut config = Config::for_tests();
        config.operator_email = operator.to_owned();
        let mail = Arc::new(MemoryMailer::new());
        let clock = Arc::new(ManualClock::new(T0));
        let state = AppState::builder(config)
            .mailer(mail.clone())
            .clock(clock.clone())
            .store(Arc::new(FileStore::open(dir.path()).unwrap()))
            .build()
            .unwrap();
        (ebc_shelf::app(state.clone()), state, mail, clock)
    };
    let core = start_core(&Config::for_tests().partner_secret).await.1;
    let shelf_of = |(router, state, mail, clock)| Shelf {
        router,
        state,
        mail,
        clock,
        store: Arc::new(MemoryStore::new()),
        core: core.clone(),
    };
    let before = shelf_of(start("ancienne@etagere.test"));
    let cookies = signed_in(&before, "ancienne@etagere.test").await.cookies;
    signed_in(&before, "nouvelle@etagere.test").await;
    drop(before);
    let after = shelf_of(start("nouvelle@etagere.test"));
    let mut old = Browser::new(&after);
    old.cookies = cookies;
    assert_eq!(old.get("/compte").await.status, StatusCode::OK, "still an account");
    assert_eq!(old.get("/moderation").await.status, StatusCode::FORBIDDEN);
    let mut new = signed_in(&after, "nouvelle@etagere.test").await;
    assert_eq!(new.get("/moderation").await.status, StatusCode::OK);
}

/// `multi` mode is by invitation; the answer does not say who is invited.
#[tokio::test]
async fn only_invited_addresses_can_open_an_account() {
    let shelf = shelf_with(|c| {
        c.invitations = Invitations::Listed(vec![AUTHOR.to_owned()]);
    })
    .await;
    let stranger = Browser::new(&shelf).ask_link("pirate@exemple.fr").await;
    let invited = Browser::new(&shelf).ask_link(AUTHOR).await;
    assert_eq!((stranger.status, stranger.text()), (invited.status, invited.text()));
    assert!(shelf.mail.sent_to("pirate@exemple.fr").is_empty());
    assert_eq!(shelf.mail.sent_to(AUTHOR).len(), 1);
    signed_in(&shelf, OPERATOR).await;
}

// ----- forms and pages --------------------------------------------------------------------------

/// Another site cannot sign a visitor in to somebody else's account.
#[tokio::test]
async fn sign_in_links_are_only_used_from_the_shelfs_own_page() {
    let shelf = shelf().await;
    Browser::at(&shelf, "203.0.113.5").ask_link("pirate@exemple.fr").await;
    let link = link_in_mail(&shelf, "pirate@exemple.fr", "/connexion/");
    let mut victim = Browser::new(&shelf);
    victim.get("/connexion").await;
    let token = victim.csrf.clone().unwrap();
    for (headers, body) in [
        (vec![("origin", "null"), ("sec-fetch-site", "cross-site")], String::new()),
        (vec![("origin", "null")], format!("csrf={token}")),
        (vec![("sec-fetch-site", "cross-site")], format!("csrf={token}")),
        (vec![("origin", "https://evil.example")], format!("csrf={token}")),
        // An old browser that sends neither header: the token is missing.
        (vec![], String::new()),
        (vec![], "csrf=forged".to_owned()),
    ] {
        let mut request = victim
            .request("POST", &link)
            .header("content-type", "application/x-www-form-urlencoded");
        for (name, value) in &headers {
            request = request.header(*name, *value);
        }
        let reply = victim.send(request.body(Body::from(body)).unwrap()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{headers:?}");
        assert!(victim.session().is_none());
    }
    // The shelf's own form, as browsers send it.
    for headers in [
        vec![("origin", "http://127.0.0.1:8104"), ("sec-fetch-site", "same-origin")],
        vec![("origin", "null"), ("sec-fetch-site", "same-origin")],
    ] {
        victim.get("/connexion").await;
        let mut request = victim
            .request("POST", "/connexion")
            .header("content-type", "application/x-www-form-urlencoded");
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let token = victim.csrf.clone().unwrap();
        let body = encode(&[("email", AUTHOR), ("csrf", &token)]);
        let reply = victim.send(request.body(Body::from(body)).unwrap()).await;
        assert_eq!(reply.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn every_signed_in_form_needs_the_token_of_its_own_session() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, _, _) = make_gift(&mut author, &book).await;
    let mut pirate = signed_in(&shelf, "pirate@exemple.fr").await;
    pirate.get("/compte").await;
    let foreign = pirate.csrf.clone().unwrap();
    let before = shelf.state.snapshot();
    for path in [
        "/deconnexion".to_owned(),
        "/compte/identite".to_owned(),
        "/compte/fermer".to_owned(),
        format!("/livres/{book}/cadeaux"),
        format!("/livres/{book}/supprimer"),
        format!("/livres/{book}/exemplaires"),
        format!("/cadeaux/{gift}/annuler"),
        format!("/cadeaux/{gift}/nouveau-code"),
        format!("/cadeaux/{gift}/reessayer"),
        format!("/cadeaux/{gift}/code"),
        "/compte/decisions/n_1".to_owned(),
    ] {
        for token in ["", foreign.as_str()] {
            let fields = [("csrf", token), ("confirm", "1"), ("text", "x"), ("count", "1")];
            let reply = author.post(&path, &fields).await;
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
        }
    }
    assert_eq!(before, shelf.state.snapshot());
    let mut operator = signed_in(&shelf, OPERATOR).await;
    for path in ["/moderation/signalements/n_1", "/moderation/livres/b_1", "/moderation/blocage"] {
        let reply = operator.post(path, &[("csrf", foreign.as_str())]).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
    }
}

/// Another account reaches none of an author's books, gifts, cards, codes, decisions, nor
/// the moderation pages, and learns nothing from the answers.
#[tokio::test]
async fn other_accounts_reach_nothing() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, _, code) = make_gift(&mut author, &book).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let other = upload_ok(&mut author, "Deux", "", &epub("Deux", None, &[])).await;
    let notice = uphold(&shelf, &mut operator, &other, &[]).await;
    let mut pirate = signed_in(&shelf, "pirate@exemple.fr").await;
    for path in [
        format!("/livres/{book}"),
        format!("/cadeaux/{gift}/carte.pdf"),
        format!("/compte/decisions/{notice}"),
    ] {
        let reply = pirate.get(&path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!reply.text().contains(&code) && !reply.text().contains("autrice@"));
    }
    for path in ["/moderation".to_owned(), format!("/moderation/signalements/{notice}")] {
        assert_eq!(pirate.get(&path).await.status, StatusCode::FORBIDDEN, "{path}");
    }
    pirate.get("/compte").await;
    let before = shelf.state.snapshot();
    let one = [("count", "1"), ("locale", "fr")];
    for (path, fields) in [
        (format!("/livres/{book}/cadeaux"), one.to_vec()),
        (format!("/livres/{book}/supprimer"), vec![]),
        (format!("/livres/{book}/exemplaires"), vec![("mark", "1")]),
        (format!("/cadeaux/{gift}/annuler"), vec![]),
        (format!("/cadeaux/{gift}/nouveau-code"), vec![]),
        (format!("/cadeaux/{gift}/reessayer"), vec![]),
        (format!("/cadeaux/{gift}/code"), vec![]),
        (format!("/compte/decisions/{notice}"), vec![("text", "moi aussi")]),
        (
            format!("/moderation/signalements/{notice}"),
            vec![("decision", "reject"), ("statement", "x")],
        ),
        (format!("/moderation/livres/{book}"), vec![("decision", "refuse"), ("statement", "x")]),
        ("/moderation/blocage".to_owned(), vec![("action", "add"), ("value", ISBN)]),
        ("/moderation/reclamations/r_1".to_owned(), vec![("grant", "1"), ("answer", "x")]),
    ] {
        let reply = pirate.post(&path, &fields).await;
        assert!(
            matches!(reply.status, StatusCode::NOT_FOUND | StatusCode::FORBIDDEN),
            "{path}: {}",
            reply.status
        );
        assert!(!reply.text().contains(&code));
    }
    assert_eq!(before, shelf.state.snapshot());
    // The operator sees the book but cannot act on it as its owner, nor get its codes.
    let card = operator.get(&format!("/cadeaux/{gift}/carte.pdf")).await;
    assert_eq!(card.status, StatusCode::NOT_FOUND);
    let page = operator.get(&format!("/livres/{book}")).await.text();
    assert!(!page.contains(&format!("show-code-{gift}")));
    let shown = operator.post(&format!("/cadeaux/{gift}/code"), &[]).await;
    assert_eq!(shown.status, StatusCode::NOT_FOUND);
}

/// A hosted file is never rendered on the shelf's origin.
#[tokio::test]
async fn hosted_files_are_only_downloads() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.extend_from_slice(b"<html><script>alert(document.domain)</script></html>");
    let reply = author.upload(&OWN_WORK, ("x.html\"\r\nX-Evil: 1", &pdf)).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
    let book = reply.location().trim_start_matches("/livres/").to_owned();
    let (order, core_id, _) = make_gift(&mut author, &book).await;
    let path = download_path(&shelf, &core_id, &order).await;
    let file = Browser::new(&shelf).get(&path).await;
    assert_eq!(file.header("content-type"), "application/pdf");
    assert!(file.header("content-disposition").starts_with("attachment;"));
    assert_eq!(file.header("x-content-type-options"), "nosniff");
    assert!(file.header("content-security-policy").contains("default-src 'none'"));
    assert!(file.headers.get("x-evil").is_none());
    assert!(path.ends_with(".pdf"), "{path}");
}

/// The notifier's identity never reaches the uploader, and the reverse.
#[tokio::test]
async fn the_parties_of_a_notice_do_not_learn_each_others_identity() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un\r\nBcc: x@y.fr<b>", "", &epub("Un", None, &[])).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let notice = uphold(&shelf, &mut operator, &book, &[]).await;
    let page = author.get(&format!("/compte/decisions/{notice}")).await.text();
    let to_author: String = shelf.mail.sent_to(AUTHOR).iter().map(|m| m.text.clone()).collect();
    for text in [&page, &to_author] {
        assert!(!text.contains("Notifiante") && !text.contains("notifiant@exemple.fr"));
        assert!(!text.contains("ayant droit"), "the notifier's explanation is not forwarded");
    }
    assert!(!page.contains("<b>"));
    let to_notifier: String =
        shelf.mail.sent_to("notifiant@exemple.fr").iter().map(|m| m.text.clone()).collect();
    assert!(!to_notifier.contains("autrice@") && !to_notifier.contains("Jeanne Roy"));
    assert!(shelf.mail.sent().iter().all(|m| !m.subject.contains(['\r', '\n'])));
}

#[tokio::test]
async fn language_links_stay_on_the_shelf() {
    let shelf = shelf().await;
    let page = Browser::new(&shelf).get("//evil.example/connexion").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(!page.text().contains("href=\"//"));
    let request = Request::builder().uri("/").body(Body::empty()).unwrap();
    assert_eq!(read(shelf.router.clone().oneshot(request).await.unwrap()).await.status, 200);
}

async fn appeal_without_signing_in(shelf: &Shelf, email: &str) {
    let link = link_in_mail(shelf, email, "/decisions/");
    let mut anybody = Browser::at(shelf, "203.0.113.200");
    let reply = anybody.post(&link, &[("text", "C'est mon livre.")]).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
}

async fn grant_last_appeal(shelf: &Shelf, operator: &mut Browser<'_>) {
    let appeal = shelf.state.snapshot().appeals.last().unwrap().id.clone();
    operator.get("/moderation").await;
    let path = format!("/moderation/reclamations/{appeal}");
    let reply = operator.post(&path, &[("grant", "1"), ("answer", "Vous avez raison.")]).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
}

#[tokio::test]
async fn deleting_a_held_upload_does_not_count_as_an_acceptance() {
    let shelf = shelf_with(|c| c.review_first_upload = true).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let decoy = upload_ok(&mut author, "Brouillon", "", &epub("Brouillon", None, &[])).await;
    assert!(!shelf.state.snapshot().book(&decoy).unwrap().is_deliverable(), "held");
    author.get(&format!("/livres/{decoy}")).await;
    author.post(&format!("/livres/{decoy}/supprimer"), &[]).await;
    let next = upload_ok(&mut author, "Roman d'un autre", "", &epub("Roman", None, &[])).await;
    let deliverable = shelf.state.snapshot().book(&next).unwrap().is_deliverable();
    assert!(!deliverable, "nobody has accepted anything from this account");
}

#[tokio::test]
async fn a_refused_first_upload_does_not_count_as_an_acceptance() {
    let shelf = shelf_with(|c| c.review_first_upload = true).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let first = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    operator.get(&format!("/livres/{first}")).await;
    let fields = [("decision", "refuse"), ("statement", "Ce livre n'est pas de vous.")];
    let reply = operator.post(&format!("/moderation/livres/{first}"), &fields).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
    let next = upload_ok(&mut author, "Deux", "", &epub("Deux", None, &[])).await;
    assert!(!shelf.state.snapshot().book(&next).unwrap().is_deliverable());
}

#[tokio::test]
async fn a_lifted_ban_brings_books_back_as_they_were_held_ones_included() {
    let shelf = shelf().await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut books = Vec::new();
    for title in ["Un", "Deux", "Trois"] {
        books.push(upload_ok(&mut author, title, "", &epub(title, None, &[])).await);
    }
    let held =
        upload_ok(&mut author, "Prix Goncourt", ISBN, &epub("Goncourt", Some(ISBN), &[])).await;
    assert!(!shelf.state.snapshot().book(&held).unwrap().is_deliverable(), "a trade ISBN");
    for book in &books {
        uphold(&shelf, &mut operator, book, &[]).await;
    }
    appeal_without_signing_in(&shelf, AUTHOR).await;
    grant_last_appeal(&shelf, &mut operator).await;
    assert!(!shelf.state.snapshot().book(&held).unwrap().is_deliverable());
}

/// The contract with the core has ended; what must stop is told all the same.
#[tokio::test]
async fn a_creation_the_core_refuses_holds_back_no_suspension() {
    let stopped = Arc::new(AtomicBool::new(true));
    let calls: Arc<Mutex<Vec<String>>> = Arc::default();
    let (s, c) = (stopped.clone(), calls.clone());
    let core = Router::new().fallback(move |uri: Uri| {
        let (s, c) = (s.clone(), c.clone());
        async move {
            let path = uri.path().to_owned();
            c.lock().unwrap().push(path.clone());
            if path.ends_with("/gifts") && s.load(Ordering::SeqCst) {
                let error = serde_json::json!({ "error": { "code": "new_gifts_stopped", "message": "" } });
                return (StatusCode::FORBIDDEN, axum::Json(error)).into_response();
            }
            let code = GiftCode::from_payload(77).unwrap();
            axum::Json(serde_json::json!({ "id": "g_1", "code_display": code.grouped(), "claim_url": "http://core.test/k/x" })).into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, core).await.unwrap() });
    let shelf = shelf_with(|c| {
        c.core_url.clone_from(&base);
        c.core_public_url = base;
    })
    .await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let make = [("count", "1"), ("recipient", "Sacha"), ("locale", "fr")];
    author.get(&format!("/livres/{book}")).await;
    author.post(&format!("/livres/{book}/cadeaux"), &make).await;
    let pending = shelf.state.snapshot().gifts[0].id.clone();
    author.post(&format!("/cadeaux/{pending}/annuler"), &[]).await;
    stopped.store(false, Ordering::SeqCst);
    // One gift the core has, then the contract ends.
    shelf.state.maintain().await;
    let other = upload_ok(&mut author, "Deux", "", &epub("Deux", None, &[])).await;
    let second = {
        stopped.store(true, Ordering::SeqCst);
        author.get(&format!("/livres/{other}")).await;
        author.post(&format!("/livres/{other}/cadeaux"), &make).await;
        let id = shelf.state.snapshot().gifts.last().unwrap().id.clone();
        author.post(&format!("/cadeaux/{id}/annuler"), &[]).await;
        stopped.store(false, Ordering::SeqCst);
        make_gift(&mut author, &other).await.0
    };
    stopped.store(true, Ordering::SeqCst);
    uphold(&shelf, &mut operator, &other, &[]).await;
    for _ in 0..5 {
        shelf.clock.advance(3_600);
        shelf.state.maintain().await;
    }
    let gift = shelf.state.snapshot().gift(&second).unwrap().clone();
    let told = calls.lock().unwrap().iter().any(|p| p.ends_with("/suspend"));
    assert!(told && !gift.core_pending, "{:?}", gift.state);
}
