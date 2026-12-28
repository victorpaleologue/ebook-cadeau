//! What the shelf's HTTP tests share: EPUB fixtures, a mock core that checks every
//! signature with the partner protocol's own verifier, a shelf in memory and a browser.

#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs, dead_code, unreachable_pub)]

use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{OriginalUri, Path, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ebc_model::GiftCode;
use ebc_partner::{Keyring, Purpose, Received, Secret, SecretPolicy, Signer, Verifier, sha256_hex};
use ebc_shelf::{AppState, Config, ManualClock, MemoryMailer, MemoryStore};
use http_body_util::BodyExt;
use tower::ServiceExt;

pub const T0: i64 = 1_794_441_600;
pub const DAY: i64 = 86_400;
pub const OPERATOR: &str = "moderation@etagere.test";
pub const AUTHOR: &str = "autrice@exemple.fr";
pub const ISBN: &str = "9782070360024";

// ----- files ------------------------------------------------------------------------------

/// A small valid EPUB 3, with `isbn` in its metadata and extra entries.
pub fn epub(title: &str, isbn: Option<&str>, extra: &[(&str, &[u8])]) -> Vec<u8> {
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::DEFAULT.compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::DEFAULT.compression_method(CompressionMethod::Deflated);
    let id = isbn.map_or("urn:uuid:0".to_owned(), |i| format!("urn:isbn:{i}"));
    let opf = format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">{id}</dc:identifier><dc:title>{title}</dc:title><dc:language>fr</dc:language></metadata><manifest><item id="t" href="text.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="t"/></spine></package>"#
    );
    let text = format!("<html><body><p>{title}</p></body></html>");
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    let fixed: [(&str, &[u8]); 3] = [
        ("META-INF/container.xml", container.as_bytes()),
        ("OEBPS/package.opf", opf.as_bytes()),
        ("OEBPS/text.xhtml", text.as_bytes()),
    ];
    for (name, content) in fixed.iter().chain(extra) {
        zip.start_file(*name, deflated).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

// ----- the mock core ----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreGift {
    pub id: String,
    pub order: String,
    pub status: String,
    pub code: GiftCode,
    pub body: serde_json::Value,
}

#[derive(Clone)]
pub struct Core {
    keys: Keyring,
    audience: Arc<Mutex<String>>,
    pub calls: Arc<Mutex<Vec<String>>>,
    pub gifts: Arc<Mutex<Vec<CoreGift>>>,
    /// Every request is answered `503`.
    pub down: Arc<Mutex<bool>>,
    /// Suspensions and cancellations are answered after this many milliseconds.
    pub hang_ms: Arc<Mutex<u64>>,
    /// The gift is created but the answer is lost (`500`).
    pub lose_answers: Arc<Mutex<bool>>,
}

impl Core {
    /// Says that a gift is in another state at the core.
    pub fn set_status(&self, id: &str, status: &str) {
        let mut gifts = self.gifts.lock().unwrap();
        gifts.iter_mut().find(|g| g.id == id).unwrap().status = status.to_owned();
    }
    pub fn status(&self, core_id: &str) -> String {
        self.gifts.lock().unwrap().iter().find(|g| g.id == core_id).unwrap().status.clone()
    }

    pub fn code(&self, core_id: &str) -> GiftCode {
        self.gifts.lock().unwrap().iter().find(|g| g.id == core_id).unwrap().code
    }

    /// Checks the signature as the core does (its clock is not the test's: the window is
    /// checked by the partner crate's own tests).
    fn check(&self, method: &str, target: &str, headers: &HeaderMap, body: &[u8]) {
        let received =
            Received::from_lookup(|name| headers.get(name).and_then(|v| v.to_str().ok())).unwrap();
        assert_eq!(received.partner, "etagere");
        let audience = self.audience.lock().unwrap().clone();
        Verifier::Shared(&self.keys)
            .verify(
                &received,
                Purpose::PartnerRequest,
                &audience,
                method,
                target,
                &sha256_hex(body),
            )
            .expect("a request with a wrong signature reached the core");
    }
}

fn code_json(gift: &CoreGift) -> serde_json::Value {
    serde_json::json!({
        "id": gift.id, "code": gift.code.compact(), "code_display": gift.code.grouped(),
        "claim_url": format!("http://core.test/k/{}", gift.code.compact()), "status": gift.status,
    })
}

fn api_error(status: StatusCode, code: &str) -> Response {
    (status, axum::Json(serde_json::json!({ "error": { "code": code, "message": "" } })))
        .into_response()
}

async fn create(
    State(core): State<Core>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if *core.down.lock().unwrap() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    core.check("POST", uri.path_and_query().unwrap().as_str(), &headers, &body);
    let request: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(request["delivery"]["type"], "partner_file");
    let order = request["order_ref"].as_str().unwrap().to_owned();
    assert_eq!(headers.get("idempotency-key").unwrap().to_str().unwrap(), order);
    let mut gifts = core.gifts.lock().unwrap();
    let known = gifts.iter().find(|g| g.order == order).cloned();
    let gift = known.unwrap_or_else(|| {
        let n = gifts.len() + 1;
        let gift = CoreGift {
            id: format!("g_{n}"),
            order: order.clone(),
            status: "created".to_owned(),
            code: GiftCode::from_payload(1_000 + n as u64).unwrap(),
            body: request.clone(),
        };
        gifts.push(gift.clone());
        gift
    });
    assert_eq!(gift.body, request, "the same key with another body");
    core.calls.lock().unwrap().push(format!("create {} {order}", gift.id));
    if *core.lose_answers.lock().unwrap() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    (StatusCode::CREATED, axum::Json(code_json(&gift))).into_response()
}

async fn action(
    State(core): State<Core>,
    Path((id, action)): Path<(String, String)>,
    method: Method,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if *core.down.lock().unwrap() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    core.check(method.as_str(), uri.path_and_query().unwrap().as_str(), &headers, &body);
    core.calls.lock().unwrap().push(format!("{action} {id}"));
    let hang = *core.hang_ms.lock().unwrap();
    if hang > 0 && matches!(action.as_str(), "cancel" | "suspend") {
        tokio::time::sleep(std::time::Duration::from_millis(hang)).await;
    }
    if action == "card.pdf" {
        return (
            [("content-type", "application/pdf"), ("x-ebc-card-warnings", "cover_credit_missing")],
            b"%PDF-1.7 card".to_vec(),
        )
            .into_response();
    }
    let mut gifts = core.gifts.lock().unwrap();
    let Some(gift) = gifts.iter_mut().find(|g| g.id == id) else {
        return api_error(StatusCode::NOT_FOUND, "not_found");
    };
    match action.as_str() {
        "cancel" => gift.status = "cancelled".to_owned(),
        "suspend" => gift.status = "suspended".to_owned(),
        "resume" => gift.status = "created".to_owned(),
        "reissue" => gift.code = GiftCode::from_payload(gift.code.payload() + 500_000).unwrap(),
        "code" | "forget" => {}
        other => panic!("unexpected action {other}"),
    }
    axum::Json(code_json(gift)).into_response()
}

/// `GET …/gifts/{id}`.
async fn status(
    State(core): State<Core>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Response {
    core.check("GET", uri.path(), &headers, b"");
    match core.gifts.lock().unwrap().iter().find(|g| g.id == id) {
        Some(g) => axum::Json(serde_json::json!({ "status": g.status })).into_response(),
        None => api_error(StatusCode::NOT_FOUND, "not_found"),
    }
}

async fn lookup(
    State(core): State<Core>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if *core.down.lock().unwrap() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    core.check("POST", uri.path_and_query().unwrap().as_str(), &headers, &body);
    core.calls.lock().unwrap().push("lookup".to_owned());
    let request: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let code = GiftCode::parse_typed(request["code"].as_str().unwrap()).unwrap();
    let gifts = core.gifts.lock().unwrap();
    match gifts.iter().find(|g| g.code == code) {
        Some(g) => {
            axum::Json(serde_json::json!({ "id": g.id, "order_ref": g.order, "status": g.status }))
                .into_response()
        }
        None => api_error(StatusCode::NOT_FOUND, "not_found"),
    }
}

pub async fn start_core(secret: &str) -> (String, Core) {
    let secret = Secret::parse(secret, SecretPolicy::Development).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let core = Core {
        keys: Keyring::new(secret),
        audience: Arc::new(Mutex::new(host.clone())),
        calls: Arc::default(),
        gifts: Arc::default(),
        down: Arc::default(),
        hang_ms: Arc::default(),
        lose_answers: Arc::default(),
    };
    let router = Router::new()
        .route("/api/partner/v1/gifts", post(create))
        .route("/api/partner/v1/lookup", post(lookup))
        .route("/api/partner/v1/gifts/{id}", get(status))
        .route("/api/partner/v1/gifts/{id}/{action}", get(action).post(action))
        .with_state(core.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (format!("http://{host}"), core)
}

// ----- the shelf under test -----------------------------------------------------------------

pub struct Shelf {
    pub state: AppState,
    pub router: Router,
    pub mail: Arc<MemoryMailer>,
    pub clock: Arc<ManualClock>,
    pub store: Arc<MemoryStore>,
    pub core: Core,
}

impl Shelf {
    /// Lets `seconds` go by with the periodic work running, as on a shelf that is up: a clock
    /// that leaps is not believed.
    pub async fn live(&self, seconds: i64) {
        self.state.maintain().await;
        for _ in 0..seconds / DAY {
            self.clock.advance(DAY);
            self.state.purge();
        }
        self.clock.advance(seconds % DAY);
        self.state.maintain().await;
    }
}

pub async fn shelf_with(tweak: impl FnOnce(&mut Config)) -> Shelf {
    let mut config = Config::for_tests();
    let (base, core) = start_core(&config.partner_secret).await;
    config.core_url = base.clone();
    config.core_public_url = base;
    tweak(&mut config);
    let mail = Arc::new(MemoryMailer::new());
    let clock = Arc::new(ManualClock::new(T0));
    let store = Arc::new(MemoryStore::new());
    let state = AppState::builder(config)
        .mailer(mail.clone())
        .clock(clock.clone())
        .store(store.clone())
        .build()
        .unwrap();
    Shelf { router: ebc_shelf::app(state.clone()), state, mail, clock, store, core }
}

pub async fn shelf() -> Shelf {
    shelf_with(|_| {}).await
}

#[derive(Debug)]
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("")
    }
    pub fn location(&self) -> &str {
        self.header("location")
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

pub async fn read(response: Response) -> Reply {
    let (status, headers) = (response.status(), response.headers().clone());
    let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
    Reply { status, headers, body }
}

/// A browser: keeps cookies, remembers the form token of the last page.
#[derive(Clone)]
pub struct Browser<'a> {
    pub shelf: &'a Shelf,
    pub cookies: Vec<(String, String)>,
    pub csrf: Option<String>,
    pub ip: String,
}

pub fn encode(fields: &[(&str, &str)]) -> String {
    let enc = |v: &str| {
        percent_encoding::utf8_percent_encode(v, percent_encoding::NON_ALPHANUMERIC).to_string()
    };
    fields.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

fn find_csrf(html: &str) -> Option<String> {
    let at = html.find("name=\"csrf\" value=\"")?;
    let rest = &html[at + 19..];
    Some(rest[..rest.find('"')?].to_owned())
}

impl<'a> Browser<'a> {
    pub fn new(shelf: &'a Shelf) -> Self {
        Self::at(shelf, "192.0.2.10")
    }

    /// A browser on the network of `ip`.
    pub fn at(shelf: &'a Shelf, ip: &str) -> Self {
        Self { shelf, cookies: Vec::new(), csrf: None, ip: ip.to_owned() }
    }

    pub fn session(&self) -> Option<&str> {
        self.cookies.iter().find(|(n, _)| n == "ebc_shelf").map(|(_, v)| v.as_str())
    }

    pub async fn send(&mut self, request: Request<Body>) -> Reply {
        let reply = read(self.shelf.router.clone().oneshot(request).await.unwrap()).await;
        for value in reply.headers.get_all("set-cookie") {
            let (name, rest) = value.to_str().unwrap().split_once('=').unwrap();
            let value = rest.split(';').next().unwrap();
            self.cookies.retain(|(n, _)| n != name);
            if !value.is_empty() {
                self.cookies.push((name.to_owned(), value.to_owned()));
            }
        }
        if let Some(token) = find_csrf(&reply.text()) {
            self.csrf = Some(token);
        }
        reply
    }

    pub fn request(&self, method: &str, path: &str) -> axum::http::request::Builder {
        let peer: std::net::SocketAddr = format!("{}:5000", self.ip).parse().unwrap();
        let mut builder =
            Request::builder().method(method).uri(path).extension(axum::extract::ConnectInfo(peer));
        if !self.cookies.is_empty() {
            let all: Vec<String> = self.cookies.iter().map(|(n, v)| format!("{n}={v}")).collect();
            builder = builder.header("cookie", all.join("; "));
        }
        builder
    }

    pub async fn get(&mut self, path: &str) -> Reply {
        let request = self.request("GET", path).body(Body::empty()).unwrap();
        self.send(request).await
    }

    pub async fn get_with(&mut self, path: &str, header: (&str, &str)) -> Reply {
        let request =
            self.request("GET", path).header(header.0, header.1).body(Body::empty()).unwrap();
        self.send(request).await
    }

    /// Posts a form, with the token of the last page unless `fields` has one.
    pub async fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Reply {
        let csrf = self.csrf.clone();
        let mut all = fields.to_vec();
        if let Some(csrf) = &csrf
            && !fields.iter().any(|(k, _)| *k == "csrf")
        {
            all.push(("csrf", csrf));
        }
        let request = self
            .request("POST", path)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(encode(&all)))
            .unwrap();
        self.send(request).await
    }

    /// Asks for a sign-in link from the sign-in page.
    pub async fn ask_link(&mut self, email: &str) -> Reply {
        self.get("/connexion").await;
        self.post("/connexion", &[("email", email)]).await
    }

    pub async fn upload(&mut self, fields: &[(&str, &str)], file: (&str, &[u8])) -> Reply {
        let boundary = "----shelf-test-boundary";
        let csrf = self.csrf.clone().unwrap_or_default();
        let mut body = Vec::new();
        for (name, value) in std::iter::once(&("csrf", csrf.as_str())).chain(fields) {
            body.extend_from_slice(
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                    .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n", file.0).as_bytes(),
        );
        body.extend_from_slice(file.1);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let request = self
            .request("POST", "/livres")
            .header("content-type", format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(body))
            .unwrap();
        self.send(request).await
    }
}

/// The path of the last address in a mail to `email` that contains `part`.
pub fn link_in_mail(shelf: &Shelf, email: &str, part: &str) -> String {
    let mails = shelf.mail.sent_to(email);
    let word = mails
        .iter()
        .rev()
        .flat_map(|m| m.text.split_whitespace())
        .find(|w| w.contains(part))
        .unwrap_or_else(|| panic!("no {part} in the mails to {email}"));
    path_of(word)
}

pub fn path_of(url: &str) -> String {
    let rest = url.split_once("://").unwrap().1;
    rest[rest.find('/').unwrap()..].to_owned()
}

pub async fn signed_in_at<'a>(shelf: &'a Shelf, email: &str, ip: &str) -> Browser<'a> {
    let mut browser = Browser::at(shelf, ip);
    let asked = browser.ask_link(email).await;
    assert_eq!(asked.status, StatusCode::OK, "{}", asked.text());
    assert!(asked.text().contains("id=\"link-sent\""));
    let link = link_in_mail(shelf, email, "/connexion/");
    let confirm = browser.get(&link).await;
    assert!(confirm.text().contains("id=\"confirm-signin\""));
    let done = browser.post(&link, &[]).await;
    assert_eq!(done.status, StatusCode::SEE_OTHER, "{}", done.text());
    let cookie = done.header("set-cookie");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    browser.get("/compte").await;
    browser
}

static NETWORKS: AtomicU64 = AtomicU64::new(0);

/// Signs in as `email`, from a network of its own, and fills the identification form.
pub async fn signed_in<'a>(shelf: &'a Shelf, email: &str) -> Browser<'a> {
    let n = NETWORKS.fetch_add(1, Ordering::Relaxed);
    let ip = format!("192.{}.{}.10", 168 + n / 250, n % 250);
    let mut browser = signed_in_at(shelf, email, &ip).await;
    let saved = browser
        .post(
            "/compte/identite",
            &[
                ("kind", "person"),
                ("name", "Jeanne Roy"),
                ("address", "12 rue des Lilas, 69003 Lyon"),
            ],
        )
        .await;
    assert_eq!(saved.status, StatusCode::SEE_OTHER, "{}", saved.text());
    browser.get("/livres/nouveau").await;
    browser
}

pub const OWN_WORK: [(&str, &str); 4] =
    [("title", "Un"), ("author", "Jeanne Roy"), ("basis", "own_work"), ("declared", "1")];

pub async fn upload_ok(browser: &mut Browser<'_>, title: &str, isbn: &str, bytes: &[u8]) -> String {
    browser.get("/livres/nouveau").await;
    let fields = [
        ("title", title),
        ("author", "Jeanne Roy"),
        ("isbn", isbn),
        ("basis", "own_work"),
        ("declared", "1"),
    ];
    let reply = browser.upload(&fields, ("livre.epub", bytes)).await;
    let refusal = reply.header("x-ebc-refusal").to_owned();
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{refusal} {}", reply.text());
    reply.location().trim_start_matches("/livres/").to_owned()
}

/// Uploads a book whose ISBN makes it wait, and has the operator accept it.
pub async fn upload_reviewed(
    browser: &mut Browser<'_>,
    operator: &mut Browser<'_>,
    title: &str,
    isbn: &str,
    bytes: &[u8],
) -> String {
    let book = upload_ok(browser, title, isbn, bytes).await;
    operator.get(&format!("/livres/{book}")).await;
    let reply =
        operator.post(&format!("/moderation/livres/{book}"), &[("decision", "approve")]).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
    assert!(browser.shelf.state.snapshot().book(&book).unwrap().is_deliverable());
    book
}

/// A gift made through the page: shelf id, core id, and the code shown in the answer.
pub async fn make_gift(browser: &mut Browser<'_>, book: &str) -> (String, String, String) {
    browser.get(&format!("/livres/{book}")).await;
    let reply = browser
        .post(
            &format!("/livres/{book}/cadeaux"),
            &[("count", "1"), ("recipient", "Sacha"), ("message", "Pour toi"), ("locale", "fr")],
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let gift =
        browser.shelf.state.snapshot().gifts.into_iter().rfind(|g| g.book_id == book).unwrap();
    let marker = format!("id=\"code-{}\">", gift.id);
    let page = reply.text();
    let code = page.split(&marker).nth(1).unwrap().split('<').next().unwrap().to_owned();
    (gift.id, gift.core_id.unwrap(), code)
}

// ----- the core as a client of the shelf ----------------------------------------------------

/// A signed link request, as the core sends it, not yet sent.
pub struct LinkAsk {
    pub path: String,
    pub headers: Vec<(&'static str, String)>,
}

static NONCES: AtomicU64 = AtomicU64::new(1);

pub fn ask(
    shelf: &Shelf,
    secret: &str,
    core_id: &str,
    order: &str,
    claim: u32,
    at: i64,
) -> LinkAsk {
    ask_for(shelf, secret, Purpose::LinkRequest, core_id, order, claim, at)
}

pub fn ask_for(
    shelf: &Shelf,
    secret: &str,
    purpose: Purpose,
    core_id: &str,
    order: &str,
    claim: u32,
    at: i64,
) -> LinkAsk {
    let mut url: reqwest::Url = shelf.state.config.link_endpoint().parse().unwrap();
    ebc_partner::LinkRequest { gift_id: core_id.to_owned(), order_ref: order.to_owned(), claim }
        .append_to(&mut url);
    let target = ebc_partner::Request::target_of(&url);
    let mut nonce = [0u8; 16];
    nonce[..8].copy_from_slice(&NONCES.fetch_add(1, Ordering::Relaxed).to_be_bytes());
    let request = ebc_partner::Request::new(purpose, "etagere", &target, "GET", b"", at, &nonce);
    let signer = Signer::Shared(Secret::parse(secret, SecretPolicy::Development).unwrap());
    LinkAsk { headers: signer.sign(&request).unwrap().pairs().to_vec(), path: target.1 }
}

pub async fn send_ask(shelf: &Shelf, ip: &str, ask: &LinkAsk) -> Reply {
    let mut browser = Browser::at(shelf, ip);
    let mut request = browser.request("GET", &ask.path);
    for (name, value) in &ask.headers {
        request = request.header(*name, value);
    }
    browser.send(request.body(Body::empty()).unwrap()).await
}

/// The core asks for a link for claim `claim` of a gift.
pub async fn link_request(shelf: &Shelf, core_id: &str, order: &str, claim: u32) -> Reply {
    let secret = shelf.state.config.partner_secret.clone();
    let ask = ask(shelf, &secret, core_id, order, claim, shelf.state.now());
    send_ask(shelf, "198.51.100.1", &ask).await
}

/// The path of a fresh download link.
pub async fn download_path(shelf: &Shelf, core_id: &str, order: &str) -> String {
    let answer = link_request(shelf, core_id, order, 1).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    path_of(answer.json()["download_url"].as_str().unwrap())
}

// ----- notices --------------------------------------------------------------------------------

pub async fn notice_from(shelf: &Shelf, ip: &str, location: &str, email: &str) -> Reply {
    Browser::at(shelf, ip)
        .post(
            "/signaler",
            &[
                ("category", "copyright"),
                ("location", location),
                ("explanation", "Je suis l'ayant droit."),
                ("name", "Notifiante"),
                ("email", email),
                ("good_faith", "1"),
            ],
        )
        .await
}

pub fn last_notice(shelf: &Shelf) -> String {
    shelf.state.snapshot().notices.last().unwrap().id.clone()
}

/// Files a notice about `book` and has it upheld, with extra decision fields. Returns the
/// notice id.
pub async fn uphold(
    shelf: &Shelf,
    operator: &mut Browser<'_>,
    book: &str,
    extra: &[(&str, &str)],
) -> String {
    let n = NETWORKS.fetch_add(1, Ordering::Relaxed);
    let ip = format!("198.18.{}.9", n % 250);
    let filed = notice_from(shelf, &ip, book, "notifiant@exemple.fr").await;
    assert_eq!(filed.status, StatusCode::OK, "{}", filed.text());
    let notice = last_notice(shelf);
    operator.get("/moderation").await;
    let mut fields = vec![("decision", "uphold"), ("statement", "Contrefaçon établie.")];
    fields.extend_from_slice(extra);
    let reply = operator.post(&format!("/moderation/signalements/{notice}"), &fields).await;
    assert_eq!(reply.status, StatusCode::SEE_OTHER, "{}", reply.text());
    notice
}
