//! What a partner — and through it a publisher — can stop, see and take away.

use std::sync::Arc;

use crate::common::*;
use axum::body::Bytes;
use axum::http::{Method, StatusCode};
use ebc_partner::Signer;
use ebc_server::{CardRenderError, CardRenderer, CardRequest};
use serde_json::{Value, json};

const ISBN: &str = "9782070360024";

async fn post(h: &Harness, path: &str, body: Value) -> Reply {
    let body = if body.is_null() { String::new() } else { body.to_string() };
    h.shelf(Method::POST, &format!("/api/partner/v1/{path}"), body).await
}

async fn claim(h: &Harness, code: &str) -> StatusCode {
    h.post_form(&format!("/k/{code}/download"), &[]).await.status
}

#[tokio::test]
async fn suspension_is_reversible_ends_sessions_and_blames_nobody() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    let session = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let suspended = post(&h, &format!("gifts/{id}/suspend"), Value::Null).await.json();
    assert_eq!((&suspended["suspended"], &suspended["status"]), (&json!(true), &json!("redeemed")));
    let page = h.get(&format!("/k/{code}")).await;
    assert_page(&page, StatusCode::OK, "fr", &["gift-title", "suspended"]);
    assert!(!page.has_id("download") && !page.has_id("pair-start"));
    let said = page.text_of("suspended");
    assert!(said.contains("pour le moment") && said.contains("aide@etagere.example"), "{said}");
    assert_eq!(claim(&h, &code).await, StatusCode::FORBIDDEN);
    assert_eq!(h.get(&session).await.status, StatusCode::NOT_FOUND);
    let resumed = post(&h, &format!("gifts/{id}/resume"), Value::Null).await.json();
    assert_eq!(resumed["suspended"], false);
    assert_eq!(claim(&h, &code).await, StatusCode::SEE_OTHER);
    // Cancelling is for good.
    post(&h, &format!("gifts/{id}/cancel"), Value::Null).await;
    let refused = post(&h, &format!("gifts/{id}/resume"), Value::Null).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn an_isbn_or_a_publisher_is_blocked_at_once_and_an_urgent_block_suspends() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let code = text(&gift, "code");
    let session = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let create = || {
        let body = json!({ "book": { "title": "Le Horla", "isbn13": ISBN },
            "delivery": { "type": "partner_file", "format": "epub", "url": "http://127.0.0.1:1/f" } });
        post(&h, "gifts", body)
    };
    // A plain block stops new gifts only.
    let block =
        post(&h, "blocks", json!({ "isbn_prefix": "978-2-07", "reason": "fin de droits" })).await;
    assert_eq!(block.status, StatusCode::CREATED, "{}", block.text());
    let block = block.json();
    assert_eq!((&block["isbn_prefix"], &block["existing_gifts"]), (&json!("978207"), &json!(1)));
    let refused = create().await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused.text().contains("isbn_blocked"));
    assert_eq!(claim(&h, &code).await, StatusCode::SEE_OTHER);
    // The same block made urgent suspends them; the reason stays between us.
    let urgent =
        post(&h, "blocks", json!({ "isbn_prefix": "978207", "urgent": true })).await.json();
    assert_eq!(urgent["id"], block["id"], "the same block, changed");
    assert_eq!(claim(&h, &code).await, StatusCode::FORBIDDEN);
    assert_eq!(h.get(&session).await.status, StatusCode::NOT_FOUND);
    assert!(!h.get(&format!("/k/{code}")).await.text().contains("droits"));
    let listed = h.shelf(Method::GET, "/api/partner/v1/blocks", "").await.json();
    assert_eq!(listed["blocks"].as_array().unwrap().len(), 1);
    // Another partner is not concerned, nor can it lift the block.
    let theirs = h.partner(Method::GET, "/api/partner/v1/blocks", "", &[]).await.json();
    assert_eq!(theirs["blocks"], json!([]));
    let remove = format!("blocks/{}/remove", text(&block, "id"));
    let path = format!("/api/partner/v1/{remove}");
    assert_eq!(h.partner(Method::POST, &path, "", &[]).await.status, StatusCode::NOT_FOUND);
    // Lifted: everything is as before.
    assert_eq!(post(&h, &remove, Value::Null).await.status, StatusCode::OK);
    assert_eq!(claim(&h, &code).await, StatusCode::SEE_OTHER);
    assert_eq!(create().await.status, StatusCode::CREATED);
    for bad in [
        json!({}),
        json!({ "isbn": "9782070360025" }),
        json!({ "isbn_prefix": "978" }),
        json!({ "isbn_prefix": "12345" }),
        json!({ "isbn": ISBN, "isbn_prefix": "9782" }),
        json!({ "isbn": ISBN, "urgnet": true }),
    ] {
        let reply = post(&h, "blocks", bad.clone()).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

#[tokio::test]
async fn the_operators_blocklist_is_read_again_without_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocked.txt");
    std::fs::write(&path, "# nothing yet\n").unwrap();
    let list = path.clone();
    let h = Harness::with(|c| c.blocklist = Some(list));
    let code = text(&h.file_gift(json!({})).await, "code");
    std::fs::write(&path, format!("{ISBN} urgent\n")).unwrap();
    h.state.maintain().unwrap();
    assert_eq!(claim(&h, &code).await, StatusCode::FORBIDDEN);
    // A file that cannot be understood changes nothing.
    std::fs::write(&path, "Gallimard\n").unwrap();
    h.state.maintain().unwrap();
    assert_eq!(claim(&h, &code).await, StatusCode::FORBIDDEN);
    std::fs::write(&path, "").unwrap();
    h.state.maintain().unwrap();
    assert_eq!(claim(&h, &code).await, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn a_partner_that_stops_keeps_its_gifts_working() {
    let shop = start_shop().await;
    let h = Harness::new();
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({})).await;
    let code = text(&gift, "code");
    let next = |change: fn(&mut ebc_server::Partner)| {
        let db = h.state.db.view(Clone::clone);
        let next = Harness::with(|c| change(&mut c.partners[1]));
        next.state.db.update(|into| *into = db).unwrap();
        next
    };
    let stopped = next(|p| p.policy.new_gifts = false);
    let body = json!({ "book": { "title": "Un" },
        "delivery": { "type": "partner_file", "format": "epub", "url": "http://127.0.0.1:1/f" } });
    let refused = post(&stopped, "gifts", body).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert!(refused.text().contains("new_gifts_stopped"));
    assert_eq!(claim(&stopped, &code).await, StatusCode::SEE_OTHER);

    // Marked unavailable: said plainly, with whom to ask; it is not even contacted.
    let asked = shop.requests().len();
    let gone = next(|p| p.policy.unavailable = true);
    let page = gone.get(&format!("/k/{code}")).await;
    assert_page(&page, StatusCode::OK, "fr", &["gift-title", "partner-unavailable"]);
    let said = page.text_of("partner-unavailable");
    assert!(said.contains("Étagère") && said.contains("aide@etagere.example"), "{said}");
    assert!(!page.has_id("download"));
    assert_eq!(claim(&gone, &code).await, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(shop.requests().len(), asked);
    let claims = gone.state.db.view(|db| db.gifts[&text(&gift, "id")].claims);
    assert_eq!(claims, 0);

    // It serves its cards itself: scanned or typed, the code goes there.
    let moved = next(|p| p.successor_url = Some("http://127.0.0.1:1/cartes?x=1".to_owned()));
    for path in [format!("/k/{code}"), format!("/K/{code}"), format!("/k/{code}?device=kobo")] {
        let to = moved.get(&path).await.location();
        assert_eq!(to, format!("http://127.0.0.1:1/cartes?x=1&ebc_code={code}"));
    }
    assert!(moved.get("/").await.header("content-security-policy").contains("127.0.0.1"));
    // …but not a cancelled one.
    post(&moved, &format!("gifts/{}/cancel", text(&gift, "id")), Value::Null).await;
    assert_eq!(moved.get(&format!("/k/{code}")).await.status, StatusCode::GONE);
}

#[tokio::test]
async fn an_endpoint_that_keeps_failing_is_announced_on_the_page() {
    let h = Harness::new();
    let shop = start_shop().await;
    let refused = text(&h.file_gift_at(&shop, "/ebc/refuse", json!({})).await, "code");
    let good = text(&h.file_gift_at(&shop, "/ebc/file", json!({})).await, "code");
    // A gift the partner refuses (refunded, say) tells nothing about its other gifts.
    for _ in 0..3 {
        assert_eq!(claim(&h, &refused).await, StatusCode::BAD_GATEWAY);
    }
    assert!(!h.get(&format!("/k/{good}")).await.has_id("partner-failing"));
    let bad = text(&h.file_gift_at(&shop, "/ebc/file", json!({})).await, "code");
    shop.fail_first.store(3, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..3 {
        assert!(!h.get(&format!("/k/{good}")).await.has_id("partner-failing"));
        assert_eq!(claim(&h, &bad).await, StatusCode::BAD_GATEWAY);
    }
    let page = h.get(&format!("/k/{good}")).await;
    assert!(page.text_of("partner-failing").contains("aide@etagere.example"));
    assert!(page.has_id("download"), "one may still try");
    assert_eq!(claim(&h, &good).await, StatusCode::SEE_OTHER);
    assert!(!h.get(&format!("/k/{good}")).await.has_id("partner-failing"));
}

#[tokio::test]
async fn the_partner_lists_its_gifts_page_by_page_and_as_csv() {
    let h = Harness::new();
    let mut ids = Vec::new();
    for n in 0..5 {
        let sale = json!({ "order_ref": if n == 0 { "=1+1".to_owned() } else { format!("O-{n}") },
            "price_cents": 999, "currency": "EUR", "territory": "FR" });
        ids.push(text(&h.file_gift(sale).await, "id"));
        h.clock.advance(10);
    }
    let first = h.shelf(Method::GET, &format!("/api/partner/v1/gifts/{}", ids[0]), "").await.json();
    assert_eq!((&first["isbn13"], &first["price_cents"]), (&json!(ISBN), &json!(999)));
    let code = h.shelf(Method::GET, &format!("/api/partner/v1/gifts/{}/code", ids[0]), "").await;
    assert_eq!(claim(&h, &text(&code.json(), "code")).await, StatusCode::SEE_OTHER);
    post(&h, &format!("gifts/{}/cancel", ids[0]), Value::Null).await;

    let mut seen = Vec::new();
    let mut after = String::new();
    loop {
        let path = format!("/api/partner/v1/gifts?limit=2{after}");
        let page = h.shelf(Method::GET, &path, "").await.json();
        seen.extend(page["gifts"].as_array().unwrap().iter().map(|g| text(g, "id")));
        assert!(page["log_head"]["hash"].as_str().unwrap().len() == 64);
        match page["next"].as_str() {
            Some(next) => after = format!("&after={next}"),
            None => break,
        }
    }
    assert_eq!(seen, ids);
    let some = format!("/api/partner/v1/gifts?since={}&until={}", T0 + 10, T0 + 30);
    let some = h.shelf(Method::GET, &some, "").await.json();
    assert_eq!(some["gifts"].as_array().unwrap().len(), 2);

    let csv = h.shelf(Method::GET, "/api/partner/v1/gifts.csv", "").await;
    assert!(csv.header("content-type").starts_with("text/csv"));
    let csv = csv.text();
    let lines: Vec<&str> = csv.trim_end().split("\r\n").collect();
    assert_eq!(lines.len(), 6);
    let columns: Vec<&str> = lines[0].split(',').collect();
    let fields: Vec<&str> = lines[1].split(',').collect();
    let of = |name: &str| fields[columns.iter().position(|c| *c == name).unwrap()];
    assert_eq!(of("order_ref"), "'=1+1", "no spreadsheet formula");
    assert_eq!((of("status"), of("cancelled_after_claim")), ("cancelled", "true"));
    assert_eq!((of("price_cents"), of("currency"), of("territory")), ("999", "EUR", "FR"));
    for personal in ["Camille", "Sacha", "anniversaire"] {
        assert!(!csv.contains(personal));
    }
    for bad in ["?limit=x", "?after=x", "?sinse=3"] {
        let reply = h.shelf(Method::GET, &format!("/api/partner/v1/gifts{bad}"), "").await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn sale_information_is_checked() {
    let h = Harness::new();
    for bad in [
        json!({ "price_cents": 999 }),
        json!({ "price_cents": -1, "currency": "EUR" }),
        json!({ "price_cents": 999, "currency": "euro" }),
        json!({ "territory": "France" }),
        json!({ "valid_days": 0 }),
        json!({ "valid_days": 10, "expires_at": T0 + 100 }),
        json!({ "cover_credit": "a\nb" }),
    ] {
        let mut body = json!({ "book": { "title": "Un" },
            "delivery": { "type": "partner_file", "format": "epub", "url": "http://127.0.0.1:1/f" } });
        merge(&mut body, bad.clone());
        assert_eq!(post(&h, "gifts", body).await.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    }
}

#[tokio::test]
async fn a_validity_is_shown_ends_the_gift_and_appears_in_the_list() {
    let h = Harness::new();
    let gift = h.file_gift(json!({ "valid_days": 1826 })).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    let page = h.get(&format!("/k/{code}")).await;
    assert!(
        page.text_of("valid-until").contains("12 novembre 2031"),
        "{}",
        page.text_of("valid-until")
    );
    let status =
        || async { h.shelf(Method::GET, &format!("/api/partner/v1/gifts/{id}"), "").await.json() };
    assert_eq!(status().await["expires_at"], T0 + 1826 * 86_400);
    h.live(1826);
    assert_eq!(status().await["status"], "expired");
    let page = h.get(&format!("/k/{code}")).await;
    assert_page(&page, StatusCode::GONE, "fr", &["error"]);
    assert!(page.text_of("error").contains("date limite"));
    assert_eq!(claim(&h, &code).await, StatusCode::GONE);
}

#[tokio::test]
async fn names_are_forgotten_on_objection_and_the_gift_keeps_working() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    let card = format!("/api/partner/v1/gifts/{id}/card.pdf");
    h.shelf(Method::PUT, &card, "%PDF-1.7 (Camille)").await;
    let forgotten = post(&h, &format!("gifts/{id}/forget"), Value::Null).await;
    assert_eq!(forgotten.status, StatusCode::OK, "{}", forgotten.text());
    assert_eq!(forgotten.json()["personal_data_deleted_at"], T0);
    let stored = h.state.db.view(|db| serde_json::to_string(db).unwrap());
    for personal in ["Camille", "Sacha", "anniversaire"] {
        assert!(!stored.contains(personal), "{personal}");
    }
    assert!(h.state.db.view(|db| db.gifts[&id].card_pdf.is_none()));
    assert_eq!(claim(&h, &code).await, StatusCode::SEE_OTHER);
    assert_eq!(post(&h, &format!("gifts/{id}/forget"), Value::Null).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_typed_code_is_resolved_for_its_partner_only_and_not_for_ever() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let code = text(&gift, "code");
    for typed in
        [code.clone(), text(&gift, "code_display"), format!("https://ebk.example/k/{code}")]
    {
        let found = post(&h, "lookup", json!({ "code": typed })).await;
        assert_eq!(found.status, StatusCode::OK, "{}", found.text());
        assert_eq!(found.json()["id"], gift["id"]);
        assert!(!found.text().contains(&code));
    }
    let nonsense = post(&h, "lookup", json!({ "code": "Le Horla" })).await;
    assert_eq!(nonsense.status, StatusCode::UNPROCESSABLE_ENTITY);
    let wrong = |n: u64| ebc_model::GiftCode::from_payload(n).unwrap().compact();
    for n in 0..30 {
        let reply = post(&h, "lookup", json!({ "code": wrong(n + 1) })).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        post(&h, "lookup", json!({ "code": code })).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
}

/// Keeps the card requests it gets.
#[derive(Default)]
struct Recorder(std::sync::Mutex<Vec<CardRequest>>);

impl CardRenderer for Recorder {
    fn render(&self, request: &CardRequest) -> Result<Vec<u8>, CardRenderError> {
        self.0.lock().unwrap().push(request.clone());
        Ok(b"%PDF-1.7".to_vec())
    }
}

#[tokio::test]
async fn a_cover_comes_with_its_credit_and_can_be_withdrawn() {
    let recorder = Arc::new(Recorder::default());
    let clock = Arc::new(ebc_server::ManualClock::new(T0));
    let state = ebc_server::AppState::builder(test_config())
        .clock(clock.clone())
        .card_renderer(recorder.clone())
        .build()
        .unwrap();
    let h = Harness { app: ebc_server::app(state.clone()), state, clock };
    let gift = h.file_gift(json!({ "cover_rights": "print_licence" })).await;
    let base = format!("/api/partner/v1/gifts/{}", text(&gift, "id"));
    let png = [&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], &[0u8; 64][..]].concat();
    let sha256 = ebc_partner::sha256_hex(&png);
    let path = format!("{base}/cover?cover_credit=Illustration%20Z%C3%A9lie%20Exemple");
    let put = h.shelf(Method::PUT, &path, png.clone()).await;
    assert_eq!(put.json()["cover_credit"], "Illustration Zélie Exemple");
    let card = format!("{base}/card.pdf");
    let render = || h.shelf(Method::GET, &card, "");
    assert_eq!(render().await.status, StatusCode::OK);
    let last = || recorder.0.lock().unwrap().last().cloned().unwrap();
    assert!(last().cover.is_some());
    assert_eq!(last().cover_credit.as_deref(), Some("Illustration Zélie Exemple"));
    assert_eq!(
        h.shelf(Method::GET, &base, "").await.json()["cover_credit"],
        "Illustration Zélie Exemple"
    );

    let withdrawn = post(&h, "cover-withdrawals", json!({ "isbn": ISBN })).await.json();
    assert_eq!((&withdrawn["withdrawn"], &withdrawn["gifts"]), (&json!(true), &json!(1)));
    assert!(h.state.db.store().open_blob(&sha256).unwrap().is_none(), "the image is deleted");
    assert_eq!(render().await.status, StatusCode::OK);
    assert!(last().cover.is_none() && last().cover_credit.is_none(), "a typographic card");
    let again = h.shelf(Method::PUT, &format!("{base}/cover"), png.clone()).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert!(again.text().contains("cover_withdrawn"));
    post(&h, "cover-withdrawals", json!({ "isbn": ISBN, "lift": true })).await;
    assert_eq!(h.shelf(Method::PUT, &format!("{base}/cover"), png).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_event_log_tells_what_happened_to_a_gift() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    h.clock.advance(5);
    h.post_form_with(&format!("/k/{code}/download"), &[], &[("user-agent", UA_KOBO)]).await;
    h.post_form_with(&format!("/k/{code}/download"), &[], &[("user-agent", UA_PHONE)]).await;
    post(&h, &format!("gifts/{id}/reissue"), Value::Null).await;
    post(&h, &format!("gifts/{id}/cancel"), Value::Null).await;
    h.shelf(Method::GET, "/api/partner/v1/gifts.csv", "").await;
    let lines = events(&h);
    let names: Vec<&str> = lines.iter().map(|l| l.event.event.as_str()).collect();
    assert_eq!(
        names,
        [
            "gift.created",
            "gift.claimed",
            "gift.claimed",
            "gift.reissued",
            "gift.cancelled",
            "export"
        ]
    );
    let claims: Vec<_> = lines[1..3]
        .iter()
        .map(|l| (l.event.at, l.event.claim, l.event.device.as_deref()))
        .collect();
    assert_eq!(claims, [(T0 + 5, Some(1), Some("kobo")), (T0 + 5, Some(2), Some("mobile"))]);
    assert!(lines[..5].iter().all(|l| l.event.gift.as_deref() == Some(id.as_str())));
    // Who asked is recorded with the signed request.
    for index in [0, 3, 4] {
        let request = lines[index].event.request.as_ref().unwrap();
        assert_eq!(request.partner, SHELF_ID);
    }
}

#[tokio::test]
async fn blocks_exports_and_actions_reach_the_partners_own_gifts_only() {
    let h = Harness::with(loopback);
    let gift =
        h.file_gift(json!({ "book": { "title": "Le Horla", "isbn13": "9782070360024" } })).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    let session = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let blocks = json!({ "isbn": "9782070360024", "urgent": true });
    let own = h
        .shelf(
            Method::POST,
            &format!("{API}/blocks"),
            json!({ "isbn_prefix": "97899" }).to_string(),
        )
        .await
        .json();
    // The other partner: an urgent block and a cover withdrawal for the very same ISBN.
    for (path, body) in
        [("blocks", blocks), ("cover-withdrawals", json!({ "isbn": "9782070360024" }))]
    {
        let reply = h.partner_json(Method::POST, &format!("{API}/{path}"), &body, &[]).await;
        assert!(reply.status.is_success(), "{}", reply.text());
    }
    assert_eq!(h.get(&session).await.status, StatusCode::SEE_OTHER, "session untouched");
    for action in ["suspend", "resume", "forget", "cancel", "reissue"] {
        let reply = h.partner(Method::POST, &format!("{API}/gifts/{id}/{action}"), "", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{action}");
    }
    for path in [format!("gifts/{id}"), format!("gifts/{id}/code"), format!("gifts/{id}/card.pdf")]
    {
        let reply = h.partner(Method::GET, &format!("{API}/{path}"), "", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
    let remove = format!("{API}/blocks/{}/remove", text(&own, "id"));
    assert_eq!(h.partner(Method::POST, &remove, "", &[]).await.status, StatusCode::NOT_FOUND);
    let look =
        h.partner_json(Method::POST, &format!("{API}/lookup"), &json!({ "code": code }), &[]).await;
    assert_eq!(look.status, StatusCode::NOT_FOUND);
    for path in ["gifts", "gifts.csv", "blocks"] {
        let page = h.partner(Method::GET, &format!("{API}/{path}"), "", &[]).await.text();
        assert!(!page.contains(&id) && !page.contains(&text(&own, "id")), "{page}");
    }
    // A cursor made from the other partner's gift.
    let cursor = format!("{API}/gifts?after={}.{id}", T0 - 1);
    assert!(!h.partner(Method::GET, &cursor, "", &[]).await.text().contains(&id));
}

/// A French Excel cuts a quoted field at its semicolons.
#[tokio::test]
async fn the_csv_carries_no_formula_where_semicolons_separate_cells() {
    let h = Harness::with(loopback);
    let book = json!({ "title": "Un", "publisher": "Démo;=1+cmd|' /C calc'!A0;fin" });
    account_gift(&h, json!({ "book": book })).await;
    let csv = h.partner(Method::GET, &format!("{API}/gifts.csv"), "", &[]).await.text();
    let line = csv.lines().nth(1).unwrap();
    let cells: Vec<&str> = line.split(';').collect();
    assert!(!cells.iter().any(|c| c.starts_with(['=', '+', '-', '@'])), "{cells:?}");
}

/// After a leak of a partner's secret the log says which codes went with it.
#[tokio::test]
async fn reading_a_code_or_a_card_leaves_a_line_in_the_log() {
    let h = Harness::with(loopback);
    let id = text(&account_gift(&h, json!({})).await, "id");
    let before = events(&h).len();
    for path in ["code", "card.pdf"] {
        let reply = h.partner(Method::GET, &format!("{API}/gifts/{id}/{path}"), "", &[]).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
    }
    assert!(events(&h).len() > before);
}

#[tokio::test]
async fn an_urgent_block_of_the_operator_ends_open_sessions_and_is_logged() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_path_buf();
    let h = Harness::with(|c| c.blocklist = Some(path.clone()));
    let gift = h.file_gift(json!({})).await;
    let session =
        h.post_form(&format!("/k/{}/download", text(&gift, "code")), &[]).await.location();
    std::fs::write(&path, "9782070360024 urgent\n").unwrap();
    h.state.maintain().unwrap();
    let page = h.get(&format!("/k/{}", text(&gift, "code"))).await;
    assert!(page.has_id("suspended"));
    assert_ne!(h.get(&session).await.status, StatusCode::SEE_OTHER);
    // The log says since when, and until when.
    std::fs::write(&path, "").unwrap();
    h.state.maintain().unwrap();
    let logged: Vec<_> = events(&h)
        .into_iter()
        .filter(|line| line.event.event.starts_with("operator."))
        .map(|line| (line.event.event, line.event.isbn, line.event.detail))
        .collect();
    let isbn = Some("9782070360024".to_owned());
    let urgent = Some("urgent".to_owned());
    assert_eq!(
        logged,
        [
            ("operator.block_added".to_owned(), isbn.clone(), urgent.clone()),
            ("operator.block_removed".to_owned(), isbn, urgent),
        ]
    );
}

#[tokio::test]
async fn a_head_request_is_good_once_like_a_get() {
    let h = Harness::with(loopback);
    let path = format!("{API}/gifts");
    let signer = Signer::Shared(secret(PARTNER_SECRET));
    for expected in [StatusCode::OK, StatusCode::UNAUTHORIZED] {
        let who = (PARTNER_ID, T0, &[0xab; 16]);
        let reply = h.signed_with(&signer, who, Method::HEAD, &path, Bytes::new(), &[]).await;
        assert_eq!(reply.status, expected);
    }
}

/// What the operator does by hand: one gift, one cover, one notice.
#[tokio::test]
async fn the_operator_suspends_one_gift_withdraws_covers_and_removes_notices() {
    use ebc_server::operator::Command;
    let h = Harness::new();
    let gift = h.file_gift(json!({ "cover_rights": "print_licence" })).await;
    let (id, code) = (text(&gift, "id"), text(&gift, "code"));
    let session = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let obey = |command: Command| h.state.obey(&command);
    obey(Command::Suspend { gift: id.clone() }).unwrap();
    assert_eq!(h.get(&session).await.status, StatusCode::NOT_FOUND, "sessions end");
    // The partner cannot lift it.
    let resumed = h.shelf(Method::POST, &format!("{API}/gifts/{id}/resume"), "").await.json();
    assert_eq!(
        (&resumed["suspended"], &resumed["suspended_by"]),
        (&json!(true), &json!("operator"))
    );
    assert!(h.get(&format!("/k/{code}")).await.has_id("suspended"));
    obey(Command::Resume { gift: id.clone() }).unwrap();
    assert!(!h.get(&format!("/k/{code}")).await.has_id("suspended"));

    // A cover: by ISBN for every partner, whose own lift changes nothing; or of one gift.
    let cover = format!("{API}/gifts/{id}/cover");
    let png = include_bytes!("../../../../docs/samples/poche-home_a4-typographic-fr-1.png");
    let put = || h.shelf(Method::PUT, &cover, &png[..]);
    assert_eq!(put().await.status, StatusCode::OK);
    obey(Command::WithdrawCover { what: "978-2-07-036002-4".to_owned() }).unwrap();
    assert!(h.state.db.view(|db| db.gifts[&id].cover.is_none()));
    let lift = json!({ "isbn": "9782070360024", "lift": true }).to_string();
    h.shelf(Method::POST, &format!("{API}/cover-withdrawals"), lift).await;
    assert_eq!(put().await.status, StatusCode::CONFLICT);
    obey(Command::RestoreCover { isbn: "9782070360024".to_owned() }).unwrap();
    assert_eq!(put().await.status, StatusCode::OK);
    obey(Command::WithdrawCover { what: id.clone() }).unwrap();
    assert_eq!(put().await.status, StatusCode::CONFLICT);

    let form = [("location", "Le Horla"), ("explanation", "x"), ("good_faith", "1")];
    h.post_form("/signaler", &form).await;
    let notice = h.state.db.view(|db| db.notices.keys().next().unwrap().clone());
    obey(Command::RemoveNotice { notice: notice.clone() }).unwrap();
    assert!(h.state.db.view(|db| db.notices.is_empty()));
    for unknown in [
        Command::Suspend { gift: "g_404".to_owned() },
        Command::WithdrawCover { what: "g_404".to_owned() },
        Command::WithdrawCover { what: "9782070360025".to_owned() },
        Command::RemoveNotice { notice },
    ] {
        assert!(h.state.obey(&unknown).is_err(), "{unknown:?}");
    }
    let names: Vec<String> = events(&h).into_iter().map(|line| line.event.event).collect();
    for event in ["operator.suspended", "operator.resumed", "gift.cover_refused", "notice.removed"]
    {
        assert!(names.iter().any(|name| name == event), "{event}");
    }
}

/// A publisher gets the lines of its own books, without the store's order references.
#[tokio::test]
async fn an_extract_holds_one_publishers_books_and_nothing_of_the_stores() {
    let h = Harness::with(loopback);
    for (n, isbn) in ["9782070360024", "9782253004226"].into_iter().enumerate() {
        let book = json!({ "title": "Un", "isbn13": isbn });
        account_gift(&h, json!({ "book": book, "order_ref": format!("ORD-{n}") })).await;
    }
    let path = format!("{API}/gifts.csv?isbn_prefix=978-2-07");
    let csv = h.partner(Method::GET, &path, "", &[]).await.text();
    assert_eq!(csv.lines().count(), 2, "{csv}");
    assert!(csv.contains("9782070360024") && !csv.contains("ORD-") && !csv.contains("order_ref"));
    // The operator makes the same extract, when the store agreed.
    let by_hand = h.state.obey(&ebc_server::operator::Command::Extract {
        partner: PARTNER_ID.to_owned(),
        isbn: "978-2-07".to_owned(),
    });
    assert_eq!(by_hand.unwrap(), csv);
    let path = format!("{API}/gifts?isbn_prefix=9782253004226");
    let list = h.partner(Method::GET, &path, "", &[]).await.json();
    assert_eq!(list["gifts"].as_array().unwrap().len(), 1);
    assert!(list["gifts"][0].get("order_ref").is_none());
    let wrong = h.partner(Method::GET, &format!("{API}/gifts?isbn_prefix=123"), "", &[]).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
}
