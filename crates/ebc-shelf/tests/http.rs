//! The shelf over HTTP, in process, against a mock core that checks every signature:
//! sign-in, own mode, form tokens, identity, the upload gate, gifts, the §4.5 endpoint and
//! its download links, notice and action, the repeat-infringer policy, complaints and
//! retention.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::*;
use ebc_partner::{Purpose, sha256_hex};
use ebc_shelf::Mode;
use ebc_shelf::store::{AccountStatus, GiftState};

#[tokio::test]
async fn pages_work_without_scripts_and_carry_the_security_headers() {
    let shelf = shelf().await;
    let mut browser = Browser::new(&shelf);
    for path in ["/", "/connexion", "/signaler", "/conditions", "/mentions-legales", "/contact"] {
        let reply = browser.get(path).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        let csp = reply.header("content-security-policy");
        assert!(
            csp.contains("default-src 'none'") && csp.contains("form-action 'self'"),
            "{path}: {csp}"
        );
        assert_eq!(reply.header("x-content-type-options"), "nosniff");
        assert_eq!(reply.header("referrer-policy"), "same-origin");
        assert_eq!(reply.header("tdm-reservation"), "1");
        assert_eq!(reply.header("x-robots-tag"), "noindex, nofollow");
        assert!(!reply.text().to_lowercase().contains("<script"), "{path}");
        assert!(reply.text().contains("lang=\"fr\""), "French by default: {path}");
    }
    assert_eq!(browser.get("/healthz").await.text(), "ok");
    let terms = browser.get("/conditions").await.text();
    assert!(
        terms.contains("id=\"draft\"")
            && terms.contains("id=\"repeat-policy\"")
            && terms.contains("id=\"retention\"")
    );
    let english = browser.get("/signaler?lang=en").await;
    assert!(english.text().contains("Report illegal content"));
    assert!(english.header("set-cookie").starts_with("ebc_lang=en"));
    assert_eq!(browser.get("/compte").await.location(), "/connexion");
    assert_eq!(browser.get("/nope").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sign_in_links_are_single_use_short_lived_and_hashed() {
    let shelf = shelf().await;
    let mut browser = Browser::new(&shelf);
    let odd = browser.ask_link("not-an-address").await;
    assert_eq!(odd.status, StatusCode::UNPROCESSABLE_ENTITY);
    browser.ask_link("Autrice@Exemple.FR").await;
    let link = link_in_mail(&shelf, AUTHOR, "/connexion/");
    let token = link.trim_start_matches("/connexion/").to_owned();
    assert_eq!(token.len(), 64, "256 bits");
    let stored = serde_json::to_string(&shelf.state.snapshot()).unwrap();
    assert!(!stored.contains(&token) && stored.contains(&sha256_hex(token.as_bytes())));
    // A GET does not use the link up (mail scanners follow links).
    assert_eq!(browser.get(&link).await.status, StatusCode::OK);
    // A second link asked in between ends with the first one that is used.
    browser.ask_link(AUTHOR).await;
    let second = link_in_mail(&shelf, AUTHOR, "/connexion/");
    browser.get(&link).await;
    assert_eq!(browser.post(&link, &[]).await.status, StatusCode::SEE_OTHER);
    let mut other = Browser::at(&shelf, "203.0.113.1");
    other.get("/connexion").await;
    for used in [&link, &second] {
        assert_eq!(other.get(used).await.status, StatusCode::GONE);
        assert_eq!(other.post(used, &[]).await.status, StatusCode::GONE, "single use");
    }
    // Expired.
    let mut late = Browser::at(&shelf, "203.0.113.2");
    late.ask_link("autre@exemple.fr").await;
    let link = link_in_mail(&shelf, "autre@exemple.fr", "/connexion/");
    late.get(&link).await;
    shelf.clock.advance(15 * 60 + 1);
    assert_eq!(late.post(&link, &[]).await.status, StatusCode::GONE);
    // Rate limit per client network.
    let mut flood = Browser::at(&shelf, "198.51.100.7");
    for _ in 0..5 {
        assert_eq!(flood.ask_link("flood@exemple.fr").await.status, StatusCode::OK);
    }
    let limited = flood.ask_link("flood@exemple.fr").await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    // A forged session cookie is nobody.
    let mut forged = Browser::new(&shelf);
    forged.cookies.push(("ebc_shelf".to_owned(), "ab".repeat(32)));
    assert_eq!(forged.get("/compte").await.location(), "/connexion");
}

#[tokio::test]
async fn own_mode_refuses_a_second_account() {
    let shelf = shelf_with(|c| c.mode = Mode::Own).await;
    let mut stranger = Browser::new(&shelf);
    let reply = stranger.ask_link("autre@exemple.fr").await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert!(reply.text().contains("n’ouvre pas de compte"));
    assert!(shelf.mail.sent_to("autre@exemple.fr").is_empty(), "no mail");
    let mut owner = signed_in(&shelf, OPERATOR).await;
    let page = owner.get("/compte").await.text();
    assert!(page.contains("id=\"upload-link\""));
    assert!(owner.get("/moderation").await.status == StatusCode::OK, "the owner moderates");
    assert_eq!(shelf.state.snapshot().accounts.len(), 1);
}

#[tokio::test]
async fn forms_need_the_session_token_and_the_same_origin() {
    let shelf = shelf().await;
    let mut browser = signed_in(&shelf, "autrice@exemple.fr").await;
    let reply = browser
        .post("/compte/identite", &[("csrf", "forged"), ("name", "X"), ("address", "Y")])
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let request = browser
        .request("POST", "/compte/identite")
        .header("origin", "https://evil.example")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from("name=X"))
        .unwrap();
    assert_eq!(browser.send(request).await.status, StatusCode::FORBIDDEN);
    // Identity is required before uploading.
    let mut fresh = signed_in_at(&shelf, "nouveau@exemple.fr", "203.0.113.3").await;
    let page = fresh.get("/compte").await.text();
    assert!(page.contains("id=\"identity-missing\"") && !page.contains("id=\"upload-link\""));
    assert!(!page.contains("birth") && !page.contains("phone"), "not asked");
    assert_eq!(fresh.get("/livres/nouveau").await.location(), "/compte");
    let refused = fresh
        .post(
            "/compte/identite",
            &[("kind", "organisation"), ("name", "Éditions X"), ("address", "Paris")],
        )
        .await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "an organisation names who acts for it"
    );
}

#[tokio::test]
async fn the_upload_gate_refuses_what_it_must_and_records_the_declaration() {
    let shelf = shelf_with(|c| c.max_file_bytes = 64 * 1024).await;
    let mut browser = signed_in(&shelf, "autrice@exemple.fr").await;
    let book = epub("Les Vagues du soir", None, &[]);
    let base = [
        ("title", "Les Vagues du soir"),
        ("author", "Jeanne Roy"),
        ("basis", "own_work"),
        ("declared", "1"),
    ];
    let refused = |fields: Vec<(&'static str, &'static str)>, file: Vec<u8>, code: &'static str| {
        (fields, file, code)
    };
    let without = |name: &str| base.iter().copied().filter(|(k, _)| *k != name).collect::<Vec<_>>();
    let drm = epub("x", None, &[("META-INF/rights.xml", b"<adept:rights/>")]);
    let lcp = epub("x", None, &[("META-INF/license.lcpl", b"{}")]);
    let big = {
        let mut b = epub("x", None, &[]);
        b.resize(70 * 1024, 0);
        b
    };
    let cases = vec![
        refused(without("declared"), book.clone(), "declaration_required"),
        refused(without("basis"), book.clone(), "declaration_required"),
        refused(without("title"), book.clone(), "title_required"),
        refused(base.to_vec(), drm, "drm_protected"),
        refused(base.to_vec(), lcp, "drm_protected"),
        refused(base.to_vec(), b"MZ\x90\x00 an executable".to_vec(), "unsupported_type"),
        refused(base.to_vec(), Vec::new(), "file_required"),
        refused(base.to_vec(), big, "file_too_large"),
        refused(
            [base.to_vec(), vec![("isbn", "978-2-07-036002-5")]].concat(),
            book.clone(),
            "invalid_isbn",
        ),
        refused(
            vec![
                ("title", "Le Horla"),
                ("author", "Guy de Maupassant"),
                ("basis", "public_domain"),
                ("death_year", "1990"),
                ("declared", "1"),
            ],
            book.clone(),
            "not_public_domain",
        ),
        refused(
            vec![
                ("title", "Libre"),
                ("author", "A"),
                ("basis", "open_licence"),
                ("licence", "gpl"),
                ("declared", "1"),
            ],
            book.clone(),
            "licence_required",
        ),
        refused(
            vec![
                ("title", "Diffusé"),
                ("author", "A"),
                ("basis", "licensed_distributor"),
                ("declared", "1"),
            ],
            book.clone(),
            "licensor_required",
        ),
        refused(
            vec![("title", "Acheté"), ("author", "A"), ("basis", "purchased"), ("declared", "1")],
            book.clone(),
            "declaration_required",
        ),
    ];
    for (fields, file, code) in cases {
        browser.get("/livres/nouveau").await;
        let reply = browser.upload(&fields, ("livre.epub", &file)).await;
        assert_eq!(reply.header("x-ebc-refusal"), code, "{fields:?}: {}", reply.text());
        assert!(reply.text().contains("id=\"error\""));
    }
    assert!(shelf.store.blob_names().is_empty(), "nothing refused was kept");
    assert!(shelf.state.snapshot().books.is_empty());

    // Accepted: public domain with the year of death, the file stored by its hash.
    browser.get("/livres/nouveau").await;
    let reply = browser
        .upload(
            &[
                ("title", "Le Horla"),
                ("author", "Guy de Maupassant"),
                ("basis", "public_domain"),
                ("death_year", "1893"),
                ("declared", "1"),
                ("isbn", "2-07-036002-4"),
            ],
            ("../../le-horla.epub", &book),
        )
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
    let db = shelf.state.snapshot();
    let stored = &db.books[0];
    assert_eq!(stored.sha256, sha256_hex(&book));
    assert_eq!(shelf.store.blob_names(), vec![stored.sha256.clone()]);
    assert_eq!(stored.file_name, "le-horla.epub");
    assert_eq!(stored.isbn13.as_deref(), Some("9782070360024"));
    assert_eq!(
        (stored.declaration.basis.as_str(), stored.declaration.details.as_str()),
        ("public_domain", "†1893")
    );
    assert_eq!(stored.declaration.declared_at, T0);
    assert_eq!(stored.declaration.text_version, ebc_shelf::DECLARATION_VERSION);
    assert!(
        stored.declaration.declarant.contains("Jeanne Roy")
            && stored.declaration.declarant.contains("autrice@exemple.fr")
    );
    let event = db.content_log.last().unwrap();
    assert_eq!((event.operation.as_str(), event.port), ("upload", Some(5_000)));
    assert_eq!(event.protocol.as_deref(), Some("http (HTTP/1.1)"));
    assert!(event.connection.is_some());
    let page = browser.get(reply.location()).await.text();
    assert!(page.contains("id=\"declaration\"") && page.contains("Le Horla"));

    // Quota per account: a second, different file no longer fits once full.
    let shelf = shelf_with(|c| c.account_quota_bytes = 3_500).await;
    let mut browser = signed_in(&shelf, "autrice@exemple.fr").await;
    let small = epub("Un", None, &[]);
    assert!(small.len() < 1_700);
    upload_ok(&mut browser, "Un", "", &small).await;
    let mut noise = Vec::new();
    let mut x: u32 = 12_345;
    for _ in 0..2_000 {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        noise.push((x >> 16) as u8);
    }
    browser.get("/livres/nouveau").await;
    let reply =
        browser.upload(&base, ("deux.epub", &epub("Deux", None, &[("noise.bin", &noise)]))).await;
    assert_eq!(reply.header("x-ebc-refusal"), "account_quota_exceeded");
}

#[tokio::test]
async fn gifts_are_created_at_the_core_and_their_codes_are_shown_but_not_kept() {
    let shelf = shelf().await;
    let mut browser = signed_in(&shelf, AUTHOR).await;
    let bytes = epub("Les Vagues du soir", None, &[]);
    let book = upload_ok(&mut browser, "Les Vagues du soir", "", &bytes).await;
    browser.get(&format!("/livres/{book}")).await;
    let fields = [
        ("count", "2"),
        ("giver", "Camille"),
        ("recipient", "Sacha"),
        ("message", "Pour toi"),
        ("locale", "fr"),
    ];
    let made = browser.post(&format!("/livres/{book}/cadeaux"), &fields).await;
    assert_eq!(made.status, StatusCode::OK, "{}", made.text());
    assert_eq!(made.header("cache-control"), "no-store");
    let gifts = shelf.state.snapshot().gifts;
    for gift in &gifts {
        let code = shelf.core.code(gift.core_id.as_deref().unwrap());
        let page = made.text();
        assert!(page.contains(&code.grouped()) && page.contains(&code.compact()));
        // The designer link keeps the code out of the query string.
        let marker = format!("id=\"designer-{}\" href=\"", gift.id);
        let designer = page.split(&marker).nth(1).unwrap().split('"').next().unwrap();
        let in_fragment = format!("/app/#code={}", code.grouped().replace('-', "%2D"));
        assert!(designer.contains(&in_fragment) && !designer.contains('?'), "{designer}");
        assert!(designer.contains("&amp;title=Les%20Vagues%20du%20soir"), "{designer}");
    }
    // The core got the names and the message; the shelf keeps the recipient's name only.
    let sent = shelf.core.gifts.lock().unwrap()[0].body.clone();
    assert_eq!((&sent["giver_name"], &sent["message"]), (&"Camille".into(), &"Pour toi".into()));
    assert!(gifts.iter().all(|g| g.recipient_name.as_deref() == Some("Sacha")
        && g.giver_name.is_none()
        && g.message.is_none()));
    // The book page shows no code; it is asked from the core when the owner wants it.
    let (gift, core_id) = (gifts[0].id.clone(), gifts[0].core_id.clone().unwrap());
    let code = shelf.core.code(&core_id);
    let page = browser.get(&format!("/livres/{book}")).await.text();
    assert!(page.contains(&format!("id=\"show-code-{gift}\"")));
    assert!(!page.contains(&code.grouped()) && !page.contains(&code.compact()));
    let shown = browser.post(&format!("/cadeaux/{gift}/code"), &[]).await.text();
    assert!(shown.contains(&code.grouped()) && shown.contains("id=\"issued-intro\""));

    // The card is passed on from the core.
    let card = browser.get(&format!("/cadeaux/{gift}/carte.pdf?profile=home-a4")).await;
    assert_eq!((card.status, card.header("content-type")), (StatusCode::OK, "application/pdf"));
    assert_eq!(card.header("content-length"), card.body.len().to_string());
    assert!(card.body.starts_with(b"%PDF-"));
    assert_eq!(card.header("x-ebc-card-warnings"), "cover_credit_missing");
    assert_eq!(
        browser.get(&format!("/cadeaux/{gift}/carte.pdf?profile=evil")).await.status,
        StatusCode::NOT_FOUND
    );

    // A lost card: a new code, the old one is void.
    let again = browser.post(&format!("/cadeaux/{gift}/nouveau-code"), &[]).await;
    let new_code = shelf.core.code(&core_id);
    assert_ne!(new_code, code);
    assert!(again.text().contains(&new_code.grouped()) && again.text().contains("issued-note"));
    // Cancelled: names gone, the core told, no card, no code.
    let cancelled = browser.post(&format!("/cadeaux/{gift}/annuler"), &[]).await;
    assert_eq!(cancelled.status, StatusCode::SEE_OTHER);
    assert_eq!(shelf.core.status(&core_id), "cancelled");
    let record = shelf.state.snapshot().gift(&gift).unwrap().clone();
    assert!(matches!(record.state, GiftState::Cancelled { .. }) && record.recipient_name.is_none());
    let gone = browser.get(&format!("/cadeaux/{gift}/carte.pdf")).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    // Nothing the shelf keeps or mailed holds a code.
    let kept = serde_json::to_string(&shelf.state.snapshot()).unwrap()
        + &shelf.mail.sent().iter().map(|m| m.text.clone()).collect::<String>();
    for code in [code, new_code] {
        assert!(!kept.contains(&code.compact()) && !kept.contains(&code.grouped()));
    }
    let operations: Vec<String> =
        shelf.state.snapshot().content_log.into_iter().map(|e| e.operation).collect();
    assert_eq!(operations, ["identity", "upload", "gift", "gift", "reissue", "cancel"]);
}

#[tokio::test]
async fn the_link_endpoint_answers_only_the_cores_fresh_requests() {
    let shelf = shelf().await;
    let mut browser = signed_in(&shelf, AUTHOR).await;
    let bytes = epub("Un", None, &[]);
    let book = upload_ok(&mut browser, "Un", "", &bytes).await;
    let (gift, core_id, _) = make_gift(&mut browser, &book).await;
    let secret = shelf.state.config.partner_secret.clone();
    let wrong = "wrong-secret-0123456789";

    // Forged, stale, for another purpose, foreign, malformed: refused, nothing counted.
    for (request, status, code) in [
        (ask(&shelf, wrong, &core_id, &gift, 1, T0), StatusCode::FORBIDDEN, "bad_signature"),
        (
            ask(&shelf, &secret, &core_id, &gift, 1, T0 - 61),
            StatusCode::UNAUTHORIZED,
            "stale_timestamp",
        ),
        (
            ask(&shelf, &secret, &core_id, &gift, 1, T0 + 61),
            StatusCode::UNAUTHORIZED,
            "stale_timestamp",
        ),
        (
            ask_for(&shelf, &secret, Purpose::PartnerRequest, &core_id, &gift, 1, T0),
            StatusCode::FORBIDDEN,
            "bad_signature",
        ),
        (ask(&shelf, &secret, &core_id, "c_other", 1, T0), StatusCode::NOT_FOUND, "unknown_gift"),
        (ask(&shelf, &secret, "g_999", &gift, 1, T0), StatusCode::NOT_FOUND, "unknown_gift"),
    ] {
        let reply = send_ask(&shelf, "198.51.100.1", &request).await;
        assert_eq!((reply.status, reply.json()["error"]["code"].as_str()), (status, Some(code)));
    }
    let mut tampered = ask(&shelf, &secret, &core_id, &gift, 1, T0);
    tampered.path = tampered.path.replace("ebc_claim=1", "ebc_claim=2");
    let reply = send_ask(&shelf, "198.51.100.1", &tampered).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let mut raw = Browser::new(&shelf);
    assert_eq!(raw.get("/api/ebc/link?ebc_gift=g_1").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(shelf.state.snapshot().gifts[0].deliveries, 0);

    // A good request: a link on the shelf's own host, short-lived.
    let answer = link_request(&shelf, &core_id, &gift, 1).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    let json = answer.json();
    let url = json["download_url"].as_str().unwrap();
    assert!(url.starts_with("http://127.0.0.1:8104/f/"), "{url}");
    assert_eq!(json["media_type"], "application/epub+zip");
    assert_eq!(json["sha256"], sha256_hex(&bytes));
    assert_eq!(json["size_bytes"], bytes.len());
    assert_eq!(json["expires_at"], T0 + 300);
    // The same claim may ask again; it stays one claim.
    link_request(&shelf, &core_id, &gift, 1).await;
    assert_eq!(shelf.state.snapshot().gifts[0].deliveries, 1);
    link_request(&shelf, &core_id, &gift, 2).await;
    assert_eq!(shelf.state.snapshot().gifts[0].deliveries, 2);

    // The file: byte-identical, with Range and HEAD.
    let path = path_of(url);
    let mut device = Browser::new(&shelf);
    let full = device.get(&path).await;
    assert_eq!(full.status, StatusCode::OK);
    assert_eq!(full.body, bytes, "delivered unchanged");
    assert!(full.header("content-disposition").starts_with("attachment; filename=\"livre.epub\""));
    assert_eq!(full.header("accept-ranges"), "bytes");
    let part = device.get_with(&path, ("range", "bytes=0-9")).await;
    assert_eq!(part.header("content-range"), format!("bytes 0-9/{}", bytes.len()));
    assert_eq!((part.status, part.body.as_slice()), (StatusCode::PARTIAL_CONTENT, &bytes[..10]));
    let head = device
        .send(Request::builder().method("HEAD").uri(&path).body(Body::empty()).unwrap())
        .await;
    assert_eq!((head.status, head.body.len()), (StatusCode::OK, 0));
    assert_eq!(head.header("content-length"), bytes.len().to_string());
    // Wrong name, unknown token, expired link.
    assert_eq!(
        device.get(&path.replace("livre.epub", "autre.epub")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        device.get(&format!("/f/{}/livre.epub", "0".repeat(32))).await.status,
        StatusCode::NOT_FOUND
    );
    shelf.clock.advance(301);
    assert_eq!(device.get(&path).await.status, StatusCode::NOT_FOUND);

    // A cancelled gift gets no link, and the links it had stop.
    let path = download_path(&shelf, &core_id, &gift).await;
    browser.post(&format!("/cadeaux/{gift}/annuler"), &[]).await;
    assert_eq!(link_request(&shelf, &core_id, &gift, 3).await.status, StatusCode::GONE);
    assert_eq!(device.get(&path).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn both_partner_secrets_are_accepted_during_a_rotation() {
    let next = "next-secret-etagere-0123456789";
    let shelf = shelf_with(|c| c.partner_previous_secret = Some(next.to_owned())).await;
    let mut browser = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut browser, "Un", "", &epub("Un", None, &[])).await;
    let (gift, core_id, _) = make_gift(&mut browser, &book).await;
    let request = ask(&shelf, next, &core_id, &gift, 1, T0);
    assert_eq!(send_ask(&shelf, "198.51.100.1", &request).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_core_outage_leaves_gifts_pending_and_they_can_be_retried() {
    let shelf = shelf().await;
    let mut browser = signed_in(&shelf, "autrice@exemple.fr").await;
    let book = upload_ok(&mut browser, "Un", "", &epub("Un", None, &[])).await;
    *shelf.core.down.lock().unwrap() = true;
    browser.get(&format!("/livres/{book}")).await;
    let reply =
        browser.post(&format!("/livres/{book}/cadeaux"), &[("count", "2"), ("locale", "en")]).await;
    assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
    assert!(reply.text().contains("id=\"error\""));
    let gifts = shelf.state.snapshot().gifts;
    assert_eq!(gifts.len(), 2);
    assert!(gifts.iter().all(|g| !g.is_live()));
    *shelf.core.down.lock().unwrap() = false;
    for gift in &gifts {
        let retried = browser.post(&format!("/cadeaux/{}/reessayer", gift.id), &[]).await;
        assert_eq!(retried.status, StatusCode::OK);
        assert!(retried.text().contains(&format!("id=\"code-{}\"", gift.id)));
    }
    assert!(shelf.state.snapshot().gifts.iter().all(ebc_shelf::store::Gift::is_live));
    let refused = browser
        .post(&format!("/livres/{book}/cadeaux"), &[("count", "51"), ("locale", "fr")])
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_notice_is_filed_without_an_account_and_a_code_locates_the_book() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (_, _, code) = make_gift(&mut author, &book).await;
    let mut notifier = Browser::new(&shelf);
    let incomplete = notifier
        .post(
            "/signaler",
            &[("category", "copyright"), ("location", &code), ("explanation", "Mon roman.")],
        )
        .await;
    assert_eq!(incomplete.status, StatusCode::UNPROCESSABLE_ENTITY, "name, e-mail, good faith");
    let typed = format!("la carte porte le code {}", code.to_lowercase());
    let reply = notice_from(&shelf, "192.0.2.10", &typed, "droits@editeur.example").await;
    assert_eq!(reply.status, StatusCode::OK);
    let notice = shelf.state.snapshot().notices[0].clone();
    assert_eq!(notice.book_id.as_deref(), Some(book.as_str()), "located from the code");
    let acknowledged = shelf.mail.sent_to("droits@editeur.example");
    assert!(acknowledged[0].subject.contains(&notice.id));
    // The operator is told at once, without the notice's content.
    let told = shelf.mail.sent_to(OPERATOR).pop().unwrap();
    assert!(told.text.contains(&format!("/moderation/signalements/{}", notice.id)));
    assert!(!told.text.contains("editeur.example"));
    // Only the operator reviews.
    assert_eq!(author.get("/moderation").await.status, StatusCode::FORBIDDEN);
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let page = operator.get(&format!("/moderation/signalements/{}", notice.id)).await.text();
    assert!(page.contains("id=\"resolved\"") && page.contains("Jeanne Roy"), "the uploader");
    // A notice that is not acted upon.
    let reply = operator
        .post(
            &format!("/moderation/signalements/{}", notice.id),
            &[("decision", "reject"), ("statement", "Domaine public.")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    let answer = shelf.mail.sent_to("droits@editeur.example").pop().unwrap();
    assert!(answer.text.contains("Domaine public."));
    assert!(shelf.state.snapshot().book(&book).unwrap().is_live());
}

/// Upheld, contested from the mail, granted: everything works again.
#[tokio::test]
async fn an_upheld_notice_stops_the_book_at_once_and_a_granted_complaint_brings_it_back() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let bytes = epub("Contrefait", Some(ISBN), &[]);
    let book = upload_reviewed(&mut author, &mut operator, "Contrefait", "", &bytes).await;
    assert_eq!(shelf.state.snapshot().books[0].embedded_isbns, [ISBN]);
    let (gift, core_id, _) = make_gift(&mut author, &book).await;
    let link = download_path(&shelf, &core_id, &gift).await;
    let extra = [("false_declaration", "1"), ("block_isbn", ISBN)];
    let notice = uphold(&shelf, &mut operator, &book, &extra).await;

    // At once: no link, no download, the core told, one false declaration suspends.
    assert_eq!(Browser::new(&shelf).get(&link).await.status, StatusCode::NOT_FOUND);
    let refused = link_request(&shelf, &core_id, &gift, 1).await;
    assert_eq!(refused.status, StatusCode::GONE);
    assert_eq!(refused.json()["error"]["code"], "gift_suspended");
    assert_eq!(shelf.core.status(&core_id), "suspended");
    let db = shelf.state.snapshot();
    assert_eq!(db.blocklist.len(), 2, "hash and ISBN");
    assert_eq!(shelf.store.blob_names().len(), 1, "kept, out of reach, while contestable");
    let account = db.accounts.iter().find(|a| a.email == AUTHOR).unwrap();
    assert_eq!((account.upheld_notices, account.false_declarations), (1, 1));
    assert!(matches!(account.status, AccountStatus::Suspended { .. }));
    let page = author.get("/compte").await.text();
    assert!(page.contains("id=\"suspended\"") && !page.contains("id=\"upload-link\""));

    // Statement of reasons with the redress that exists for a host; the notifier is told.
    let reasons = shelf.mail.sent_to(AUTHOR).pop().unwrap().text;
    for needle in ["art. 17", "Contrefait", "Contrefaçon établie", "/decisions/", "suspendu"] {
        assert!(reasons.contains(needle), "{needle} missing from:\n{reasons}");
    }
    assert!(!reasons.contains("art. 21"), "out-of-court bodies are for online platforms");
    let told = shelf.mail.sent_to("notifiant@exemple.fr").pop().unwrap().text;
    assert!(told.contains("ne fonctionnent plus") && !told.contains("art. 21"));

    // Refused again by hash, then by ISBN, declared or in the file.
    let mut other = signed_in(&shelf, "autre@exemple.fr").await;
    for (file, isbn, code) in [
        (bytes.clone(), "", "blocked_file"),
        (epub("Contrefait (bis)", Some(ISBN), &[]), "", "blocked_isbn"),
        (epub("Autre", None, &[]), "978-2-07-036002-4", "blocked_isbn"),
    ] {
        other.get("/livres/nouveau").await;
        let fields = [OWN_WORK.to_vec(), vec![("isbn", isbn)]].concat();
        let reply = other.upload(&fields, ("a.epub", &file)).await;
        assert_eq!(reply.header("x-ebc-refusal"), code);
    }

    // The complaint, from the link of the mail, without signing in.
    let path = link_in_mail(&shelf, AUTHOR, "/decisions/");
    let mut anywhere = Browser::at(&shelf, "203.0.113.9");
    assert!(anywhere.get(&path).await.text().contains("id=\"appeal-form\""));
    let filed = anywhere.post(&path, &[("text", "J’ai les droits : contrat joint.")]).await;
    assert_eq!(filed.location(), path);
    assert!(anywhere.get(&path).await.text().contains("data-state=\"open\""));
    assert!(shelf.mail.sent_to(OPERATOR).pop().unwrap().subject.contains(&notice));
    let appeal = shelf.state.snapshot().appeals[0].id.clone();
    operator.get("/moderation").await;
    let answer = [("grant", "1"), ("answer", "Contrat vérifié.")];
    let reply = operator.post(&format!("/moderation/reclamations/{appeal}"), &answer).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER);

    let db = shelf.state.snapshot();
    assert!(db.blocklist.is_empty());
    let account = db.accounts.iter().find(|a| a.email == AUTHOR).unwrap();
    assert_eq!((account.upheld_notices, account.false_declarations), (0, 0));
    assert_eq!(account.status, AccountStatus::Active);
    assert!(db.book(&book).unwrap().is_deliverable());
    assert_eq!(shelf.core.status(&core_id), "created", "the card printed before works again");
    let link = download_path(&shelf, &core_id, &gift).await;
    assert_eq!(Browser::new(&shelf).get(&link).await.body, bytes);
    assert!(shelf.mail.sent_to(AUTHOR).pop().unwrap().text.contains("acceptée"));
}

/// Upheld and not contested in time, or the complaint dismissed: erased for good.
#[tokio::test]
async fn a_decision_becomes_final_when_it_can_no_longer_be_contested() {
    let shelf = shelf_with(|c| c.suspend_after_upheld = 9).await;
    let mut author = signed_in(&shelf, AUTHOR).await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let mut taken_down = Vec::new();
    for title in ["Un", "Deux", "Trois"] {
        let book = upload_ok(&mut author, title, "", &epub(title, None, &[])).await;
        let (_, core_id, _) = make_gift(&mut author, &book).await;
        let extra: &[(&str, &str)] = if title == "Trois" { &[("erase_now", "1")] } else { &[] };
        let notice = uphold(&shelf, &mut operator, &book, extra).await;
        taken_down.push((book, core_id, notice));
    }
    let erased = |book: &str| shelf.state.snapshot().book(book).unwrap().erased_at.is_some();
    // Erased at once at the operator's explicit choice, and only then.
    assert!(!erased(&taken_down[0].0) && !erased(&taken_down[1].0) && erased(&taken_down[2].0));
    assert_eq!(shelf.core.status(&taken_down[2].1), "cancelled");
    assert_eq!(shelf.store.blob_names().len(), 2);
    // A dismissed complaint ends the matter.
    let (book, core_id, notice) = &taken_down[0];
    author.get("/compte").await;
    author.get(&format!("/compte/decisions/{notice}")).await;
    author.post(&format!("/compte/decisions/{notice}"), &[("text", "Non.")]).await;
    let appeal = shelf.state.snapshot().appeals[0].id.clone();
    operator.get("/moderation").await;
    let answer = [("grant", "0"), ("answer", "Aucune preuve.")];
    operator.post(&format!("/moderation/reclamations/{appeal}"), &answer).await;
    assert!(erased(book));
    assert_eq!(shelf.core.status(core_id), "cancelled");
    // Otherwise the time to complain has to pass.
    let (book, core_id, notice) = &taken_down[1];
    shelf.clock.advance(182 * DAY - 60);
    shelf.state.maintain().await;
    assert!(!erased(book));
    assert_eq!(shelf.core.status(core_id), "suspended");
    shelf.clock.advance(120);
    shelf.state.maintain().await;
    assert!(erased(book) && shelf.store.blob_names().is_empty());
    assert_eq!(shelf.core.status(core_id), "cancelled");
    let late = Browser::new(&shelf)
        .get(&link_in_mail(&shelf, AUTHOR, &format!("/decisions/{notice}")))
        .await;
    assert!(late.text().contains("data-state=\"closed\""), "too late to complain");
}

#[tokio::test]
async fn two_upheld_notices_suspend_and_a_third_bans() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, "recidive@exemple.fr").await;
    let mut operator = signed_in(&shelf, OPERATOR).await;
    let status = || {
        let db = shelf.state.snapshot();
        db.accounts.iter().find(|a| a.email == "recidive@exemple.fr").unwrap().status.clone()
    };
    let mut books = Vec::new();
    for title in ["Un", "Deux", "Trois", "Quatre"] {
        books.push(upload_ok(&mut author, title, "", &epub(title, None, &[])).await);
    }
    let (gift, core_id, _) = make_gift(&mut author, &books[3]).await;
    uphold(&shelf, &mut operator, &books[0], &[]).await;
    assert_eq!(status(), AccountStatus::Active);
    uphold(&shelf, &mut operator, &books[1], &[]).await;
    assert!(matches!(status(), AccountStatus::Suspended { .. }));
    // The other books of a suspended account keep being delivered.
    assert_eq!(link_request(&shelf, &core_id, &gift, 1).await.status, StatusCode::OK);
    // A further one bans: everything stops, sessions end.
    let last = uphold(&shelf, &mut operator, &books[2], &[]).await;
    assert!(matches!(status(), AccountStatus::Banned { .. }));
    assert!(shelf.state.snapshot().books.iter().all(|b| !b.is_live()));
    assert_eq!(link_request(&shelf, &core_id, &gift, 2).await.status, StatusCode::GONE);
    assert_eq!(author.get("/compte").await.location(), "/connexion", "sessions ended");
    // The ban is contested without an account; granting lifts it and brings back the book
    // that was never complained about.
    let path = link_in_mail(&shelf, "recidive@exemple.fr", &format!("/decisions/{last}"));
    let mut anywhere = Browser::new(&shelf);
    anywhere.get(&path).await;
    anywhere.post(&path, &[("text", "Ce livre est le mien.")]).await;
    let appeal = shelf.state.snapshot().appeals[0].id.clone();
    operator.get("/moderation").await;
    let answer = [("grant", "1"), ("answer", "Vérifié.")];
    operator.post(&format!("/moderation/reclamations/{appeal}"), &answer).await;
    assert!(matches!(status(), AccountStatus::Suspended { .. }), "two upheld notices remain");
    let db = shelf.state.snapshot();
    assert!(db.book(&books[2]).unwrap().is_live() && db.book(&books[3]).unwrap().is_live());
    assert!(!db.book(&books[0]).unwrap().is_live());
    assert_eq!(link_request(&shelf, &core_id, &gift, 2).await.status, StatusCode::OK);
}

#[tokio::test]
async fn retention_purges_what_it_must_when_it_must() {
    let shelf = shelf().await;
    let mut author = signed_in(&shelf, "autrice@exemple.fr").await;
    let book = upload_ok(&mut author, "Un", "", &epub("Un", None, &[])).await;
    let (gift, _, _) = make_gift(&mut author, &book).await;
    author.get(&format!("/livres/{book}")).await;
    author.post(&format!("/cadeaux/{gift}/annuler"), &[]).await;
    let r = shelf.state.config.retention.clone();
    let day = 86_400;
    // The file of a book whose gifts were all cancelled goes after the idle period.
    shelf.clock.advance(r.idle_file_days * day + 1);
    shelf.state.maintain().await;
    let db = shelf.state.snapshot();
    assert!(!db.books[0].is_live() && shelf.store.blob_names().is_empty());
    // Connection data after a year; the declaration after the limitation period.
    assert!(
        db.content_log.iter().any(|e| e.connection.is_some() && e.port.is_some()),
        "{:?}",
        db.content_log
    );
    shelf.clock.advance(r.connection_days * day);
    shelf.state.purge();
    let gone = |e: &ebc_shelf::store::ContentEvent| {
        e.connection.is_none() && e.port.is_none() && e.protocol.is_none()
    };
    assert!(shelf.state.snapshot().content_log.iter().all(gone));
    shelf.clock.advance(r.declaration_days * day);
    shelf.state.purge();
    let db = shelf.state.snapshot();
    assert!(
        db.books.is_empty() && db.gifts.is_empty(),
        "declaration kept for the period, then deleted"
    );
    // Sessions expire (seven days); a closed account keeps its identity for the legal
    // period, cannot come back under the same address meanwhile, then is erased.
    assert_eq!(author.get("/compte").await.location(), "/connexion");
    let mut author = signed_in(&shelf, "autre@exemple.fr").await;
    author.get("/compte").await;
    assert_eq!(author.post("/compte/fermer", &[("confirm", "1")]).await.status, StatusCode::OK);
    let account = |shelf: &Shelf| {
        shelf.state.snapshot().accounts.into_iter().find(|a| a.created_at > T0 + DAY).unwrap()
    };
    assert!(account(&shelf).identity.is_some(), "kept for the legal period");
    let mails = shelf.mail.sent_to("autre@exemple.fr").len();
    let mut again = Browser::new(&shelf);
    assert_eq!(again.ask_link("autre@exemple.fr").await.status, StatusCode::OK);
    assert_eq!(shelf.mail.sent_to("autre@exemple.fr").len(), mails, "no link, no word about it");
    shelf.clock.advance(r.identity_days * day + 1);
    shelf.state.purge();
    let account = account(&shelf);
    assert!(account.identity.is_none() && account.email.is_empty() && account.erased_at.is_some());
}
