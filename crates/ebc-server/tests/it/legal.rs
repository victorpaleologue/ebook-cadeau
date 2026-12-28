//! The privacy notice, the terms and the notice form.

use crate::common::*;
use axum::http::{Method, StatusCode};
use ebc_model::Locale;
use serde_json::json;

#[tokio::test]
async fn the_legal_pages_exist_in_every_language() {
    let h = Harness::with(|c| {
        c.operator = Some("Service Démo, 1 rue de l’Exemple".to_owned());
        c.contact_email = Some("contact@ebk.example".to_owned());
    });
    for locale in Locale::ALL {
        let lang = locale.code();
        let privacy = h.get(&format!("/confidentialite?lang={lang}&p={SHELF_ID}")).await;
        assert_page(&privacy, StatusCode::OK, lang, &["privacy", "privacy-controller"]);
        assert!(privacy.text_of("privacy-controller").contains("Étagère (démo)"));
        assert!(privacy.text_of("privacy-contact").contains("aide@etagere.example"));
        assert!(privacy.text().contains("365") && privacy.text().contains("730"));
        let terms = h.get(&format!("/conditions?lang={lang}")).await;
        assert_page(&terms, StatusCode::OK, lang, &["terms", "operator"]);
        assert!(terms.text_of("operator").contains("Service Démo"));
        let form = h.get(&format!("/signaler?lang={lang}")).await;
        assert_page(&form, StatusCode::OK, lang, &["notice-form", "notice-location"]);
    }
    // Reached from the gift page, in its language and naming its partner.
    let code = text(&h.file_gift(json!({ "locale": "de" })).await, "code");
    let page = h.get(&format!("/k/{code}")).await;
    let href = page.attr_of("privacy-link", "href").unwrap();
    assert_eq!(href, format!("/confidentialite?lang=de&p={SHELF_ID}"));
    assert!(page.has_id("legal") && page.has_id("report"));
    // An unknown partner or language is no error.
    let page = h.get("/confidentialite?lang=xx&p=%3Cscript%3E").await;
    assert_page(&page, StatusCode::OK, "fr", &["privacy"]);
    assert!(!page.text().contains("<script>"));
}

#[tokio::test]
async fn a_notice_is_kept_without_the_code_acknowledged_and_announced() {
    let sink = SmtpSink::start().await;
    let url = sink.url();
    let h = Harness::with(|c| {
        c.smtp_url = Some(url);
        c.contact_email = Some("contact@ebk.example".to_owned());
    });
    let gift = h.file_gift(json!({})).await;
    let code = text(&gift, "code");
    let explanation = format!(
        "Ma carte {} porte un texte volé. http://spam.example",
        text(&gift, "code_display")
    );
    let location = format!("https://ebk.example/k/{code}");
    let fields = [
        ("lang", "fr"),
        ("location", location.as_str()),
        ("explanation", explanation.as_str()),
        ("name", "Zélie Exemple"),
        ("email", "zelie@exemple.fr"),
        ("good_faith", "1"),
    ];
    let reply = h.post_form("/signaler", &fields).await;
    assert_page(&reply, StatusCode::OK, "fr", &["notice-received"]);
    let notices = h.state.db.view(|db| db.notices.clone());
    let notice = notices.values().next().unwrap();
    assert!(reply.text_of("notice-received").contains(&notice.id));
    assert_eq!(notice.gift_id.as_deref(), gift["id"].as_str());
    assert_eq!(notice.location, "https://ebk.example/k/[code]");
    assert!(notice.explanation.starts_with("Ma carte [code] porte"));
    let stored = h.state.db.view(|db| serde_json::to_string(db).unwrap());
    assert!(!stored.contains(&code) && !stored.contains(&text(&gift, "code_display")));
    // One mail to the sender, one to the operator; neither repeats what was typed.
    for _ in 0..200 {
        if sink.messages().len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let mails = sink.messages();
    let mut to: Vec<String> = mails.iter().flat_map(|m| m.rcpt_to.clone()).collect();
    to.sort();
    assert_eq!(to, ["<contact@ebk.example>", "<zelie@exemple.fr>"]);
    for mail in &mails {
        let data = String::from_utf8_lossy(&mail.data);
        assert!(!data.contains("spam") && !data.contains("volé"), "{data}");
    }
    // Deleted after a year.
    h.live(365);
    assert!(h.state.db.view(|db| db.notices.is_empty()));
}

#[tokio::test]
async fn incomplete_or_repeated_notices_are_refused_and_wrong_codes_say_nothing() {
    let h = Harness::new();
    let send = |fields: Vec<(&'static str, &'static str)>, client: &'static str| {
        let h = &h;
        async move { h.post_form_with("/signaler", &fields, &[("x-forwarded-for", client)]).await }
    };
    let good = vec![("location", "Le Horla"), ("explanation", "Copie."), ("good_faith", "1")];
    for missing in 0..3 {
        let mut fields = good.clone();
        fields.remove(missing);
        let reply = send(fields, "192.0.2.1").await;
        assert_page(&reply, StatusCode::BAD_REQUEST, "fr", &["error", "notice-form"]);
    }
    let mut bad = good.clone();
    bad.push(("email", "nobody"));
    assert_eq!(send(bad, "192.0.2.1").await.status, StatusCode::BAD_REQUEST);
    // A name or an address may be missing.
    for expected in [StatusCode::OK, StatusCode::OK, StatusCode::OK, StatusCode::TOO_MANY_REQUESTS]
    {
        assert_eq!(send(good.clone(), "192.0.2.1").await.status, expected);
    }
    // An unknown code gets the same answer as a known one, and counts as a wrong guess.
    let wrong = ebc_model::GiftCode::from_payload(99).unwrap().compact();
    let wrong: &'static str = wrong.leak();
    let fields = vec![("location", wrong), ("explanation", "Copie."), ("good_faith", "1")];
    assert_eq!(send(fields, "198.51.100.1").await.status, StatusCode::OK);
    let home = h.get_from(&format!("/k/{wrong}"), "198.51.100.1").await;
    assert!(home.text_of("error").contains("8"), "two of ten attempts used");
    // A body of another type is an empty form, not a failure.
    let reply = h.call(Method::POST, "/signaler", &[("content-type", "text/plain")], "x").await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_code_in_a_sentence_finds_the_gift_and_is_masked() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let url = text(&gift, "claim_url");
    let form = |location: String| {
        [
            ("location", location),
            ("explanation", "Contrefaçon.".to_owned()),
            ("good_faith", "1".to_owned()),
        ]
    };
    let typed = form(format!("La page {url} (carte reçue hier)"));
    let fields: Vec<(&str, &str)> = typed.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_eq!(h.post_form("/signaler", &fields).await.status, StatusCode::OK);
    let notice = h.state.db.view(|db| db.notices.values().next().unwrap().clone());
    assert_eq!(notice.gift_id.as_deref(), Some(text(&gift, "id").as_str()), "{}", notice.location);
}

#[tokio::test]
async fn a_few_networks_cannot_close_the_notice_form() {
    let h = Harness::new();
    let fields = [("location", "x"), ("explanation", "y"), ("good_faith", "1")];
    for n in 0..17 {
        for _ in 0..3 {
            h.post_form_with(
                "/signaler",
                &fields,
                &[("x-forwarded-for", &format!("198.18.{n}.1"))],
            )
            .await;
        }
    }
    let honest =
        h.post_form_with("/signaler", &fields, &[("x-forwarded-for", "203.0.113.5")]).await;
    assert_eq!(honest.status, StatusCode::OK);
}
