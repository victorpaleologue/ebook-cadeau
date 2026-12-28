//! Protocol and key management: a signature is good for one purpose, one host, one use;
//! keys are strong, separate and can be rotated; secrets and codes stay out of files, logs
//! and error messages.

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use crate::common::*;
use axum::body::{Body, Bytes};
use axum::http::{Method, Request, StatusCode};
use ebc_model::{Delivery, FileFormat, GiftCode, PairCode};
use ebc_partner::{Purpose, Signer};
use ebc_server::{Config, FileStore, Keyring, PartnersFile, codes};
use serde_json::json;
use tower::ServiceExt;

const PROD_URL: &str = "https://ebk.example";
static STRONG: Computed = Computed::new(|| codes::hex(&codes::hmac_sha256(b"tests", b"strong")));
static OTHER: Computed = Computed::new(|| codes::hex(&codes::hmac_sha256(b"tests", b"other")));

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: std::collections::BTreeMap<String, String> =
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    move |name| map.get(name).cloned()
}

/// A production configuration with the given code secret and partners file text.
fn production(secret: &str, partners: &str) -> Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("partners.toml");
    std::fs::write(&file, partners).unwrap();
    Config::from_lookup(env(&[
        ("EBC_PUBLIC_URL", PROD_URL),
        ("EBC_CODE_SECRET", secret),
        ("EBC_PARTNERS", file.to_str().unwrap()),
    ]))
    .map_err(|e| e.to_string())
}

fn partner_toml(id: &str, secret: &str, extra: &str) -> String {
    format!(
        "[[partners]]\nid = \"{id}\"\nsecret = \"{secret}\"\nredirect_hosts = [\"store.example\"]\n{extra}\n"
    )
}

fn loopback_partner(c: &mut Config) {
    c.partners = vec![partner(&["127.0.0.1"], None), shelf()];
}

async fn redirect_gift(h: &Harness, order_ref: &str) -> (String, String) {
    let gift = h
        .partner_gift(
            json!({ "type": "reseller_redirect", "url": "http://127.0.0.1/activer" }),
            json!({ "order_ref": order_ref }),
        )
        .await;
    (gift["id"].as_str().unwrap().to_owned(), gift["code"].as_str().unwrap().to_owned())
}

// ----- signatures -----------------------------------------------------------------------

#[tokio::test]
async fn what_the_browser_receives_opens_no_file_endpoint() {
    let h = Harness::with(loopback_partner);
    let (id, code) = redirect_gift(&h, "ORD-1").await;
    let browser = h.post_form(&format!("/k/{code}/redeem"), &[]).await.location();
    let shop = start_shop().await;
    let query = browser.split_once('?').unwrap().1;
    let client = reqwest::Client::new();
    let url = shop.url(&format!("/ebc/file?{query}&ebc_claim=1"));
    assert_eq!(client.get(&url).send().await.unwrap().status(), StatusCode::FORBIDDEN);
    // Nor when its signature is moved to the headers.
    let seen = query_of(&browser);
    let mut moved = client.get(&url);
    for (name, value) in [
        ("x-ebc-partner", PARTNER_ID.to_owned()),
        ("x-ebc-key", seen["ebc_key"].clone()),
        ("x-ebc-timestamp", seen["ebc_ts"].clone()),
        ("x-ebc-nonce", "0123456789abcdef".to_owned()),
        ("x-ebc-signature", format!("hmac-sha256={}", seen["ebc_sig"])),
    ] {
        moved = moved.header(name, value);
    }
    assert_eq!(moved.send().await.unwrap().status(), StatusCode::FORBIDDEN);
    // The core's own request is accepted, and its URL holds no credential.
    let url = shop.url("/ebc/file");
    h.state
        .db
        .update(|db| {
            db.gifts.get_mut(&id).unwrap().delivery =
                Delivery::PartnerFile { format: FileFormat::Epub, url };
        })
        .unwrap();
    let claimed = h.post_form(&format!("/k/{code}/download"), &[]).await;
    assert_eq!(claimed.status, StatusCode::SEE_OTHER);
    let asked = shop.requests().pop().unwrap();
    assert!(genuine(&asked, Purpose::LinkRequest).is_some());
    assert!(!asked.path_and_query.contains("sig"), "{}", asked.path_and_query);
}

#[tokio::test]
async fn a_request_signed_for_another_partner_or_another_service_is_refused() {
    let shared = secret(&STRONG);
    let h = Harness::with(|c| {
        // The registry refuses this (see below); the signature does too.
        let mut a = partner(&["store.example"], None);
        a.keys = Keyring::new(shared.clone());
        let mut b = a.clone();
        b.id = "autre".to_owned();
        c.partners = vec![a, b];
    });
    let path = "/api/partner/v1/gifts/g_unknown";
    let signer = Signer::Shared(shared);
    let nonce = fresh_nonce();
    let good =
        signed_headers(&signer, PARTNER_ID, "ebk.example", &Method::GET, path, b"", T0, &nonce);
    let mut stolen: Vec<(&str, &str)> = good.iter().map(|(k, v)| (*k, v.as_str())).collect();
    stolen[0].1 = "autre";
    assert_eq!(
        h.call(Method::GET, path, &stolen, Body::empty()).await.status,
        StatusCode::UNAUTHORIZED
    );
    // Signed for a test instance with the same secret.
    let elsewhere = signed_headers(
        &signer,
        PARTNER_ID,
        "test.ebk.example",
        &Method::GET,
        path,
        b"",
        T0,
        &nonce,
    );
    let elsewhere: Vec<(&str, &str)> = elsewhere.iter().map(|(k, v)| (*k, v.as_str())).collect();
    assert_eq!(
        h.call(Method::GET, path, &elsewhere, Body::empty()).await.status,
        StatusCode::UNAUTHORIZED
    );
    let toml = format!("{}{}", partner_toml("a", &STRONG, ""), partner_toml("b", &STRONG, ""));
    assert!(PartnersFile::parse(&toml, false).unwrap_err().to_string().contains("share a key"));
}

#[tokio::test]
async fn replays_are_refused_after_a_restart_and_at_both_ends_of_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Arc::new(FileStore::open(dir.path()).unwrap());
    let first = Harness::with_store(open(), loopback_partner);
    let (id, code) = redirect_gift(&first, "ORD-1").await;
    let path = format!("/api/partner/v1/gifts/{id}/reissue");
    let signer = Signer::Shared(secret(PARTNER_SECRET));
    let nonce = fresh_nonce();
    // As far in the future as the window allows.
    let send = |h: Harness| {
        let (signer, path) = (signer.clone(), path.clone());
        async move {
            let reply = h
                .signed_with(
                    &signer,
                    (PARTNER_ID, T0 + 300, &nonce),
                    Method::POST,
                    &path,
                    Bytes::new(),
                    &[],
                )
                .await;
            (h, reply)
        }
    };
    let (first, reissued) = send(first).await;
    let new_code = reissued.json()["code"].as_str().unwrap().to_owned();
    assert_ne!(new_code, code);
    drop(first);
    let mut h = Harness::with_store(open(), loopback_partner);
    for at in [T0 + 1, T0 + 599, T0 + 600, T0 + 601, T0 + 5_000] {
        h.clock.set(at);
        h.state.maintain().unwrap();
        let (back, again) = send(h).await;
        h = back;
        let same = again.status == StatusCode::OK && again.json()["code"] == new_code.as_str();
        assert!(same || again.status == StatusCode::UNAUTHORIZED, "at {at}: {}", again.status);
    }
    assert_eq!(h.get(&format!("/k/{new_code}")).await.status, StatusCode::OK);
}

#[tokio::test]
async fn extreme_timestamps_and_oversized_unsigned_bodies_are_refused_at_once() {
    struct Zeros {
        left: usize,
        pulled: Arc<AtomicUsize>,
    }
    impl tokio::io::AsyncRead for Zeros {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            let n = self.left.min(buf.remaining()).min(64 * 1024);
            buf.put_slice(&vec![0u8; n]);
            self.left -= n;
            self.pulled.fetch_add(n, Ordering::SeqCst);
            Poll::Ready(Ok(()))
        }
    }
    let h = Harness::new();
    let path = "/api/partner/v1/gifts/g_00000000000000000000000000000000/card.pdf";
    let signature = format!("hmac-sha256={}", "0".repeat(64));
    for (timestamp, signature) in [
        (i64::MIN.to_string(), signature.as_str()),
        (i64::MAX.to_string(), signature.as_str()),
        ("999999999999".to_owned(), signature.as_str()),
        (T0.to_string(), "hmac-sha256=00"),
        (T0.to_string(), "v1=00"),
    ] {
        let pulled = Arc::new(AtomicUsize::new(0));
        let body = Zeros { left: h.state.config.max_card_pdf_bytes, pulled: pulled.clone() };
        let request = Request::builder()
            .method(Method::PUT)
            .uri(path)
            .header("x-ebc-partner", PARTNER_ID)
            .header("x-ebc-key", "0123456789abcdef")
            .header("x-ebc-nonce", "0123456789abcdef")
            .header("x-ebc-timestamp", timestamp)
            .header("x-ebc-signature", signature)
            .body(Body::from_stream(tokio_util::io::ReaderStream::new(body)))
            .unwrap();
        assert_eq!(h.send(request).await.status, StatusCode::UNAUTHORIZED);
        assert!(pulled.load(Ordering::SeqCst) < 1024 * 1024, "nothing is buffered");
    }
}

// ----- keys -----------------------------------------------------------------------------

#[test]
fn production_refuses_weak_published_and_shared_secrets_and_plain_http() {
    assert!(production(&STRONG, &partner_toml("p", &OTHER, "")).is_ok(), "control");
    let published = "ebc-test-code-secret-not-for-production";
    for weak in [
        published,
        // The one of the test vectors, and the seed of the sample key pair.
        "8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01",
        "ebc_sk_9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        "aaaaaaaaaaaaaaaa",
        "0123456789012345",
        "motdepasse123456",
    ] {
        assert!(production(weak, "").is_err(), "EBC_CODE_SECRET={weak}");
        assert!(production(&STRONG, &partner_toml("p", weak, "")).is_err(), "partner {weak}");
    }
    let dev = include_str!("../../partners.dev.toml").replace("127.0.0.1", "store.example");
    assert!(production(&STRONG, &dev).is_err(), "the development partners file");
    for (extra, what) in [
        ("webhook_url = \"http://store.example/hook\"", "http webhook"),
        ("webhook_url = \"https://10.0.0.1/hook\"", "private webhook"),
        ("successor_url = \"https://elsewhere.example/\"", "successor off the allow-list"),
        ("successor_url = \"http://store.example/\"", "http successor"),
        ("max_claims = 11", "too many claims"),
        ("partnerfile = true", "a misspelt member"),
        ("public_key = \"ebc_pk_00\"", "a broken key"),
    ] {
        assert!(production(&STRONG, &partner_toml("p", &OTHER, extra)).is_err(), "{what}");
    }
    for (name, value) in [
        ("EBC_PRINTER_URL", "http://printer.example"),
        ("EBC_DEV_MODE", "1"),
        ("EBC_PUBLIC_URL", "http://ebk.example"),
        ("EBC_PUBLIC_URL", "https://127.0.0.1"),
    ] {
        let mut pairs = vec![("EBC_PUBLIC_URL", PROD_URL), ("EBC_CODE_SECRET", &STRONG)];
        pairs.push((name, value));
        assert!(Config::from_lookup(env(&pairs)).is_err(), "{name}={value}");
    }
}

#[tokio::test]
async fn a_production_service_accepts_no_plain_http_link() {
    let h = Harness::with(|c| {
        c.dev_mode = false;
        c.partners = vec![partner(&["files.store.example"], None)];
    });
    for (url, expected) in [
        ("http://files.store.example/f", StatusCode::UNPROCESSABLE_ENTITY),
        ("https://files.store.example:8443/f", StatusCode::UNPROCESSABLE_ENTITY),
        ("https://files.store.example/f", StatusCode::CREATED),
    ] {
        let body = json!({ "book": { "title": "Un" },
            "delivery": { "type": "partner_file", "format": "epub", "url": url } });
        let reply = h.partner_json(Method::POST, "/api/partner/v1/gifts", &body, &[]).await;
        assert_eq!(reply.status, expected, "{url}: {}", reply.text());
    }
    let csp = h.get("/e").await.header("content-security-policy").to_owned();
    assert!(csp.contains("https://files.store.example") && !csp.contains("http://"), "{csp}");
    assert_eq!(h.get("/").await.header("strict-transport-security"), "max-age=31536000");
}

/// `localhost` stands for a partner's own name whose DNS record points at an internal
/// address: past the text check, so only the check of the resolved address stops it.
#[tokio::test]
async fn names_that_resolve_to_private_addresses_are_never_reached() {
    let internal = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://localhost:{}/x", internal.local_addr().unwrap().port());
    let h = Harness::with(|c| {
        c.dev_mode = false;
        c.partners = vec![partner(&["store.example"], None)];
    });
    let gift = h
        .partner_gift(
            json!({ "type": "partner_file", "format": "epub", "url": "https://store.example/f" }),
            json!({}),
        )
        .await;
    h.state
        .db
        .update(|db| {
            for gift in db.gifts.values_mut() {
                gift.delivery =
                    Delivery::PartnerFile { format: FileFormat::Epub, url: url.clone() };
            }
        })
        .unwrap();
    let path = format!("/k/{}/download", gift["code"].as_str().unwrap());
    assert_eq!(h.post_form(&path, &[]).await.status, StatusCode::BAD_GATEWAY);
    let reached =
        tokio::time::timeout(std::time::Duration::from_millis(100), internal.accept()).await;
    assert!(reached.is_err(), "the internal address was contacted");
}

#[tokio::test]
async fn printed_cards_survive_a_rotation_of_the_code_secret() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Arc::new(FileStore::open(dir.path()).unwrap());
    let with_keys = |keys: Keyring| {
        Harness::with_store(open(), |c| {
            c.code_keys = keys;
            loopback_partner(c);
        })
    };
    let old = with_keys(Keyring::new(secret(&OTHER)));
    let (id, code) = redirect_gift(&old, "ORD-1").await;
    drop(old);
    let new = with_keys(Keyring::with_previous(secret(&STRONG), Some(secret(&OTHER))));
    new.state.check_before_serving().unwrap();
    assert_eq!(new.get(&format!("/k/{code}")).await.status, StatusCode::OK);
    // Its card can still be rendered, and a new gift uses the new secret.
    let again =
        new.partner(Method::GET, &format!("/api/partner/v1/gifts/{id}/code"), "", &[]).await;
    assert_eq!(again.json()["code"], code.as_str());
    let (newer, _) = redirect_gift(&new, "ORD-2").await;
    let key = new.state.db.view(|db| db.gifts[&newer].code_key_id.clone());
    assert_eq!(key, secret(&STRONG).key_id());
    drop(new);
    // Dropping the old secret too early is refused before a single visitor is told "unknown".
    let lost = with_keys(Keyring::new(secret(&STRONG)));
    assert!(lost.state.check_before_serving().unwrap_err().to_string().contains("1 live gifts"));
}

#[tokio::test]
async fn a_partner_secret_is_rotated_with_an_overlap() {
    let toml = partner_toml("p", &STRONG, &format!("previous_secret = \"{OTHER}\""));
    let file = PartnersFile::parse(&toml, false).unwrap();
    let h = Harness::with(|c| c.partners = file.partners);
    let path = "/api/partner/v1/gifts/g_unknown";
    for (with, expected) in [
        (&*STRONG, StatusCode::NOT_FOUND),
        (&*OTHER, StatusCode::NOT_FOUND),
        (PARTNER_SECRET, StatusCode::UNAUTHORIZED),
    ] {
        let nonce = fresh_nonce();
        let signer = Signer::Shared(secret(with));
        let reply =
            h.signed_with(&signer, ("p", T0, &nonce), Method::GET, path, Bytes::new(), &[]).await;
        assert_eq!(reply.status, expected);
    }
}

#[test]
fn configuration_errors_and_debug_output_never_quote_a_secret() {
    for broken in [
        format!("[[partners]]\nid = \"p\"\nsecret = \"{STRONG}\" oops\n"),
        format!("[[partners]]\nid = \"p\"\nsecret = {STRONG}\n"),
        format!("[[partners]]\nid = \"p\"\nsecret = \"{STRONG}\"\nmax_claims = \"{STRONG}\"\n"),
        format!("[[partners]]\nid = \"p\"\nsecret = [\"{STRONG}\"]\n"),
        partner_toml("p", &STRONG[..40], ""),
    ] {
        let error = PartnersFile::parse(&broken, false).unwrap_err().to_string();
        assert!(!error.contains(&STRONG[..16]), "{error}");
    }
    let error = PartnersFile::parse("[[partners]]\nid = \"p\"\nsecret = oops\n", false);
    assert!(error.unwrap_err().to_string().contains("line 3"));
    let config = production(&STRONG, &partner_toml("p", &OTHER, "")).unwrap();
    let shown = format!("{config:?}");
    assert!(!shown.contains(&STRONG[..16]) && !shown.contains(&OTHER[..16]), "{shown}");
}

// ----- codes and logs ---------------------------------------------------------------------

#[tokio::test]
async fn the_data_directory_holds_no_code_token_or_link() {
    let dir = tempfile::tempdir().unwrap();
    let h = Harness::with_store(Arc::new(FileStore::open(dir.path()).unwrap()), |_| {});
    let gift = h.file_gift(json!({})).await;
    let code = gift["code"].as_str().unwrap().to_owned();
    let pair = h.post_form(&format!("/k/{code}/pair"), &[]).await.text_of("pair-code");
    let location = h.post_form(&format!("/k/{code}/download"), &[]).await.location();
    let token = location.split('/').nth(2).unwrap().to_owned();
    assert_eq!(token.len(), 32);
    for file in ["db.json", "audit.log"] {
        let text = std::fs::read_to_string(dir.path().join(file)).unwrap();
        for secret in [&code, &pair, &pair.replace('-', ""), &token, "/dl/le-horla.epub"] {
            assert!(!text.contains(secret), "{file}: {secret}");
        }
    }
    let log = std::fs::read_to_string(dir.path().join("audit.log")).unwrap();
    for personal in ["Camille", "Sacha", "anniversaire", "SHELF-000123"] {
        assert!(!log.contains(personal), "{personal}");
    }
}

#[test]
fn derived_codes_are_uniform_and_distinct() {
    const N: usize = 40_000;
    let mut counts = [[0f64; 20]; GiftCode::LEN];
    let mut seen = std::collections::HashSet::new();
    for i in 0..N {
        let nonce = codes::hex(&codes::hmac_sha256(b"uniformity", &i.to_be_bytes())[..16]);
        let (code, _) = codes::derive_gift_code(b"secret", &nonce, 0).unwrap();
        for (position, symbol) in code.symbols().into_iter().enumerate() {
            counts[position][usize::from(symbol)] += 1.0;
        }
        assert!(seen.insert(code.compact()));
    }
    // Chi-square with 19 degrees of freedom: 60 is beyond p = 10^-5.
    let expected = N as f64 / 20.0;
    for (position, row) in counts.iter().enumerate() {
        let chi2: f64 = row.iter().map(|c| (c - expected).powi(2) / expected).sum();
        assert!(chi2 < 60.0, "position {position}: chi2 = {chi2:.1}");
    }
}

/// What the README says about guessing, computed from the limits in force.
#[test]
fn guessing_stays_hopeless_with_the_default_limits() {
    let c = Config::for_tests();
    let windows_per_year = 365.25 * 144.0;
    let per_year = |networks: f64, live: f64| {
        (f64::from(c.rate_unknown_global_per_10min) + networks) * windows_per_year * live
            / GiftCode::SPACE as f64
    };
    assert!(per_year(65_536.0, 1e5) < 2.0);
    let pairs =
        f64::from(c.rate_unknown_global_per_10min) * windows_per_year / PairCode::SPACE as f64;
    assert!(pairs < 0.5);
}

#[derive(Clone, Default)]
struct LogBuf(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogBuf {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuf {
    type Writer = LogBuf;
    fn make_writer(&'a self) -> LogBuf {
        self.clone()
    }
}

#[tokio::test]
async fn a_failed_request_to_a_partner_logs_no_url() {
    // A port nothing listens on.
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let host = format!("127.0.0.1:{port}");
    let h = Harness::with(|c| c.partners = vec![partner(&[host.as_str()], None)]);
    let gift = h
        .partner_gift(
            json!({ "type": "reseller_licence", "format": "lcpl", "url": format!("http://{host}/lcp/licence") }),
            json!({}),
        )
        .await;
    let logs = LogBuf::default();
    let subscriber = tracing_subscriber::fmt().with_writer(logs.clone()).with_ansi(false).finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let path = format!("/k/{}/redeem", gift["code"].as_str().unwrap());
    assert_eq!(h.post_form(&path, &[]).await.status, StatusCode::BAD_GATEWAY);
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("the partner did not answer"), "{text}");
    for hidden in ["ebc_gift", "/lcp/licence", "hmac-sha256", gift["code"].as_str().unwrap()] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}

#[tokio::test]
async fn a_client_that_never_finishes_its_headers_is_disconnected() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    assert!(Config::for_tests().header_read_timeout_secs <= 30, "bounded by default");
    let h = Harness::with(|c| c.header_read_timeout_secs = 2);
    // Mounted exactly as src/main.rs mounts it.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = h.state.clone();
    tokio::spawn(async move {
        ebc_server::serve(listener, state, std::future::pending()).await.unwrap();
    });
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n").await.unwrap(); // never ends
    // A well-behaved client on another connection is served meanwhile.
    let mut other = tokio::net::TcpStream::connect(addr).await.unwrap();
    other
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut answer = String::new();
    other.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    let mut buf = [0u8; 64];
    let read =
        tokio::time::timeout(std::time::Duration::from_millis(500), stream.read(&mut buf)).await;
    assert!(
        matches!(read, Ok(Ok(0)) | Ok(Err(_)))
            || matches!(read, Ok(Ok(n)) if buf[..n].starts_with(b"HTTP/1.1 408")),
        "the connection is still held open by the server"
    );
}

#[tokio::test]
async fn a_partner_cannot_touch_another_partners_gift() {
    let h = Harness::new();
    let gift = h.file_gift(json!({})).await;
    let (id, code) = (gift["id"].as_str().unwrap(), gift["code"].as_str().unwrap());
    let base = format!("/api/partner/v1/gifts/{id}");
    let png = b"\x89PNG\r\n\x1a\n0000".to_vec();
    for (method, path, body) in [
        (Method::GET, base.clone(), Vec::new()),
        (Method::GET, format!("{base}/code"), Vec::new()),
        (Method::GET, format!("{base}/card.pdf"), Vec::new()),
        (Method::PUT, format!("{base}/card.pdf"), b"%PDF-1.7".to_vec()),
        (Method::PUT, format!("{base}/cover"), png),
        (Method::POST, format!("{base}/cancel"), Vec::new()),
        (Method::POST, format!("{base}/suspend"), Vec::new()),
        (Method::POST, format!("{base}/resume"), Vec::new()),
        (Method::POST, format!("{base}/forget"), Vec::new()),
        (Method::POST, format!("{base}/reissue"), Vec::new()),
        (Method::POST, format!("{base}/fulfilled"), br#"{"account_ref":"x"}"#.to_vec()),
        (Method::POST, format!("{base}/print-orders"), b"{}".to_vec()),
        (
            Method::POST,
            "/api/partner/v1/lookup".to_owned(),
            json!({ "code": code }).to_string().into_bytes(),
        ),
    ] {
        let reply = h.partner(method.clone(), &path, body, &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {path}: {}", reply.text());
    }
    let list = h.partner(Method::GET, "/api/partner/v1/gifts", "", &[]).await.json();
    assert_eq!(list["gifts"], json!([]));
    assert_eq!(h.get(&format!("/k/{code}")).await.status, StatusCode::OK);
}

#[tokio::test]
async fn partner_links_stay_on_the_allow_list() {
    let smtp = SmtpSink::start().await;
    let smtp_url = smtp.url();
    let h = Harness::with(|c| {
        c.smtp_url = Some(smtp_url);
        c.failed_claims_per_10min = 0;
    });
    let outside = Receiver::start(|_| (StatusCode::OK, b"outside".to_vec())).await;
    let port = outside.addr.port();
    for target in [
        format!("http://localhost:{port}/x"),
        format!("http://127.0.0.1@localhost:{port}/x"),
        format!("http://127.0.0.1:x@localhost:{port}/x"),
        "https://127.0.0.1.evil.example/x".to_owned(),
        "file:///etc/passwd".to_owned(),
        "javascript:alert(1)".to_owned(),
        "//evil.example/x".to_owned(),
        "http://127.0.0.1/\r\nSet-Cookie: a=b".to_owned(),
    ] {
        for see_other in [false, true] {
            let answer = target.clone();
            if see_other && answer.contains('\r') {
                continue;
            }
            let shop = Receiver::start(move |_| {
                if see_other {
                    (StatusCode::SEE_OTHER, answer.clone().into_bytes())
                } else {
                    let link = json!({ "download_url": answer });
                    (StatusCode::OK, link.to_string().into_bytes())
                }
            })
            .await;
            let gift = h.file_gift_at(&shop, "/f", json!({})).await;
            let code = gift["code"].as_str().unwrap();
            let reply = h.post_form(&format!("/k/{code}/download"), &[]).await;
            assert_eq!(reply.status, StatusCode::BAD_GATEWAY, "{target}");
            let sent =
                h.post_form(&format!("/k/{code}/send"), &[("device_email", "a@kindle.com")]).await;
            assert_eq!(sent.status, StatusCode::BAD_GATEWAY, "{target}");
        }
    }
    assert!(outside.requests().is_empty() && smtp.messages().is_empty());
}

#[tokio::test]
async fn a_mail_body_cannot_inject_smtp_commands() {
    const PDF: &[u8] =
        b"%PDF-1.4\n1 0 obj\n<< >>\nendobj\n.\nMAIL FROM:<intrus@exemple.fr>\n%%EOF\n";
    let sink = SmtpSink::start().await;
    let shop = Receiver::start(|request| {
        if request.path_and_query.starts_with("/dl/") {
            return (StatusCode::OK, PDF.to_vec());
        }
        let host = request.headers["host"].to_str().unwrap();
        (
            StatusCode::OK,
            json!({ "download_url": format!("http://{host}/dl/a.pdf") }).to_string().into_bytes(),
        )
    })
    .await;
    let url = sink.url();
    let h = Harness::with(|c| {
        c.smtp_url = Some(url);
        c.send_from = "livraison@ebk.example".to_owned();
    });
    let delivery = json!({ "type": "partner_file", "format": "pdf", "url": shop.url("/ebc/file") });
    let gift = h.file_gift_at(&shop, "/ebc/file", json!({ "delivery": delivery })).await;
    let path = format!("/k/{}/send", gift["code"].as_str().unwrap());
    let sent = h.post_form(&path, &[("device_email", "sacha@kindle.com")]).await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.text());
    let raw = sink.messages()[0].data.clone();
    let wire = String::from_utf8_lossy(&raw);
    assert!(!wire.contains("\n.\n") && !wire.contains("\nMAIL FROM:"), "{wire}");
}

/// Nested JSON in a signed request is refused, not followed until the stack is gone.
#[tokio::test]
async fn deeply_nested_json_is_refused() {
    let h = Harness::new();
    for body in [
        format!(r#"{{"book":{}1{}}}"#, "[".repeat(30_000), "]".repeat(30_000)),
        format!("{}1{}", r#"{"a":"#.repeat(9_000), "}".repeat(9_000)),
    ] {
        let reply = h.shelf(Method::POST, "/api/partner/v1/gifts", body).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }
    let app = h.app.clone();
    let alive = Request::builder().uri("/healthz").body(Body::empty()).unwrap();
    assert_eq!(app.oneshot(alive).await.unwrap().status(), StatusCode::OK);
}
