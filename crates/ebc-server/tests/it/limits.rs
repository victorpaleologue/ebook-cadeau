//! What one card, one visitor, one network or one partner can consume.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::common::*;
use axum::http::{Method, StatusCode};
use ebc_model::GiftCode;
use ebc_server::{FileStore, Store};
use serde_json::json;

/// A shop whose links live 20 s, so that a session has to ask for new ones.
async fn short_link_shop(now: Arc<AtomicI64>) -> (Receiver, Arc<AtomicUsize>) {
    let issued = Arc::new(AtomicUsize::new(0));
    let count = issued.clone();
    let shop = Receiver::start(move |request| {
        let host = request.headers["host"].to_str().unwrap().to_owned();
        let n = count.fetch_add(1, Ordering::SeqCst) + 1;
        let body = json!({ "download_url": format!("http://{host}/dl/copy-{n}.epub"),
            "expires_at": now.load(Ordering::SeqCst) + 20 });
        (StatusCode::OK, body.to_string().into_bytes())
    })
    .await;
    (shop, issued)
}

#[tokio::test]
async fn one_claim_gives_at_most_two_partner_links() {
    let h = Harness::new();
    let now = Arc::new(AtomicI64::new(T0));
    let (shop, issued) = short_link_shop(now.clone()).await;
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({})).await;
    let session =
        h.post_form(&format!("/k/{}/download", text(&gift, "code")), &[]).await.location();
    let mut urls = std::collections::BTreeSet::new();
    for step in 0..40 {
        let reply = h.get(&session).await;
        if step < 2 {
            urls.insert(reply.location());
        } else {
            assert_eq!(reply.status, StatusCode::GONE, "step {step}");
        }
        h.clock.advance(20);
        now.store(h.state.now(), Ordering::SeqCst);
    }
    assert_eq!((urls.len(), issued.load(Ordering::SeqCst)), (2, 2));
    // Both requests carried the number of the claim.
    for request in shop.requests() {
        assert_eq!(query_of(&request.path_and_query)["ebc_claim"], "1");
    }
}

/// Simultaneous visits of one session do not get past the limit either.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_visits_of_a_session_get_no_extra_link() {
    let h = Arc::new(Harness::new());
    let now = Arc::new(AtomicI64::new(T0));
    let (shop, issued) = short_link_shop(now.clone()).await;
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({})).await;
    let session =
        h.post_form(&format!("/k/{}/download", text(&gift, "code")), &[]).await.location();
    h.clock.advance(30);
    now.store(h.state.now(), Ordering::SeqCst);
    let visits = (0..20).map(|_| {
        let (h, session) = (h.clone(), session.clone());
        tokio::spawn(async move { h.get(&session).await.status })
    });
    for visit in visits.collect::<Vec<_>>() {
        visit.await.unwrap();
    }
    assert_eq!(issued.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_claims_never_exceed_the_limit() {
    for (asked, allowed) in [(json!({}), 5), (json!({ "max_claims": 1 }), 1)] {
        let h = Arc::new(Harness::new());
        let shop = start_shop().await;
        let gift = h.file_gift_at(&shop, "/ebc/file", asked).await;
        let code = text(&gift, "code");
        let claims = (0..40).map(|_| {
            let (h, code) = (h.clone(), code.clone());
            tokio::spawn(
                async move { h.post_form(&format!("/k/{code}/download"), &[]).await.status },
            )
        });
        let mut opened = 0;
        for claim in claims.collect::<Vec<_>>() {
            opened += u32::from(claim.await.unwrap() == StatusCode::SEE_OTHER);
        }
        assert_eq!(opened, allowed);
        assert_eq!(shop.requests().len(), allowed as usize, "the partner is not asked in vain");
    }
}

#[tokio::test]
async fn max_claims_is_the_partners_and_each_gift_may_ask_for_less() {
    let h = Harness::with(|c| {
        let mut shelf = shelf();
        shelf.policy.max_claims = 3;
        c.partners = vec![shelf];
    });
    let shop = start_shop().await;
    let body = |max: serde_json::Value| {
        json!({ "book": { "title": "Un" }, "max_claims": max,
            "delivery": { "type": "partner_file", "format": "epub", "url": shop.url("/ebc/file") } })
        .to_string()
    };
    for (max, expected) in [
        (json!(null), StatusCode::CREATED),
        (json!(3), StatusCode::CREATED),
        (json!(1), StatusCode::CREATED),
        (json!(0), StatusCode::UNPROCESSABLE_ENTITY),
        (json!(4), StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let reply = h.shelf(Method::POST, "/api/partner/v1/gifts", body(max.clone())).await;
        assert_eq!(reply.status, expected, "{max}");
    }
}

#[tokio::test]
async fn a_used_up_gift_is_reissued_with_new_claims_a_limited_number_of_times() {
    let h = Harness::new();
    let gift = h.file_gift(json!({ "max_claims": 2 })).await;
    let id = text(&gift, "id");
    let mut code = text(&gift, "code");
    let mut session = String::new();
    let reissue = format!("/api/partner/v1/gifts/{id}/reissue");
    for round in 1..=5 {
        for _ in 0..2 {
            session = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
        }
        let refused = h.post_form(&format!("/k/{code}/download"), &[]).await;
        assert_eq!(refused.status, StatusCode::GONE);
        let reissued = h.shelf(Method::POST, &reissue, "").await;
        assert_eq!(reissued.status, StatusCode::OK, "{round}: {}", reissued.text());
        // Nothing opened with the old card survives.
        assert_eq!(h.get(&session).await.status, StatusCode::NOT_FOUND);
        assert_eq!(h.get(&format!("/k/{code}")).await.status, StatusCode::GONE);
        code = text(&reissued.json(), "code");
    }
    let refused = h.shelf(Method::POST, &reissue, "").await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert!(refused.text().contains("reissue_limit"));
    let status = h.shelf(Method::GET, &format!("/api/partner/v1/gifts/{id}"), "").await.json();
    assert_eq!(
        (status["downloads"].as_u64(), status["reissues"].as_u64(), status["claims_left"].as_u64()),
        (Some(10), Some(5), Some(2))
    );
}

#[tokio::test]
async fn file_delivery_and_send_to_device_are_off_unless_enabled() {
    let sink = SmtpSink::start().await;
    let url = sink.url();
    let shop = start_shop().await;
    let delivery =
        json!({ "type": "partner_file", "format": "epub", "url": shop.url("/ebc/file") });
    let body = json!({ "book": { "title": "Un" }, "delivery": delivery }).to_string();
    // As registered without saying anything.
    let mut quiet = shelf();
    quiet.policy = ebc_server::PartnerPolicy::default();
    let h = Harness::with(|c| c.partners = vec![quiet]);
    let refused = h.shelf(Method::POST, "/api/partner/v1/gifts", body.clone()).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused.text().contains("delivery_not_enabled"));
    // Files enabled, sending not.
    let mut files = shelf();
    files.policy.send_to_device = false;
    let smtp = Some(url.clone());
    let h = Harness::with(|c| (c.partners, c.smtp_url) = (vec![files], smtp));
    let gift = h.shelf(Method::POST, "/api/partner/v1/gifts", body).await.json();
    let code = text(&gift, "code");
    assert!(!h.get(&format!("/k/{code}")).await.has_id("send-form"));
    let send = |h: Harness, code: String| async move {
        h.post_form(&format!("/k/{code}/send"), &[("device_email", "a@kindle.com")]).await.status
    };
    assert_eq!(send(h, code).await, StatusCode::CONFLICT);
    // Enabled for the partner, refused for this gift.
    let h = Harness::with(|c| c.smtp_url = Some(url));
    let gift = h.file_gift(json!({ "send_to_device": false })).await;
    let code = text(&gift, "code");
    assert!(!h.get(&format!("/k/{code}")).await.has_id("send-form"));
    assert_eq!(send(h, code).await, StatusCode::CONFLICT);
    assert!(sink.messages().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn few_files_are_held_at_once_and_a_gift_is_sent_three_times_a_day() {
    static NOW: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    let router = axum::Router::new().fallback(|request: axum::extract::Request| async move {
        let host = request.headers()["host"].to_str().unwrap().to_owned();
        if request.uri().path() == "/link" {
            return json!({ "download_url": format!("http://{host}/file") })
                .to_string()
                .into_bytes();
        }
        let now = NOW.fetch_add(1, Ordering::SeqCst) + 1;
        PEAK.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(200)).await;
        NOW.fetch_sub(1, Ordering::SeqCst);
        epub()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let smtp = SmtpSink::start().await;
    let smtp_url = smtp.url();
    let h = Arc::new(Harness::with(|c| c.smtp_url = Some(smtp_url)));
    let mut codes = Vec::new();
    for n in 0..20 {
        let body = json!({ "order_ref": format!("O-{n}"), "book": { "title": "Un" },
            "delivery": { "type": "partner_file", "format": "epub", "url": format!("http://{addr}/link") } });
        let made = h.shelf(Method::POST, "/api/partner/v1/gifts", body.to_string()).await;
        codes.push(text(&made.json(), "code"));
    }
    let send = |code: String, i: usize| {
        let h = h.clone();
        async move {
            let to = format!("liseuse{i}@kindle.com");
            h.post_form_with(
                &format!("/k/{code}/send"),
                &[("device_email", to.as_str())],
                &[("x-forwarded-for", format!("198.51.{i}.1").as_str())],
            )
            .await
        }
    };
    let all: Vec<_> =
        codes.iter().cloned().enumerate().map(|(i, code)| tokio::spawn(send(code, i))).collect();
    for one in all {
        let reply = one.await.unwrap();
        assert!(matches!(reply.status, StatusCode::OK | StatusCode::SERVICE_UNAVAILABLE));
        if reply.status == StatusCode::SERVICE_UNAVAILABLE {
            assert!(reply.has_header("retry-after"));
        }
    }
    assert!(PEAK.load(Ordering::SeqCst) <= 2, "{} files at once", PEAK.load(Ordering::SeqCst));
    // One gift, one address after the other: three a day.
    let code = codes[0].clone();
    let mut sent = 0;
    for i in 100..110 {
        sent += u32::from(send(code.clone(), i).await.status == StatusCode::OK);
    }
    assert!(sent <= 3, "{sent}");
}

#[tokio::test]
async fn one_device_address_receives_a_limited_number_of_files_whatever_the_gifts() {
    let smtp = SmtpSink::start().await;
    let smtp_url = smtp.url();
    let h = Harness::with(|c| c.smtp_url = Some(smtp_url));
    let shop = start_shop().await;
    for n in 0..15 {
        let gift =
            h.file_gift_at(&shop, "/ebc/file", json!({ "order_ref": format!("O-{n}") })).await;
        let path = format!("/k/{}/send", text(&gift, "code"));
        let client = format!("198.51.{n}.1");
        for address in ["liseuse@kindle.com", "Liseuse@Kindle.com"] {
            h.post_form_with(
                &path,
                &[("device_email", address)],
                &[("x-forwarded-for", client.as_str())],
            )
            .await;
        }
    }
    assert_eq!(smtp.messages().len(), 5);
    let claims = h.state.db.view(|db| db.gifts.values().map(|g| g.claims).sum::<u32>());
    assert_eq!(claims, 5, "a refused sending counts no claim");
}

#[tokio::test]
async fn failed_claims_stop_reaching_the_partner() {
    let h = Harness::new();
    let shop = start_shop().await;
    let gift = h.file_gift_at(&shop, "/ebc/refuse", json!({})).await;
    let path = format!("/k/{}/download", text(&gift, "code"));
    for n in 0..60 {
        let reply = h.post_form(&path, &[]).await;
        if n >= 10 {
            assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
            assert!(reply.has_header("retry-after"));
        }
    }
    assert_eq!(shop.requests().len(), 10);
    // Another gift of the same partner is not concerned.
    let other = h.file_gift_at(&shop, "/ebc/file", json!({})).await;
    let reply = h.post_form(&format!("/k/{}/download", text(&other, "code")), &[]).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn print_orders_and_storage_have_quotas() {
    let printer = Receiver::start(|_| {
        (StatusCode::CREATED, br#"{"order_id": "P-1", "status": "accepted"}"#.to_vec())
    })
    .await;
    let printer_url = printer.url("");
    let h = Harness::with(|c| {
        c.printer_url = Some(printer_url);
        let mut shelf = shelf();
        shelf.policy.print_copies_per_day = 25;
        shelf.policy.storage_bytes = 1_000;
        c.partners = vec![shelf];
    });
    let pdf = b"%PDF-1.7 card".to_vec();
    let sha = ebc_partner::sha256_hex(&pdf);
    let order = |gift: String, quantity: u32| {
        let (h, pdf, sha) = (&h, pdf.clone(), sha.clone());
        async move {
            let base = format!("/api/partner/v1/gifts/{gift}");
            let put = h.shelf(Method::PUT, &format!("{base}/card.pdf"), pdf).await;
            assert_eq!(put.status, StatusCode::OK, "{}", put.text());
            let body = json!({ "product": "card-poche", "pdf_sha256": sha, "quantity": quantity,
                "address": { "name": "N", "line1": "1 rue X", "postal_code": "69003", "city": "Lyon" } });
            h.shelf(Method::POST, &format!("{base}/print-orders"), body.to_string()).await
        }
    };
    let first = text(&h.file_gift(json!({})).await, "id");
    let second = text(&h.file_gift(json!({})).await, "id");
    assert_eq!(order(first.clone(), 11).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(order(first.clone(), 10).await.status, StatusCode::CREATED);
    assert_eq!(order(first.clone(), 10).await.status, StatusCode::CREATED);
    let over = order(second.clone(), 10).await;
    assert_eq!(over.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(over.json()["error"]["quota"], "print_copies_per_day");
    assert_eq!(order(first.clone(), 1).await.status, StatusCode::CREATED);
    let fourth = order(first, 1).await;
    assert!(fourth.text().contains("print_order_limit"), "{}", fourth.text());
    assert_eq!(printer.requests().len(), 3);
    // A day later the partner may print again.
    h.clock.advance(86_400);
    assert_eq!(order(second.clone(), 10).await.status, StatusCode::CREATED);
    let big = [b"%PDF-".to_vec(), vec![b'x'; 2_000]].concat();
    let refused =
        h.shelf(Method::PUT, &format!("/api/partner/v1/gifts/{second}/card.pdf"), big).await;
    assert_eq!(refused.json()["error"]["quota"], "storage_mb");
}

#[tokio::test]
async fn gifts_per_day_have_a_quota() {
    let h = Harness::with(|c| {
        let mut shelf = shelf();
        shelf.policy.gifts_per_day = 2;
        c.partners = vec![shelf];
    });
    h.file_gift(json!({})).await;
    h.file_gift(json!({})).await;
    let body = json!({ "book": { "title": "Un" }, "delivery": {
        "type": "partner_file", "format": "epub", "url": "http://127.0.0.1:1/f" } });
    let refused = h.shelf(Method::POST, "/api/partner/v1/gifts", body.to_string()).await;
    assert_eq!(refused.json()["error"]["quota"], "gifts_per_day");
}

#[tokio::test]
async fn waiting_webhooks_have_a_quota() {
    let h = Harness::with(|c| {
        // Nothing listens there.
        let mut store = partner(&["store.example"], Some("http://127.0.0.1:9/hook".to_owned()));
        store.policy.pending_webhooks = 3;
        c.partners = vec![store];
    });
    for n in 0..6 {
        let gift = h
            .partner_gift(
                json!({ "type": "reseller_redirect", "url": "https://store.example/a" }),
                json!({ "order_ref": format!("O-{n}") }),
            )
            .await;
        let path = format!("/api/partner/v1/gifts/{}/cancel", text(&gift, "id"));
        assert_eq!(h.partner(Method::POST, &path, "", &[]).await.status, StatusCode::OK);
    }
    assert_eq!(h.state.pending_webhooks(), 3);
}

#[tokio::test]
async fn a_licence_is_a_small_document_of_its_type_and_never_written_to_disk() {
    let dir = tempfile::tempdir().unwrap();
    let store: Arc<dyn Store> = Arc::new(FileStore::open(dir.path()).unwrap());
    let h = Harness::with_store(store, |_| {});
    let lcpl =
        json!({ "id": "l-1", "issued": "2026-11-12T00:00:00Z", "provider": "https://s.example",
        "encryption": {}, "links": [] })
        .to_string();
    let acsm =
        "\u{feff}<?xml version=\"1.0\"?>\n<fulfillmentToken xmlns=\"x\"><a/></fulfillmentToken>\n";
    let padded = format!("{}{}", lcpl, " ".repeat(70 * 1024));
    let cases: [(&str, Vec<u8>, StatusCode); 7] = [
        ("lcpl", lcpl.clone().into_bytes(), StatusCode::SEE_OTHER),
        ("acsm", acsm.as_bytes().to_vec(), StatusCode::SEE_OTHER),
        ("lcpl", epub(), StatusCode::BAD_GATEWAY),
        ("lcpl", acsm.as_bytes().to_vec(), StatusCode::BAD_GATEWAY),
        ("acsm", lcpl.into_bytes(), StatusCode::BAD_GATEWAY),
        ("lcpl", br#"{"id":"a book in disguise"}"#.to_vec(), StatusCode::BAD_GATEWAY),
        ("lcpl", padded.into_bytes(), StatusCode::BAD_GATEWAY),
    ];
    for (format, answer, expected) in cases {
        let served = answer.clone();
        let shop = Receiver::start(move |_| (StatusCode::OK, served.clone())).await;
        let delivery =
            json!({ "type": "reseller_licence", "format": format, "url": shop.url("/l") });
        let gift = h.file_gift_at(&shop, "/l", json!({ "delivery": delivery })).await;
        let reply = h.post_form(&format!("/k/{}/redeem", text(&gift, "code")), &[]).await;
        assert_eq!(reply.status, expected, "{format}: {}", String::from_utf8_lossy(&answer));
        if expected == StatusCode::SEE_OTHER {
            assert_eq!(h.get(&reply.location()).await.body.as_ref(), answer.as_slice());
        }
    }
    assert_eq!(std::fs::read_dir(dir.path().join("files")).unwrap().count(), 0);
    // Only the two licence formats exist.
    let shop = start_shop().await;
    let body = json!({ "book": { "title": "Un" },
        "delivery": { "type": "reseller_licence", "format": "epub", "url": shop.url("/l") } });
    let refused = h.shelf(Method::POST, "/api/partner/v1/gifts", body.to_string()).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn one_ipv6_allocation_does_not_switch_pairing_off() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let code = text(&gift, "code");
    for i in 0..500u32 {
        let client = format!("2001:db8:77:{:x}::1", (i / 10) << 8);
        let wrong = GiftCode::from_payload(u64::from(i) + 1).unwrap().compact();
        h.get_from(&format!("/k/{wrong}"), &client).await;
    }
    let pair = h.post_form(&format!("/k/{code}/pair"), &[]).await.text_of("pair-code");
    let honest =
        h.post_form_with("/e", &[("p", &pair)], &[("x-forwarded-for", "198.51.100.7")]).await;
    assert_eq!(honest.status, StatusCode::SEE_OTHER, "an honest reader is refused pairing");
}

/// Once the global budget is spent, pair codes (6 letters) are looked up for nobody; gift
/// codes (12 letters) stay budgeted per network, so that one attacker cannot lock every
/// recipient out (README, "Security notes").
#[tokio::test]
async fn when_the_global_budget_is_spent_pair_codes_rest_and_gift_codes_work() {
    let h = Harness::new();
    let code = text(&h.file_gift(json!({})).await, "code");
    let paired = h
        .post_form_with(&format!("/k/{code}/pair"), &[], &[("x-forwarded-for", "192.0.2.10")])
        .await;
    let pair = paired.text_of("pair-code");
    let wrong = |n: u64| GiftCode::from_payload(n).unwrap().compact();
    for i in 0..500u64 {
        let client = format!("10.{}.{}.1", i / 10 / 256, (i / 10) % 256);
        let _ = h.get_from(&format!("/k/{}", wrong(i + 1)), &client).await;
    }
    for i in 0..30u64 {
        let client = format!("2001:db{i:x}:1::1");
        let reply = h.get_from(&format!("/k/{}", wrong(10_000 + i)), &client).await;
        assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    }
    let submit = |client: &'static str| {
        let (h, pair) = (&h, pair.clone());
        async move {
            h.post_form_with("/e", &[("p", pair.as_str())], &[("x-forwarded-for", client)]).await
        }
    };
    assert_eq!(submit("2001:dead:1::1").await.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(h.state.db.view(|db| db.pairs.len()), 1, "the refused pair code was not consumed");
    let hit = h.get_from(&format!("/k/{code}"), "2001:dead:2::1").await.status;
    assert_eq!(hit, StatusCode::OK);
    h.clock.advance(601);
    assert_eq!(submit("2001:dead:1::1").await.status, StatusCode::SEE_OTHER);
}

/// The link cache never crosses gifts or sessions, whatever the interleaving.
#[tokio::test]
async fn links_are_never_mixed_between_gifts() {
    let h = Harness::new();
    let mut sessions = Vec::new();
    for n in 0..12 {
        let shop = Receiver::start(move |request| {
            let host = request.headers["host"].to_str().unwrap().to_owned();
            let link = json!({ "download_url": format!("http://{host}/book-{n}.epub"),
                "expires_at": T0 + if n % 2 == 0 { 5 } else { 300 } });
            (StatusCode::OK, link.to_string().into_bytes())
        })
        .await;
        let gift = h.file_gift_at(&shop, "/f", json!({ "order_ref": format!("O-{n}") })).await;
        let path = format!("/k/{}/download", text(&gift, "code"));
        for _ in 0..2 {
            sessions.push((n, h.post_form(&path, &[]).await.location()));
        }
    }
    sessions.reverse();
    for (n, session) in &sessions {
        let target = h.get(session).await.location();
        assert!(target.ends_with(&format!("/book-{n}.epub")), "{n}: {target}");
    }
}

/// One claim, one line in the log and one write; a card cannot keep the service busy.
#[tokio::test]
async fn a_button_pressed_again_and_again_is_one_claim() {
    let h = Harness::with(loopback);
    let gift = account_gift(&h, json!({})).await;
    let path = format!("/k/{}/redeem", text(&gift, "code"));
    let mut accepted = 0;
    for _ in 0..300 {
        accepted += u32::from(h.post_form(&path, &[]).await.status == StatusCode::SEE_OTHER);
    }
    let logged = events(&h).iter().filter(|l| l.event.event == "gift.redirected").count();
    assert!(accepted <= 30 && logged == 1, "{accepted} accepted, {logged} lines logged");
}

#[tokio::test]
async fn one_card_makes_a_limited_number_of_pair_codes() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let path = format!("/k/{}/pair", text(&gift, "code"));
    let mut accepted = 0;
    for _ in 0..200 {
        accepted += u32::from(h.post_form(&path, &[]).await.status == StatusCode::OK);
    }
    assert!(accepted <= 30, "{accepted}");
    assert_eq!(h.state.db.view(|db| db.pairs.len()), 1, "pressed again: the same code");
}

/// The card is reissued while the partner prepares the link of its old code.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_claim_under_way_dies_with_the_code_it_was_made_with() {
    let waiting = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let (w, r) = (waiting.clone(), release.clone());
    let shop = Receiver::start(move |request| {
        w.store(true, Ordering::SeqCst);
        while !r.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let host = request.headers["host"].to_str().unwrap();
        let link =
            json!({ "download_url": format!("http://{host}/dl/x.epub"), "expires_at": T0 + 300 });
        (StatusCode::OK, link.to_string().into_bytes())
    })
    .await;
    let h = Arc::new(Harness::new());
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({ "max_claims": 1 })).await;
    let (id, old) = (text(&gift, "id"), text(&gift, "code"));
    let thief = {
        let (h, path) = (h.clone(), format!("/k/{old}/download"));
        tokio::spawn(async move { h.post_form(&path, &[]).await })
    };
    while !waiting.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let reissued = h.shelf(Method::POST, &format!("{API}/gifts/{id}/reissue"), "").await;
    assert_eq!(reissued.status, StatusCode::OK);
    release.store(true, Ordering::SeqCst);
    let thief = thief.await.unwrap();
    let left = h.shelf(Method::GET, &format!("{API}/gifts/{id}"), "").await.json();
    assert_ne!(
        thief.status,
        StatusCode::SEE_OTHER,
        "claims left on the new card: {}",
        left["claims_left"]
    );
}

#[tokio::test]
async fn clients_behind_a_proxy_are_told_apart_with_or_without_a_port() {
    let h = Harness::new();
    for n in 0..10u64 {
        let code = ebc_model::GiftCode::from_payload(n + 1).unwrap().compact();
        h.get_from(&format!("/k/{code}"), "198.51.100.7:40000").await;
    }
    let gift = h.file_gift(json!({})).await;
    let other = h.get_from(&format!("/k/{}", text(&gift, "code")), "203.0.113.9:40001").await;
    assert_eq!(other.status, StatusCode::OK, "another visitor is locked out");
}

/// One partner cannot fill the store of used nonces of the others, nor ask without end.
#[tokio::test]
async fn requests_are_limited_partner_by_partner() {
    let h = Harness::with(|c| {
        c.partners = vec![partner(&["127.0.0.1"], None), shelf()];
        c.partners[1].policy.requests_per_minute = 5;
    });
    let path = "/api/partner/v1/blocks";
    for _ in 0..5 {
        assert_eq!(h.shelf(Method::GET, path, "").await.status, StatusCode::OK);
    }
    let refused = h.shelf(Method::GET, path, "").await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(refused.text().contains("requests_per_minute") && refused.has_header("retry-after"));
    assert_eq!(h.partner(Method::GET, path, "", &[]).await.status, StatusCode::OK);
    h.clock.advance(60);
    assert_eq!(h.shelf(Method::GET, path, "").await.status, StatusCode::OK);
}

/// Licences are a lane of their own, closed like the file lane.
#[tokio::test]
async fn the_licence_lane_is_off_unless_enabled() {
    let h = Harness::with(|c| {
        c.partners = vec![partner(&["127.0.0.1"], None)];
        c.partners[0].policy.reseller_licence = false;
    });
    let body = json!({ "book": { "title": "Un" }, "delivery":
        { "type": "reseller_licence", "format": "lcpl", "url": "http://127.0.0.1/l" } });
    let reply = h.partner_json(Method::POST, "/api/partner/v1/gifts", &body, &[]).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.text().contains("delivery_not_enabled"), "{}", reply.text());
}
