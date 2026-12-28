//! (f) `reseller_licence`: neither demo store issues licence files, so this journey talks
//! to the partner API directly, as a third (in-test) partner whose tiny licence endpoint
//! issues **simulated** LCP licences (`ebc_demo_ereaders::lcp`: the shape of the flow, no
//! cryptography). The recipient presses `redeem`, the server fetches the licence from the
//! partner with a signed request and hands it over through a download session; the
//! reading system opens it, asks for the passphrase and fetches the publication.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ebc_demo_ereaders::fixtures::EpubBuilder;
use ebc_demo_ereaders::{
    DeviceProfile, DrmScheme, Error, FileFormat, ImportSource, LcpError, LicenceStep, Outcome,
    SimulatedLcpReader, SimulatedLicenceBuilder,
};
use ebc_demo_integration::{T0, World};
use serde_json::json;

use crate::support::{assert_lint_clean, browser, inbox, sha256_hex, third_partner};

const PARTNER_ID: &str = "librairie-lcp";
const PARTNER_SECRET: &str = "in-test-secret-librairie-lcp-0123456789";
const PASSPHRASE: &str = "horla-1887";

/// The in-test licence provider: `GET /licence` (signed by the core, `docs/api.md` §4.5) and `GET /pub/le-horla.epub` (the "protected" publication).
#[derive(Clone)]
struct Provider {
    base: String,
    publication: Arc<Vec<u8>>,
    licences_issued: Arc<AtomicUsize>,
    inbox: Arc<ebc_partner::CoreInbox>,
}

async fn licence(
    State(provider): State<Provider>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    let header = |name: &'static str| headers.get(name).and_then(|v| v.to_str().ok());
    let path = uri.path_and_query().map(|pq| pq.as_str()).unwrap_or_default();
    // The test's clock moves little: any second of the first hour after T0 will do.
    let at = header("x-ebc-timestamp").and_then(|t| t.parse().ok()).unwrap_or(0);
    if !(T0..T0 + 3600).contains(&at) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(request) = provider.inbox.licence_request(path, header, at) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let order = request.order_ref;
    let n = provider.licences_issued.fetch_add(1, Ordering::SeqCst) + 1;
    let document = SimulatedLicenceBuilder::new(
        &format!("lic-{order}-{n}"),
        "https://librairie-lcp.example",
        &format!("{}/pub/le-horla.epub", provider.base),
        PASSPHRASE,
    )
    .text_hint("Le mot de passe indiqué dans votre carte")
    .describing(&provider.publication)
    .build();
    ([(header::CONTENT_TYPE, "application/vnd.readium.lcp.license.v1.0+json")], document)
        .into_response()
}

async fn publication(State(provider): State<Provider>) -> Response {
    ([(header::CONTENT_TYPE, "application/epub+zip")], provider.publication.as_ref().clone())
        .into_response()
}

async fn start_provider() -> Provider {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let provider = Provider {
        inbox: Arc::new(inbox(PARTNER_ID, PARTNER_SECRET, &base)),
        base,
        publication: Arc::new(
            EpubBuilder::new("Le Horla", "Guy de Maupassant").with_lcp_marker().build(),
        ),
        licences_issued: Arc::new(AtomicUsize::new(0)),
    };
    let router = Router::new()
        .route("/licence", get(licence))
        .route("/pub/le-horla.epub", get(publication))
        .with_state(provider.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    provider
}

#[tokio::test]
async fn a_licence_gift_is_fetched_from_the_partner_and_opened_by_an_lcp_reader() {
    let provider = start_provider().await;
    let world = World::builder()
        .partner(third_partner(PARTNER_ID, "Librairie LCP (démo)", PARTNER_SECRET, &provider.base))
        .start()
        .await
        .unwrap();
    let api = world.partner_api_as(PARTNER_ID, PARTNER_SECRET);

    // --- the partner creates the gift (signed, idempotent) ---
    let request = json!({
        "order_ref": "LCP-2026-000001",
        "book": { "title": "Le Horla", "contributors": [{"name": "Guy de Maupassant"}], "language": "fr" },
        "giver_name": "Camille", "recipient_name": "Sacha", "message": "Frissons garantis.",
        "locale": "fr",
        "delivery": { "type": "reseller_licence", "format": "lcpl", "url": format!("{}/licence", provider.base) },
    });
    let created =
        api.post_json("/api/partner/v1/gifts", &request, Some("LCP-2026-000001")).await.unwrap();
    assert_eq!(created.status, 201, "{}", created.text());
    let gift = created.json();
    let claim_url = gift["claim_url"].as_str().unwrap().to_owned();
    let gift_id = gift["id"].as_str().unwrap().to_owned();
    // Replaying the creation returns the same gift and the same code.
    let replay =
        api.post_json("/api/partner/v1/gifts", &request, Some("LCP-2026-000001")).await.unwrap();
    assert_eq!((replay.status, &replay.json()["code"]), (201, &gift["code"]));
    // A licence URL on a host the partner did not declare is refused at creation.
    let mut elsewhere = request.clone();
    elsewhere["delivery"]["url"] = json!("http://127.0.0.1:9/licence");
    elsewhere["order_ref"] = json!("LCP-2026-000002");
    let refused = api.post_json("/api/partner/v1/gifts", &elsewhere, None).await.unwrap();
    assert_eq!(
        (refused.status, refused.error_code().as_deref()),
        (422, Some("redirect_host_not_allowed"))
    );

    // --- the recipient, in a reading application on a computer ---
    let mut app = browser(&world, DeviceProfile::thorium_desktop());
    assert!(app.open(&claim_url).await.unwrap().is_page());
    let page = app.page().unwrap();
    assert_eq!(page.status(), 200, "{}", page.text());
    assert_lint_clean(&app, "the licence gift page");
    assert_eq!(page.text_of("gift-title"), Some("Le Horla"));
    assert!(page.has("redeem") && !page.has("download"));
    let Outcome::Licence(file) = app.click("redeem").await.unwrap() else {
        panic!("pressing redeem did not hand a licence file to the reading system");
    };
    assert_eq!(file.format, FileFormat::Lcpl);
    assert!(file.file_name.ends_with(".lcpl"), "{}", file.file_name);
    assert!(file.url.path().starts_with("/d/"), "served through a download session");
    assert_eq!(provider.licences_issued.load(Ordering::SeqCst), 1);

    // --- the (simulated) LCP reading system ---
    let mut reader = SimulatedLcpReader::new(DeviceProfile::thorium_desktop()).unwrap();
    let step = reader.open_licence(&file.bytes, Some(&file.url)).await.unwrap();
    let LicenceStep::NeedsPassphrase(prompt) = step else {
        panic!("a first licence must ask for its passphrase: {step:?}");
    };
    assert_eq!(prompt.text_hint, "Le mot de passe indiqué dans votre carte");
    let wrong = reader.enter_passphrase("candide-1759").await.unwrap_err();
    assert!(matches!(wrong, Error::Lcp(LcpError::WrongPassphrase { .. })), "{wrong:?}");
    assert!(reader.library().is_empty());
    let entry = reader.enter_passphrase(PASSPHRASE).await.unwrap();
    assert_eq!((entry.title.as_str(), entry.format), ("Le Horla", FileFormat::Epub));
    assert_eq!(entry.sha256, sha256_hex(&provider.publication));
    assert_eq!(entry.drm, Some(DrmScheme::ReadiumLcp));
    assert!(matches!(entry.source, ImportSource::SimulatedLcp { .. }));

    // The same file in a plain browser download is refused by devices without LCP: the
    // licence path is what makes it readable.
    let mut kobo = browser(&world, DeviceProfile::kobo_clara());
    assert!(kobo.open(&format!("{}/pub/le-horla.epub", provider.base)).await.is_err());
    assert!(SimulatedLcpReader::new(DeviceProfile::kobo_clara()).is_err());

    // --- the server's view ---
    let status = api.gift_status(&gift_id).await.unwrap().json();
    assert_eq!(
        (status["status"].as_str(), status["downloads"].as_u64()),
        (Some("redeemed"), Some(1))
    );
    // Licence gifts are not "fulfilled" by an account: that confirmation is refused.
    let confirm = api
        .post_json(
            &format!("/api/partner/v1/gifts/{gift_id}/fulfilled"),
            &json!({ "account_ref": "acct_1" }),
            None,
        )
        .await
        .unwrap();
    assert_eq!((confirm.status, confirm.error_code().as_deref()), (409, Some("wrong_delivery")));

    // Another partner cannot see or touch this gift.
    let septante = world.partner_api(world.septante.kind);
    assert_eq!(septante.gift_status(&gift_id).await.unwrap().status, 404);
}
