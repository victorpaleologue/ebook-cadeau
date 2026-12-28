//! The partner API (`docs/api.md` §4): request signatures, idempotency, the redemption
//! redirect, fulfilment, webhooks, cover and card rendering.

use std::sync::{Arc, Mutex};

use crate::common::{
    API, Harness, PARTNER_ID, PARTNER_SECRET, Receiver, T0, UA_KOBO, UA_PHONE, account_gift,
    assert_page, fresh_nonce, genuine, loopback, partner, secret, signed_headers, text,
};
use axum::body::{Body, Bytes};
use axum::http::{Method, StatusCode};
use ebc_partner::{CoreInbox, Keyring, Purpose, Signer};
use ebc_server::{
    AppState, CardProfile, CardRenderError, CardRenderer, CardRequest, CoverRights, ManualClock,
    NoCardRenderer, RenderedCard, app,
};
use serde_json::json;

const STORE_URL: &str = "https://store.example/cadeau/activer";

fn redirect_harness() -> Harness {
    Harness::with(|c| c.partners = vec![partner(&["store.example"], None)])
}

fn redirect_delivery() -> serde_json::Value {
    json!({ "type": "reseller_redirect", "url": STORE_URL })
}

/// What a store sends, absent values included (empty strings, as the demo stores do).
fn gift_body(order_ref: &str) -> serde_json::Value {
    json!({
        "order_ref": order_ref,
        "book": { "title": "Madame Bovary", "isbn13": "", "contributors": [{"name": "Gustave Flaubert"}], "publisher": "", "language": "fr" },
        "giver_name": "Camille", "recipient_name": "Sacha", "message": "", "locale": "fr",
        "delivery": redirect_delivery(),
    })
}

/// The headers of a request signed by the store with its shared secret.
fn signed(
    with: &str,
    timestamp: i64,
    method: &Method,
    path: &str,
    body: &[u8],
) -> Vec<(&'static str, String)> {
    let signer = Signer::Shared(secret(with));
    let nonce = fresh_nonce();
    signed_headers(&signer, PARTNER_ID, "ebk.example", method, path, body, timestamp, &nonce)
}

fn as_refs<'a>(headers: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    headers.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

fn error_code(reply: &crate::common::Reply) -> String {
    let body = reply.json();
    assert!(body["error"]["message"].is_string(), "error envelope: {body}");
    body["error"]["code"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn requests_must_be_signed_by_a_known_partner_within_the_time_window() {
    let h = redirect_harness();
    let path = "/api/partner/v1/gifts";
    let body = Bytes::from(gift_body("ORD-1").to_string());
    let send = |timestamp: i64, secret: &'static str, sent: Bytes| {
        let (h, signed) = (&h, body.clone());
        async move {
            // The signature covers `signed`; `sent` is what actually travels.
            let headers =
                crate::partner_api::signed(secret, timestamp, &Method::POST, path, &signed);
            let headers = as_refs(&headers);
            h.call(Method::POST, path, &headers, Body::from(sent)).await
        }
    };

    // Good.
    let created = send(T0, PARTNER_SECRET, body.clone()).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    let gift = created.json();
    assert_eq!(gift["status"], "created");
    assert!(gift["id"].as_str().unwrap().starts_with("g_"));
    let code = gift["code"].as_str().unwrap();
    assert_eq!(gift["claim_url"], format!("https://ebk.example/k/{code}"));
    assert_eq!(gift["code_display"].as_str().unwrap().replace('-', ""), code);
    assert!(gift.get("manage_token").is_none(), "partners authenticate with their signature");

    // Wrong secret, tampered body.
    let wrong = send(T0, "another-secret-0123456789", body.clone()).await;
    assert_eq!(
        (wrong.status, error_code(&wrong).as_str()),
        (StatusCode::UNAUTHORIZED, "bad_signature")
    );
    let tampered = send(T0, PARTNER_SECRET, Bytes::from(gift_body("ORD-2").to_string())).await;
    assert_eq!(
        (tampered.status, error_code(&tampered).as_str()),
        (StatusCode::UNAUTHORIZED, "bad_signature")
    );

    // Stale and future timestamps, however well signed.
    for (skew, expected) in [(-301, "stale_timestamp"), (301, "stale_timestamp")] {
        let reply = send(T0 + skew, PARTNER_SECRET, body.clone()).await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::UNAUTHORIZED, expected),
            "{skew}"
        );
    }
    for skew in [-300, 300] {
        assert_eq!(
            send(T0 + skew, PARTNER_SECRET, body.clone()).await.status,
            StatusCode::CREATED,
            "{skew}"
        );
    }

    // Every header is needed, and has one shape.
    let good = signed(PARTNER_SECRET, T0, &Method::POST, path, &body);
    for (name, bad, code) in [
        ("x-ebc-partner", "", "malformed_signature"),
        ("x-ebc-partner", "nobody", "bad_signature"),
        ("x-ebc-key", "0000000000000000", "bad_signature"),
        ("x-ebc-timestamp", "soon", "malformed_signature"),
        ("x-ebc-timestamp", "+1794441600", "malformed_signature"),
        ("x-ebc-nonce", "short", "malformed_signature"),
        ("x-ebc-nonce", "another-nonce-0123456789", "bad_signature"),
        ("x-ebc-signature", "hmac-sha256=zz", "malformed_signature"),
        ("x-ebc-signature", &good[4].1["hmac-sha256=".len()..], "malformed_signature"),
    ] {
        let headers: Vec<(&str, &str)> = as_refs(&good)
            .into_iter()
            .map(|(n, v)| if n == name { (n, bad) } else { (n, v) })
            .filter(|(_, v)| !v.is_empty())
            .collect();
        let reply = h.call(Method::POST, path, &headers, Body::from(body.clone())).await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::UNAUTHORIZED, code),
            "{name}: {bad}"
        );
    }

    // The signature binds the method, the path and the query string.
    let id = gift["id"].as_str().unwrap();
    let status_path = format!("/api/partner/v1/gifts/{id}");
    assert_eq!(
        h.partner(Method::GET, &status_path, Bytes::new(), &[]).await.status,
        StatusCode::OK
    );
    let for_get = signed(PARTNER_SECRET, T0, &Method::GET, &status_path, b"");
    let headers = as_refs(&for_get);
    for (method, target) in [
        (Method::POST, format!("{status_path}/cancel")),
        (Method::GET, format!("{status_path}?x=1")),
        (Method::GET, format!("{status_path}/card.pdf")),
    ] {
        let reply = h.call(method, &target, &headers, Body::empty()).await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::UNAUTHORIZED, "bad_signature"),
            "{target}"
        );
    }
    // There is no creator API any more: nothing opens a gift without a signature.
    let sneaky = h
        .call(
            Method::GET,
            &format!("/api/v1/gifts/{id}"),
            &[("authorization", "Bearer x")],
            Body::empty(),
        )
        .await;
    assert_eq!(sneaky.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn idempotency_keys_replay_the_first_answer_and_refuse_a_different_body() {
    let h = redirect_harness();
    let path = "/api/partner/v1/gifts";
    let key = [("idempotency-key", "ORD-2026-000123/1")];
    let gifts = || h.state.db.view(|db| db.gifts.len());

    let first = h.partner_json(Method::POST, path, &gift_body("ORD-A"), &key).await;
    assert_eq!(first.status, StatusCode::CREATED);
    assert!(!first.has_header("idempotent-replayed"));
    // Same key, same body, later (new timestamp, new signature): the original answer.
    h.clock.advance(120);
    let replay = h.partner_json(Method::POST, path, &gift_body("ORD-A"), &key).await;
    assert_eq!(replay.status, StatusCode::CREATED);
    assert_eq!(replay.json(), first.json());
    assert_eq!(replay.header("idempotent-replayed"), "true");
    assert_eq!(gifts(), 1);
    // Same key, another body.
    let conflict = h.partner_json(Method::POST, path, &gift_body("ORD-B"), &key).await;
    assert_eq!(
        (conflict.status, error_code(&conflict).as_str()),
        (StatusCode::CONFLICT, "idempotency_conflict")
    );
    assert_eq!(gifts(), 1);
    // Another key: another gift, another code.
    let other = h
        .partner_json(
            Method::POST,
            path,
            &gift_body("ORD-A"),
            &[("idempotency-key", "ORD-2026-000123/2")],
        )
        .await;
    assert_ne!(other.json()["code"], first.json()["code"]);
    assert_eq!(gifts(), 2);
    // The same key on another route is another operation, not a conflict.
    let id = first.json()["id"].as_str().unwrap().to_owned();
    let cancelled = h
        .partner(Method::POST, &format!("/api/partner/v1/gifts/{id}/cancel"), Bytes::new(), &key)
        .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text());

    // Without a key, a byte-identical replay of a captured request (same nonce, same
    // signature) is answered from memory too: it cannot act twice.
    let body = Bytes::from(gift_body("ORD-C").to_string());
    let captured = signed(PARTNER_SECRET, T0 + 100, &Method::POST, path, &body);
    let once = h.call(Method::POST, path, &as_refs(&captured), body.clone()).await;
    let twice = h.call(Method::POST, path, &as_refs(&captured), body.clone()).await;
    assert_eq!((once.status, twice.status), (StatusCode::CREATED, StatusCode::CREATED));
    assert_eq!(once.json(), twice.json());
    assert_eq!(gifts(), 3);
    // A genuinely new request (another nonce) is a new gift, even in the same second.
    let later = h.partner_signed(Method::POST, path, body, &[], T0 + 100, PARTNER_SECRET).await;
    assert_ne!(later.json()["id"], once.json()["id"]);

    // A failed request is not remembered under its key: signed anew, it can be retried
    // once the cause is fixed.
    let retry_key = [("idempotency-key", "retry")];
    let mut bad = gift_body("ORD-D");
    bad["delivery"] = json!({ "type": "partner_file", "format": "mobi", "url": STORE_URL });
    let failed = h.partner_json(Method::POST, path, &bad, &retry_key).await;
    assert_eq!(
        (failed.status, error_code(&failed).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid_delivery")
    );
    let again = h.partner_json(Method::POST, path, &bad, &retry_key).await;
    assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!again.has_header("idempotent-replayed"));

    // Neither the database nor the remembered answers hold a clear code.
    let stored = h.state.db.view(|db| serde_json::to_string(db).unwrap());
    for reply in [&first, &other, &once] {
        let gift = reply.json();
        let (code, display) =
            (gift["code"].as_str().unwrap(), gift["code_display"].as_str().unwrap());
        assert!(!stored.contains(code) && !stored.contains(display), "a clear code was stored");
    }
    // Keys expire after a day.
    h.clock.advance(86_400);
    let expired = h
        .partner_json(
            Method::POST,
            path,
            &gift_body("ORD-A"),
            &[("idempotency-key", "ORD-2026-000123/2")],
        )
        .await;
    assert_ne!(expired.json()["id"], other.json()["id"]);
}

#[tokio::test]
async fn reseller_redirect_signs_the_hand_over_and_fulfilment_is_single_recipient() {
    let h = redirect_harness();
    let gift = h.partner_gift(redirect_delivery(), json!({})).await;
    let (id, code) =
        (gift["id"].as_str().unwrap().to_owned(), gift["code"].as_str().unwrap().to_owned());
    let status = || async {
        h.partner(Method::GET, &format!("/api/partner/v1/gifts/{id}"), Bytes::new(), &[])
            .await
            .json()
    };
    let doc = status().await;
    assert_eq!(
        (doc["status"].as_str(), doc["order_ref"].as_str(), doc["downloads"].as_u64()),
        (Some("created"), Some("ORD-2026-000123"), Some(0))
    );
    assert_eq!(doc["created_at"], T0);
    assert!(doc["redeemed_at"].is_null());

    // Every device class gets the same primary action: add to the store library.
    for agent in [UA_PHONE, UA_KOBO] {
        let page = h.get_as(&format!("/k/{code}"), agent).await;
        assert_page(
            &page,
            StatusCode::OK,
            "fr",
            &[
                "gift-title",
                "primary-action",
                "redeem",
                "other-ways",
                "device-chooser",
                "claim-count",
            ],
        );
        assert!(page.text_of("redeem").contains("Septante (démo)"));
        assert!(
            !page.has_id("download") && !page.has_id("pair-start") && !page.has_id("send-form")
        );
        // The browser may follow the redirect of this form to the store, and only there.
        assert!(
            page.header("content-security-policy")
                .contains("form-action 'self' https://store.example;")
        );
    }

    h.clock.advance(60);
    let location = h.post_form(&format!("/k/{code}/redeem"), &[]).await.location();
    let url = reqwest::Url::parse(&location).unwrap();
    assert_eq!(format!("{}://{}{}", url.scheme(), url.host_str().unwrap(), url.path()), STORE_URL);
    let query: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(query.len(), 5);
    assert_eq!(
        (query["ebc_gift"].as_str(), query["ebc_order"].as_str()),
        (id.as_str(), "ORD-2026-000123")
    );
    // The store's side: genuine, for this store, for 15 minutes.
    let inbox =
        CoreInbox::new(PARTNER_ID, STORE_URL, Keyring::new(secret(PARTNER_SECRET))).unwrap();
    let redirect = inbox.redirect(url.query().unwrap(), T0 + 60 + 900).unwrap();
    assert_eq!((redirect.gift_id.as_str(), redirect.timestamp), (id.as_str(), T0 + 60));
    assert!(inbox.redirect(url.query().unwrap(), T0 + 60 + 901).is_err());
    assert!(!location.contains(&code), "the code never travels to the store");
    let doc = status().await;
    assert_eq!(
        (doc["status"].as_str(), doc["redeemed_at"].as_i64()),
        (Some("redeemed"), Some(T0 + 60))
    );

    // File routes do not exist for this gift.
    for action in ["download", "pair", "send"] {
        assert_eq!(
            h.post_form(&format!("/k/{code}/{action}"), &[]).await.status,
            StatusCode::CONFLICT,
            "{action}"
        );
    }

    // The store confirms: once, idempotently; a second account is a conflict.
    let fulfilled = format!("/api/partner/v1/gifts/{id}/fulfilled");
    let invalid =
        h.partner_json(Method::POST, &fulfilled, &json!({ "account_ref": "" }), &[]).await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    let confirmed =
        h.partner_json(Method::POST, &fulfilled, &json!({ "account_ref": "acct-42" }), &[]).await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text());
    assert_eq!(confirmed.json()["status"], "fulfilled");
    h.clock.advance(5);
    let again =
        h.partner_json(Method::POST, &fulfilled, &json!({ "account_ref": "acct-42" }), &[]).await;
    assert_eq!(
        (again.status, again.json()["status"].as_str()),
        (StatusCode::OK, Some("fulfilled"))
    );
    let other =
        h.partner_json(Method::POST, &fulfilled, &json!({ "account_ref": "acct-43" }), &[]).await;
    assert_eq!(
        (other.status, error_code(&other).as_str()),
        (StatusCode::CONFLICT, "already_fulfilled")
    );
    let stored = h.state.db.view(|db| serde_json::to_string(db).unwrap());
    assert!(!stored.contains("acct-42"), "the account reference is kept only as a hash");

    // The gift page now only says the book is in an account, and links to the store.
    let page = h.get(&format!("/k/{code}")).await;
    assert_page(
        &page,
        StatusCode::OK,
        "fr",
        &["gift-title", "primary-action", "store-link", "claim-count"],
    );
    assert!(!page.has_id("redeem"));
    assert!(page.text_of("primary-action").contains("déjà dans une bibliothèque"));
    assert_eq!(page.attr_of("store-link", "href").as_deref(), Some("https://store.example/"));
    assert_eq!(page.attr_of("store-link", "rel").as_deref(), Some("noreferrer"));
    let late = h.post_form(&format!("/k/{code}/redeem"), &[]).await;
    assert_eq!(late.status, StatusCode::CONFLICT);
    assert!(!late.has_header("location"));
}

#[tokio::test]
async fn redirect_targets_come_from_the_allow_list_only() {
    let h = Harness::with(|c| {
        c.partners = vec![partner(&["store.example", "shop.example:8443"], None)]
    });
    let create = |url: &'static str, kind: &'static str| {
        let h = &h;
        async move {
            let mut body = gift_body("ORD-X");
            body["delivery"] = json!({ "type": kind, "url": url, "format": "lcpl" });
            h.partner_json(Method::POST, "/api/partner/v1/gifts", &body, &[]).await
        }
    };
    for url in [
        "https://store.example/a?b=c",
        "https://store.example:8080/",
        "https://shop.example:8443/x",
        "https://STORE.example/",
    ] {
        assert_eq!(create(url, "reseller_redirect").await.status, StatusCode::CREATED, "{url}");
    }
    let refused = [
        "https://evil.example/cadeau",
        "http://store.example/",
        "https://store.example.evil.example/",
        "https://evil.example/?next=https://store.example/",
        "https://store.example@evil.example/",
        "https://user:pass@store.example/",
        "https://shop.example/x",
        "https://shop.example:9000/x",
        "//store.example/x",
        "javascript:alert(1)",
        "ftp://store.example/x",
        "/cadeau/activer",
        "",
    ];
    for url in refused {
        for kind in ["reseller_redirect", "reseller_licence", "partner_file"] {
            let reply = create(url, kind).await;
            assert_eq!(
                reply.status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{kind} {url:?}: {}",
                reply.text()
            );
            assert_eq!(error_code(&reply), "redirect_host_not_allowed", "{url:?}");
        }
    }

    // There is no unsigned way to create a gift: the creator API and uploads are gone.
    for path in ["/api/v1/gifts", "/api/v1/uploads", "/api/partner/v1/uploads"] {
        let reply = h.call(Method::POST, path, &[], gift_body("ORD-Y").to_string()).await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::NOT_FOUND, "not_found")
        );
    }

    // If the partner later drops the host from its allow-list, existing gifts stop
    // redirecting there: the target is checked again when the button is pressed.
    let gift = h
        .partner_gift(
            json!({ "type": "reseller_redirect", "url": "https://shop.example:8443/x" }),
            json!({}),
        )
        .await;
    let mut config = h.state.config.clone();
    config.partners = vec![partner(&["store.example"], None)];
    let clock = Arc::new(ManualClock::new(T0));
    let narrowed = AppState::builder(config).clock(clock).build().unwrap();
    narrowed.db.update(|db| *db = h.state.db.view(Clone::clone)).unwrap();
    let narrowed = Harness { app: app(narrowed.clone()), state: narrowed, clock: h.clock.clone() };
    let reply =
        narrowed.post_form(&format!("/k/{}/redeem", gift["code"].as_str().unwrap()), &[]).await;
    assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
    assert!(!reply.has_header("location"));
}

#[tokio::test]
async fn webhooks_are_signed_retried_with_backoff_and_eventually_given_up() {
    let hooks = Receiver::start(|_| (StatusCode::NO_CONTENT, Vec::new())).await;
    let webhook_url = hooks.url("/hooks/ebc?shop=1");
    let shop = crate::common::start_shop().await;
    let shop_host = shop.host();
    let h = Harness::with(|c| {
        c.partners = vec![partner(&["nowhere.example", shop_host.as_str()], Some(webhook_url))];
        c.webhook.base_delay_ms = 10;
        c.webhook.max_delay_ms = 40;
        c.webhook.max_attempts = 4;
    });
    // A file the partner serves.
    let gift = h
        .partner_gift(
            json!({ "type": "partner_file", "format": "epub", "url": shop.url("/ebc/file") }),
            json!({}),
        )
        .await;
    let (id, code) =
        (gift["id"].as_str().unwrap().to_owned(), gift["code"].as_str().unwrap().to_owned());
    assert!(hooks.requests().is_empty(), "creation is not an event");

    // The receiver fails twice: each event is retried until it gets through.
    hooks.fail_first.store(2, std::sync::atomic::Ordering::SeqCst);
    h.clock.advance(30);
    let file = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    assert_eq!(h.get(&file).await.status, StatusCode::SEE_OTHER);
    let deliveries = hooks.wait_for(4).await;
    for _ in 0..200 {
        if h.state.pending_webhooks() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(h.state.pending_webhooks(), 0, "delivered events leave the outbox");
    assert_eq!(hooks.requests().len(), 4, "two events, two failed attempts in total");

    let mut events = std::collections::BTreeSet::new();
    for delivery in &deliveries {
        assert_eq!(delivery.method, "POST");
        assert_eq!(delivery.path_and_query, "/hooks/ebc?shop=1");
        assert_eq!(delivery.headers["x-ebc-partner"], PARTNER_ID);
        let evidence = genuine(delivery, Purpose::Webhook).expect("webhook signature (§4.4)");
        assert_eq!(evidence.timestamp, T0 + 30);
        assert!(genuine(delivery, Purpose::LinkRequest).is_none(), "good for nothing else");
        let event: serde_json::Value = serde_json::from_slice(&delivery.body).unwrap();
        assert_eq!(
            (event["gift_id"].as_str(), event["order_ref"].as_str(), event["at"].as_i64()),
            (Some(id.as_str()), Some("ORD-2026-000123"), Some(T0 + 30))
        );
        assert!(event["id"].as_str().unwrap().starts_with("evt_"));
        assert!(
            !delivery.body.windows(code.len()).any(|w| w == code.as_bytes()),
            "events never carry the code"
        );
        events.insert(event["event"].as_str().unwrap().to_owned());
    }
    assert_eq!(events.into_iter().collect::<Vec<_>>(), ["gift.downloaded", "gift.redeemed"]);

    // A second download is "downloaded" only; cancelling is "cancelled", once.
    let before = hooks.requests().len();
    h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let cancel = format!("/api/partner/v1/gifts/{id}/cancel");
    assert_eq!(
        h.partner(Method::POST, &cancel, Bytes::new(), &[]).await.json()["status"],
        "cancelled"
    );
    h.clock.advance(1);
    assert_eq!(
        h.partner(Method::POST, &cancel, Bytes::new(), &[]).await.json()["status"],
        "cancelled"
    );
    let deliveries = hooks.wait_for(before + 2).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let names: Vec<String> = hooks.requests()[before..]
        .iter()
        .map(|d| {
            serde_json::from_slice::<serde_json::Value>(&d.body).unwrap()["event"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(deliveries.len(), before + 2);
    assert!(
        names.contains(&"gift.downloaded".to_owned())
            && names.contains(&"gift.cancelled".to_owned()),
        "{names:?}"
    );
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(h.get(&format!("/k/{code}")).await.status, StatusCode::GONE);

    // A receiver that never recovers: four attempts, then the event is dropped.
    let gift = h
        .partner_gift(
            json!({ "type": "reseller_redirect", "url": "https://nowhere.example/" }),
            json!({}),
        )
        .await;
    let before = hooks.requests().len();
    hooks.fail_first.store(1_000, std::sync::atomic::Ordering::SeqCst);
    let cancel = format!("/api/partner/v1/gifts/{}/cancel", gift["id"].as_str().unwrap());
    assert_eq!(h.partner(Method::POST, &cancel, Bytes::new(), &[]).await.status, StatusCode::OK);
    hooks.wait_for(before + 4).await;
    for _ in 0..200 {
        if h.state.pending_webhooks() == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!((hooks.requests().len(), h.state.pending_webhooks()), (before + 4, 0));
}

/// A renderer that records what it was asked and returns a recognisable PDF.
#[derive(Default)]
struct RecordingRenderer(Mutex<Vec<CardRequest>>);

impl CardRenderer for RecordingRenderer {
    fn render(&self, request: &CardRequest) -> Result<Vec<u8>, CardRenderError> {
        self.0.lock().unwrap().push(request.clone());
        if request.cover.is_none() {
            return Err(CardRenderError::Unprocessable("a cover is needed".to_owned()));
        }
        Ok(b"%PDF-1.6 fake card".to_vec())
    }

    fn render_with_warnings(&self, request: &CardRequest) -> Result<RenderedCard, CardRenderError> {
        let pdf = self.render(request)?;
        // A professional card reports its warnings; one code a header could not carry is
        // dropped by the server.
        let warnings = match request.profile {
            CardProfile::Pro => vec![
                "dark_across_creases".to_owned(),
                "Bad\r\nInjected: yes".to_owned(),
                "cover_credit_missing".to_owned(),
            ],
            _ => Vec::new(),
        };
        Ok(RenderedCard { pdf, warnings })
    }
}

#[tokio::test]
async fn cover_and_card_rendering_through_the_renderer_seam() {
    let renderer = Arc::new(RecordingRenderer::default());
    let mut config = crate::common::test_config();
    config.partners = vec![partner(&["store.example"], None), {
        let mut other = partner(&[], None);
        other.id = "autre".to_owned();
        other
    }];
    let clock = Arc::new(ManualClock::new(T0));
    let state = AppState::builder(config)
        .clock(clock.clone())
        .card_renderer(renderer.clone())
        .build()
        .unwrap();
    let h = Harness { app: app(state.clone()), state, clock };

    let gift =
        h.partner_gift(json!({ "type": "reseller_redirect", "url": STORE_URL }), json!({})).await;
    let (id, code) = (gift["id"].as_str().unwrap(), gift["code"].as_str().unwrap());
    let card = format!("/api/partner/v1/gifts/{id}/card.pdf?format=poche&profile=home-a4");

    // Parameters are validated before anything is rendered.
    for bad in ["format=a4&profile=pro", "format=poche&profile=home", "format=../x"] {
        let reply = h
            .partner(
                Method::GET,
                &format!("/api/partner/v1/gifts/{id}/card.pdf?{bad}"),
                Bytes::new(),
                &[],
            )
            .await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::BAD_REQUEST, "invalid_parameter"),
            "{bad}"
        );
    }
    // Without a cover this renderer cannot compose the card.
    let no_cover = h.partner(Method::GET, &card, Bytes::new(), &[]).await;
    assert_eq!(
        (no_cover.status, error_code(&no_cover).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "card_unprocessable")
    );

    // The cover: an image the partner uploads (never a URL the server would fetch).
    let cover_path = format!("/api/partner/v1/gifts/{id}/cover");
    let png = [&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], &[0u8; 64][..]].concat();
    let not_image = h
        .partner(
            Method::PUT,
            &cover_path,
            "<svg onload=alert(1)/>",
            &[("content-type", "image/png")],
        )
        .await;
    assert_eq!(not_image.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let put = h
        .partner(
            Method::PUT,
            &cover_path,
            png.clone(),
            &[("content-type", "application/octet-stream")],
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text());
    assert_eq!(
        (put.json()["media_type"].as_str(), put.json()["size_bytes"].as_u64()),
        (Some("image/png"), Some(72))
    );

    let pdf = h.partner(Method::GET, &card, Bytes::new(), &[]).await;
    assert_eq!(pdf.status, StatusCode::OK, "{}", pdf.text());
    assert_eq!(pdf.header("content-type"), "application/pdf");
    assert_eq!(
        pdf.header("content-disposition"),
        "attachment; filename=\"carte-Madame-Bovary.pdf\""
    );
    assert_eq!(pdf.body.as_ref(), b"%PDF-1.6 fake card");
    // No warnings, no header.
    assert!(!pdf.has_header("x-ebc-card-warnings"));
    let request = renderer.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(request.code.compact(), code, "the card carries the code given at creation");
    assert_eq!(request.claim_url, format!("https://ebk.example/k/{code}"));
    assert_eq!(request.claim_url_qr, format!("HTTPS://EBK.EXAMPLE/K/{code}"));
    assert_eq!((request.format.as_str(), request.profile.as_str()), ("poche", "home-a4"));
    assert_eq!(
        (request.delivery_type, request.store_name.as_deref()),
        ("reseller_redirect", Some("Septante (démo)"))
    );
    assert_eq!(request.cover, Some((png.clone(), "image/png".to_owned())));
    assert_eq!(request.public_url, "https://ebk.example");
    // Nothing was declared about the cover: the renderer is told so (and must not print it).
    assert_eq!(request.cover_rights, CoverRights::None);
    assert_eq!(put.json()["cover_rights"], "none");

    // A card for a printer reports the composer's warnings as codes (`docs/api.md` §4.2).
    let pro = format!("/api/partner/v1/gifts/{id}/card.pdf?format=poche&profile=pro");
    let pro = h.partner(Method::GET, &pro, Bytes::new(), &[]).await;
    assert_eq!(pro.status, StatusCode::OK, "{}", pro.text());
    assert_eq!(pro.header("x-ebc-card-warnings"), "dark_across_creases, cover_credit_missing");

    // The rights basis is declared on the upload (in the signed path)…
    let declared = h
        .partner(Method::PUT, &format!("{cover_path}?cover_rights=print_licence"), png.clone(), &[])
        .await;
    assert_eq!(declared.status, StatusCode::OK, "{}", declared.text());
    assert_eq!(declared.json()["cover_rights"], "print_licence");
    h.partner(Method::GET, &card, Bytes::new(), &[]).await;
    let request = renderer.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(request.cover_rights, CoverRights::PrintLicence);
    // …it stays when the image is replaced without a new declaration…
    h.partner(Method::PUT, &cover_path, png.clone(), &[]).await;
    h.partner(Method::GET, &card, Bytes::new(), &[]).await;
    let request = renderer.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(request.cover_rights, CoverRights::PrintLicence);
    // …can be withdrawn, and anything else is refused without touching the gift.
    for bad in ["user_private_copy", "PRINT_LICENCE", "yes"] {
        let reply = h
            .partner(Method::PUT, &format!("{cover_path}?cover_rights={bad}"), png.clone(), &[])
            .await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid_cover_rights"),
            "{bad}"
        );
    }
    let withdrawn =
        h.partner(Method::PUT, &format!("{cover_path}?cover_rights=none"), png.clone(), &[]).await;
    assert_eq!(withdrawn.json()["cover_rights"], "none");
    // …or declared when the gift is created.
    let at_creation = h
        .partner_gift(
            json!({ "type": "reseller_redirect", "url": STORE_URL }),
            json!({ "order_ref": "ORD-RIGHTS", "cover_rights": "public_domain" }),
        )
        .await;
    let other_id = at_creation["id"].as_str().unwrap();
    h.partner(Method::PUT, &format!("/api/partner/v1/gifts/{other_id}/cover"), png, &[]).await;
    let other_card = format!("/api/partner/v1/gifts/{other_id}/card.pdf");
    h.partner(Method::GET, &other_card, Bytes::new(), &[]).await;
    let request = renderer.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(request.cover_rights, CoverRights::PublicDomain);
    let mut bad_body = gift_body("ORD-BAD-RIGHTS");
    bad_body["cover_rights"] = json!("whatever");
    let reply = h.partner_json(Method::POST, "/api/partner/v1/gifts", &bad_body, &[]).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid_cover_rights")
    );
    h.partner(Method::GET, &card, Bytes::new(), &[]).await;
    let request = renderer.0.lock().unwrap().last().cloned().unwrap();
    assert_eq!(
        (request.book.title.as_str(), request.giver_name.as_deref(), request.locale.code()),
        ("Madame Bovary", Some("Camille"), "fr")
    );

    // After a reissue the card carries the new code.
    let reissued = h
        .partner(Method::POST, &format!("/api/partner/v1/gifts/{id}/reissue"), Bytes::new(), &[])
        .await;
    assert_eq!(reissued.status, StatusCode::OK, "{}", reissued.text());
    let new_code = reissued.json()["code"].as_str().unwrap().to_owned();
    assert_ne!(new_code, code);
    assert_eq!(h.get(&format!("/k/{code}")).await.status, StatusCode::GONE);
    assert_eq!(h.get(&format!("/k/{new_code}")).await.status, StatusCode::OK);
    // A replay of a captured reissue request returns the same code instead of voiding it.
    let path = format!("/api/partner/v1/gifts/{id}/reissue");
    let captured = signed(PARTNER_SECRET, T0, &Method::POST, &path, b"");
    let once = h.call(Method::POST, &path, &as_refs(&captured), Body::empty()).await;
    let replay = h.call(Method::POST, &path, &as_refs(&captured), Body::empty()).await;
    assert_eq!(replay.json()["code"], once.json()["code"]);
    let new_code = replay.json()["code"].as_str().unwrap().to_owned();
    assert_eq!(h.get(&format!("/k/{new_code}")).await.status, StatusCode::OK);
    assert_eq!(h.partner(Method::GET, &card, Bytes::new(), &[]).await.status, StatusCode::OK);
    assert_eq!(renderer.0.lock().unwrap().last().unwrap().code.compact(), new_code);

    // Another partner sees none of this.
    for (method, path) in [
        (Method::GET, format!("/api/partner/v1/gifts/{id}")),
        (Method::GET, card.clone()),
        (Method::PUT, cover_path.clone()),
        (Method::POST, format!("/api/partner/v1/gifts/{id}/cancel")),
        (Method::POST, format!("/api/partner/v1/gifts/{id}/reissue")),
        (Method::POST, format!("/api/partner/v1/gifts/{id}/fulfilled")),
    ] {
        let body = if path.ends_with("fulfilled") {
            Bytes::from_static(b"{\"account_ref\":\"a\"}")
        } else {
            Bytes::new()
        };
        let signer = Signer::Shared(secret(PARTNER_SECRET));
        let nonce = fresh_nonce();
        let reply = h.signed_with(&signer, ("autre", T0, &nonce), method, &path, body, &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}: {}", reply.text());
    }
    assert_eq!(h.get(&format!("/k/{new_code}")).await.status, StatusCode::OK);
}

/// A valid PNG: a 200 × 320 px portrait "cover" in two flat colours.
#[cfg(feature = "card")]
fn cover_png() -> Vec<u8> {
    // About 300 ppi on the 100 mm wide cover box of a poche card: a professional card
    // refuses covers below 150 ppi.
    let (width, height) = (1200u32, 1920u32);
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for _ in 0..width {
            pixels.extend_from_slice(if y < 110 { &[178, 34, 52] } else { &[244, 236, 220] });
        }
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
    }
    out
}

/// With the cargo feature `card` (the default) `card.pdf` is the real card, composed by
/// `ebc-card`: typographic unless the partner declared a right to print its cover.
#[cfg(feature = "card")]
#[tokio::test]
async fn card_pdf_is_composed_by_ebc_card_and_prints_a_cover_only_with_declared_rights() {
    let h = redirect_harness();
    let gift = h.partner_gift(redirect_delivery(), json!({})).await;
    let id = gift["id"].as_str().unwrap();
    let card = |query: &str| format!("/api/partner/v1/gifts/{id}/card.pdf{query}");

    // Every documented format for the printer; the defaults are poche + pro.
    let default = h.partner(Method::GET, &card(""), Bytes::new(), &[]).await;
    assert_eq!(default.status, StatusCode::OK, "{}", default.text());
    assert_eq!(default.header("content-type"), "application/pdf");
    assert_eq!(
        default.header("content-disposition"),
        "attachment; filename=\"carte-Madame-Bovary.pdf\""
    );
    assert!(default.body.starts_with(b"%PDF-"));
    let poche_pro =
        h.partner(Method::GET, &card("?format=poche&profile=pro"), Bytes::new(), &[]).await;
    assert_eq!(poche_pro.body, default.body, "deterministic, and the defaults are poche + pro");
    for query in [
        "?format=a6&profile=pro",
        "?format=digest&profile=pro",
        "?format=a5&profile=pro",
        "?format=poche&profile=home-a4",
        "?format=a6&profile=home-letter",
    ] {
        let reply = h.partner(Method::GET, &card(query), Bytes::new(), &[]).await;
        assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.text());
        assert!(reply.body.starts_with(b"%PDF-") && reply.body != default.body, "{query}");
    }
    // An A5 card does not fit an A4 sheet: the request is the problem, not the server.
    let too_big =
        h.partner(Method::GET, &card("?format=a5&profile=home-a4"), Bytes::new(), &[]).await;
    assert_eq!(
        (too_big.status, error_code(&too_big).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "card_unprocessable")
    );

    // A cover without a declared basis is kept but not printed: the same typographic card.
    let cover_path = format!("/api/partner/v1/gifts/{id}/cover");
    let put = h.partner(Method::PUT, &cover_path, cover_png(), &[]).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text());
    let undeclared = h.partner(Method::GET, &card(""), Bytes::new(), &[]).await;
    assert_eq!(undeclared.body, default.body, "an undeclared cover never enters the print file");

    // Declared as licensed for print: the cover is on the card (the file embeds an image).
    let put = h
        .partner(Method::PUT, &format!("{cover_path}?cover_rights=print_licence"), cover_png(), &[])
        .await;
    assert_eq!(put.json()["cover_rights"], "print_licence");
    let with_cover = h.partner(Method::GET, &card(""), Bytes::new(), &[]).await;
    assert_eq!(with_cover.status, StatusCode::OK, "{}", with_cover.text());
    assert_ne!(with_cover.body, default.body);
    let has_image =
        |pdf: &[u8]| pdf.windows(14).any(|w| w == b"/Subtype /Image" || w == b"/Subtype/Image");
    assert!(has_image(&with_cover.body) && !has_image(&default.body));

    // The rights gate: a promotion-only licence prints (reduced) at home, never at a printer.
    h.partner(Method::PUT, &format!("{cover_path}?cover_rights=promo_all_media"), cover_png(), &[])
        .await;
    let refused = h.partner(Method::GET, &card("?profile=pro"), Bytes::new(), &[]).await;
    assert_eq!(
        (refused.status, error_code(&refused).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "cover_rights_refused"),
        "{}",
        refused.text()
    );
    let at_home = h.partner(Method::GET, &card("?profile=home-a4"), Bytes::new(), &[]).await;
    assert_eq!(at_home.status, StatusCode::OK, "{}", at_home.text());

    // A declared cover that is not a decodable image is the partner's problem (422).
    let truncated =
        [&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a][..], &[0u8; 64][..]].concat();
    h.partner(Method::PUT, &format!("{cover_path}?cover_rights=print_licence"), truncated, &[])
        .await;
    let broken = h.partner(Method::GET, &card(""), Bytes::new(), &[]).await;
    assert_eq!(
        (broken.status, error_code(&broken).as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "card_unprocessable")
    );
}

#[tokio::test]
async fn card_pdf_answers_501_without_a_renderer() {
    let mut config = crate::common::test_config();
    config.partners = vec![partner(&["store.example"], None)];
    let clock = Arc::new(ManualClock::new(T0));
    let state = AppState::builder(config)
        .clock(clock.clone())
        .card_renderer(Arc::new(NoCardRenderer))
        .build()
        .unwrap();
    let h = Harness { app: app(state.clone()), state, clock };
    let gift = h.partner_gift(redirect_delivery(), json!({})).await;
    let path = format!(
        "/api/partner/v1/gifts/{}/card.pdf?format=a6&profile=pro",
        gift["id"].as_str().unwrap()
    );
    let reply = h.partner(Method::GET, &path, Bytes::new(), &[]).await;
    assert_eq!(
        (reply.status, error_code(&reply).as_str()),
        (StatusCode::NOT_IMPLEMENTED, "not_implemented")
    );
    let missing =
        h.partner(Method::GET, "/api/partner/v1/gifts/g_nope/card.pdf", Bytes::new(), &[]).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn failed_authentications_are_budgeted_per_network_and_genuine_requests_pass() {
    let h = Harness::with(|c| c.rate_partner_fail_per_10min = 3);
    let forged = |client: &'static str| {
        let h = &h;
        async move {
            let card = "/api/partner/v1/gifts/g_00000000000000000000000000000000/card.pdf";
            let wrong = "mauvais-secret-0123456789";
            let signed = signed(wrong, T0, &Method::PUT, card, b"%PDF-1.7 a card");
            let mut headers = as_refs(&signed);
            headers.push(("x-forwarded-for", client));
            h.call(Method::PUT, card, &headers, &b"%PDF-1.7 a card"[..]).await
        }
    };
    // Well-formed but wrong signatures: 401, and the body stays unread.
    for _ in 0..3 {
        let reply = forged("198.51.100.7").await;
        assert_eq!(
            (reply.status, error_code(&reply).as_str()),
            (StatusCode::UNAUTHORIZED, "bad_signature")
        );
    }
    // The network's budget is spent.
    let blocked = forged("198.51.100.8").await;
    assert_eq!(
        (blocked.status, error_code(&blocked).as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "rate_limited")
    );
    assert!(blocked.has_header("retry-after"));
    // A genuine request is answered all the same, though it comes from that network: a
    // neighbour at the same hosting company cannot lock a store out.
    let path = "/api/partner/v1/gifts/g_1";
    let own = [("x-forwarded-for", "198.51.100.9")];
    let neighbour = h.partner(Method::GET, path, Bytes::new(), &own).await;
    assert_eq!(neighbour.status, StatusCode::NOT_FOUND);
    // Other networks have their own budget.
    assert_eq!(forged("203.0.113.9").await.status, StatusCode::UNAUTHORIZED);
    let genuine = h
        .partner(
            Method::GET,
            "/api/partner/v1/gifts/g_00000000000000000000000000000000",
            Bytes::new(),
            &[],
        )
        .await;
    assert_eq!(genuine.status, StatusCode::NOT_FOUND);
    // Genuine headers in front of another body are refused too.
    let card = "/api/partner/v1/gifts/g_1/card.pdf";
    let other = signed(PARTNER_SECRET, T0, &Method::PUT, card, b"%PDF-1.7 another");
    let reply = h.call(Method::PUT, card, &as_refs(&other), &b"%PDF-1.7 a card"[..]).await;
    assert_eq!(error_code(&reply), "bad_signature");
    // And the window slides.
    h.clock.advance(600);
    let later = h
        .partner_signed(
            Method::GET,
            "/api/partner/v1/gifts/g_1",
            Bytes::new(),
            &[("x-forwarded-for", "198.51.100.7")],
            T0 + 600,
            PARTNER_SECRET,
        )
        .await;
    assert_eq!(later.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_nonce_is_good_for_one_request() {
    let h = redirect_harness();
    let gift = h.partner_gift(redirect_delivery(), json!({})).await;
    let id = gift["id"].as_str().unwrap().to_owned();
    let cancel = format!("/api/partner/v1/gifts/{id}/cancel");
    let captured = signed(PARTNER_SECRET, T0, &Method::POST, &cancel, b"");
    let upper = {
        let mut copy = captured.clone();
        copy[4].1 = copy[4].1.replace(char::is_lowercase, "~");
        let digits = captured[4].1["hmac-sha256=".len()..].to_ascii_uppercase();
        copy[4].1 = format!("hmac-sha256={digits}");
        copy
    };
    let send = |signed: Vec<(&'static str, String)>, key: Option<&'static str>| {
        let (h, cancel) = (&h, cancel.clone());
        async move {
            let mut headers = as_refs(&signed);
            headers.extend(key.map(|key| ("idempotency-key", key)));
            h.call(Method::POST, &cancel, &headers, Body::empty()).await
        }
    };
    let first = send(captured.clone(), Some("k-1")).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text());
    assert!(!first.has_header("idempotent-replayed"));
    // Whatever unsigned header or hex case the copy carries, it is the same request.
    for (signed, key) in
        [(captured.clone(), None), (captured.clone(), Some("k-2")), (upper, Some("k-1"))]
    {
        let replay = send(signed, key).await;
        assert_eq!(replay.status, StatusCode::OK);
        assert_eq!(replay.header("idempotent-replayed"), "true");
        assert_eq!(replay.json(), first.json());
    }
    // The same nonce signed for something else is not a retry.
    let signer = Signer::Shared(secret(PARTNER_SECRET));
    let nonce = fresh_nonce();
    let send = |method: Method, path: String| {
        let (h, signer) = (&h, &signer);
        async move {
            h.signed_with(signer, (PARTNER_ID, T0, &nonce), method, &path, Bytes::new(), &[]).await
        }
    };
    assert_eq!(send(Method::POST, cancel.clone()).await.status, StatusCode::OK);
    let reused = send(Method::POST, format!("{cancel}?x=1")).await;
    assert_eq!(
        (reused.status, error_code(&reused).as_str()),
        (StatusCode::UNAUTHORIZED, "replayed")
    );
    // Reading requests are single-use too: a captured card.pdf request shows nothing.
    let nonce = fresh_nonce();
    let status = format!("/api/partner/v1/gifts/{id}");
    for expected in [StatusCode::OK, StatusCode::UNAUTHORIZED] {
        let reply = h
            .signed_with(&signer, (PARTNER_ID, T0, &nonce), Method::GET, &status, Bytes::new(), &[])
            .await;
        assert_eq!(reply.status, expected);
    }
    // Nonces are kept only while the timestamp could still pass the window check.
    let nonces = |h: &Harness| {
        h.state.db.view(|db| db.idempotency.keys().filter(|k| k.contains("\nnonce:")).count())
    };
    assert_eq!(nonces(&h), 3, "the creation and the two cancellations");
    h.clock.advance(601);
    h.state.maintain().unwrap();
    assert_eq!(nonces(&h), 0);
}

#[tokio::test]
async fn a_registered_public_key_replaces_the_shared_secret_and_leaves_evidence() {
    use ebc_partner::SigningKey;
    let key = SigningKey::generate(&[7; 32]).unwrap();
    let public = key.public_key();
    let h = Harness::with(|c| {
        let mut store = partner(&["store.example"], None);
        store.public_keys = vec![public];
        c.partners = vec![store];
    });
    let path = "/api/partner/v1/gifts";
    let body = Bytes::from(gift_body("ORD-1").to_string());
    // What the core's own partners file contains is of no use against the partner.
    let shared = h.partner(Method::POST, path, body.clone(), &[]).await;
    assert_eq!(
        (shared.status, error_code(&shared).as_str()),
        (StatusCode::UNAUTHORIZED, "wrong_signature_type")
    );
    let nonce = fresh_nonce();
    let signer = Signer::Ed25519(key);
    let made = h
        .signed_with(&signer, (PARTNER_ID, T0, &nonce), Method::POST, path, body.clone(), &[])
        .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text());
    // The signed order is kept with the gift and can be checked by anybody.
    let id = made.json()["id"].as_str().unwrap().to_owned();
    let evidence = h.state.db.view(|db| db.gifts[&id].created_by.clone()).unwrap();
    assert!(evidence.proves(&public));
    assert_eq!(evidence.body_sha256, ebc_partner::sha256_hex(&body));
    assert_eq!((evidence.method.as_str(), evidence.path_and_query.as_str()), ("POST", path));
}

/// The author of a cover is named in full, and the cover is not cropped.
#[cfg(feature = "card")]
#[tokio::test]
async fn a_credit_of_200_characters_is_printed_whole_on_every_format() {
    let h = Harness::with(loopback);
    let mut image = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut image, 1_400, 2_100);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&vec![200u8; 1_400 * 2_100 * 3]).unwrap();
    }
    let credit =
        "Illustration de couverture d'après une photographie de Jeanne-Marguerite Roy ".repeat(3);
    let credit: String = credit.chars().take(200).collect();
    let id = text(
        &account_gift(
            &h,
            json!({ "cover_rights": "print_licence", "cover_credit": credit.trim() }),
        )
        .await,
        "id",
    );
    let put = h.partner(Method::PUT, &format!("{API}/gifts/{id}/cover"), image, &[]).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text());
    let short = text(&account_gift(&h, json!({ "order_ref": "2" })).await, "id");
    let mut seen = Vec::new();
    for (id, format) in
        [(&short, "poche"), (&id, "poche"), (&id, "a6"), (&id, "digest"), (&id, "a5")]
    {
        let path = format!("{API}/gifts/{id}/card.pdf?format={format}");
        let card = h.partner(Method::GET, &path, "", &[]).await;
        assert_eq!(
            card.status,
            StatusCode::OK,
            "{format}: {}",
            String::from_utf8_lossy(&card.body[..card.body.len().min(300)])
        );
        let warnings = card.headers.get("x-ebc-card-warnings").map_or("", |v| v.to_str().unwrap());
        seen.push(format!("{format}: {warnings}"));
    }
    assert!(!seen.iter().any(|w| w.contains("crop")), "{seen:?}");
    assert!(!seen[0].contains("text_clamped"), "the same card without a long credit: {seen:?}");
    assert!(!seen.iter().any(|w| w.contains("text_clamped")), "{seen:?}");
}
