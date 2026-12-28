//! The HTTP surface: the router, the security headers every response carries, the
//! request extractor ([`Visitor`]) and helpers shared by the handlers.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, Version};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ebc_model::Locale;
use ebc_partner::ProxyHeader;
use ebc_partner::ct_eq;
use percent_encoding::AsciiSet;

use crate::pages::{self, Chrome};
use crate::service::{Connection, wait_text};
use crate::state::AppState;
use crate::store::Account;
use crate::text::{S, s};

mod account;
mod auth;
mod books;
mod delivery;
mod notices;

/// Largest urlencoded form accepted.
const MAX_FORM_BYTES: usize = 64 * 1024;

/// Characters escaped in a file name used as one URL path segment.
pub(crate) const PATH_SEGMENT: &AsciiSet =
    &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.');

const X_ROBOTS_TAG: HeaderName = HeaderName::from_static("x-robots-tag");
/// TDM Reservation Protocol: no text and data mining of anything served here.
const TDM_RESERVATION: HeaderName = HeaderName::from_static("tdm-reservation");

/// `Content-Security-Policy` of every response: no script, nothing from elsewhere, forms
/// only to this origin.
const CSP: &str = "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; \
    frame-ancestors 'none'; base-uri 'none'";

/// Builds the service. Mount it with connection information
/// (`into_make_service_with_connect_info::<SocketAddr>()`, or [`crate::serve`]) so that
/// clients are told apart; without it every client shares one rate-limit bucket.
pub fn app(state: AppState) -> Router {
    let upload_limit =
        usize::try_from(state.config.max_file_bytes.saturating_add(1 << 20)).unwrap_or(usize::MAX);
    let request_timeout = Duration::from_secs(state.config.request_timeout_secs.max(1));
    let body_idle_timeout = Duration::from_secs(state.config.body_idle_timeout_secs.max(1));
    let https = state.config.is_https();
    let upload = Router::new()
        .route("/livres", post(books::upload))
        .layer(DefaultBodyLimit::max(upload_limit));
    Router::new()
        .route("/", get(account::home))
        .route("/healthz", get(health))
        .route("/robots.txt", get(robots))
        .route("/.well-known/tdmrep.json", get(tdm_reservation))
        .route("/static/shelf.css", get(style))
        .route("/connexion", get(auth::sign_in_page).post(auth::sign_in))
        .route("/connexion/{token}", get(auth::confirm_page).post(auth::confirm))
        .route("/deconnexion", post(auth::sign_out))
        .route("/compte", get(account::account))
        .route("/compte/identite", get(account::identity_page).post(account::identity_save))
        .route("/compte/fermer", post(account::close))
        .route("/compte/donnees.json", get(account::export))
        .route("/compte/decisions/{id}", get(account::decision_page).post(account::appeal))
        .route(
            "/decisions/{notice}/{account}/{key}",
            get(account::contest_page).post(account::contest),
        )
        .route("/livres/nouveau", get(books::upload_page))
        .route("/livres/{id}", get(books::book_page))
        .route("/livres/{id}/cadeaux", post(books::create_gifts))
        .route("/livres/{id}/supprimer", post(books::delete_book))
        .route("/livres/{id}/exemplaires", post(books::set_marking))
        .route("/cadeaux/{id}/code", post(books::show_code))
        .route("/cadeaux/{id}/annuler", post(books::cancel_gift))
        .route("/cadeaux/{id}/oublier", post(books::forget_gift))
        .route("/cadeaux/{id}/nouveau-code", post(books::reissue_gift))
        .route("/cadeaux/{id}/reessayer", post(books::retry_gift))
        .route("/cadeaux/{id}/carte.pdf", get(books::card))
        .route("/signaler", get(notices::notice_page).post(notices::notice))
        .route("/moderation", get(notices::moderation))
        .route(
            "/moderation/signalements/{id}",
            get(notices::moderation_notice).post(notices::decide),
        )
        .route("/moderation/reclamations/{id}", post(notices::decide_appeal))
        .route("/moderation/livres/{id}", post(notices::decide_review))
        .route("/moderation/blocage", post(notices::edit_blocklist))
        .route("/conditions", get(account::terms))
        .route("/mentions-legales", get(account::legal))
        .route("/contact", get(account::contact))
        .route("/api/ebc/link", get(delivery::link))
        .route("/f/{token}/{name}", get(delivery::file))
        .layer(DefaultBodyLimit::max(MAX_FORM_BYTES))
        .merge(upload)
        .fallback(fallback)
        .layer(tower_http::timeout::RequestBodyTimeoutLayer::new(body_idle_timeout))
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            request_timeout,
        ))
        .layer(axum::middleware::from_fn_with_state(state.clone(), same_origin_posts))
        .layer(axum::middleware::from_fn(language_cookie))
        .layer(axum::middleware::from_fn(move |request, next| {
            security_headers(https, request, next)
        }))
        .layer(tower_http::trace::TraceLayer::new_for_http().make_span_with(
            |request: &axum::http::Request<Body>| {
                // Sign-in tokens and download tokens are secrets: they never reach the logs.
                // Neither the query string (the core's signed parameters) nor any header
                // (`Referer` may carry a gift code) is logged.
                let path = redact_path(request.uri().path());
                tracing::debug_span!("request", method = %request.method(), %path)
            },
        ))
        .with_state(state)
}

/// `GET /robots.txt`: a shelf has no catalogue and nothing for robots.
async fn robots() -> &'static str {
    "User-agent: *\nDisallow: /\n"
}

/// `GET /.well-known/tdmrep.json`: text and data mining is reserved for the whole site
/// (Directive (EU) 2019/790, art. 4(3)), as the header of every answer says too.
async fn tdm_reservation() -> Response {
    let rule = r#"[{"location":"/","tdm-reservation":1}]"#;
    ([(header::CONTENT_TYPE, "application/json")], rule).into_response()
}

/// Whether the shelf runs and can store things; `503` when the disk is full or read-only.
async fn health(State(state): State<AppState>) -> Response {
    if state.storage_works() {
        "ok".into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "storage").into_response()
    }
}

/// A request path fit for logs: what follows `/connexion/`, `/f/` and `/decisions/` is
/// replaced.
pub(crate) fn redact_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len().min(256));
    let mut secret_next = false;
    for (index, segment) in path.split('/').enumerate() {
        if index > 0 {
            out.push('/');
        }
        if secret_next && !segment.is_empty() {
            out.push('…');
        } else {
            out.extend(segment.chars().filter(|c| !c.is_control()).take(64));
        }
        secret_next =
            secret_next || (index == 1 && matches!(segment, "connexion" | "f" | "decisions"));
    }
    out
}

async fn style() -> Response {
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/css; charset=utf-8")),
            (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400")),
        ],
        pages::STYLE,
    )
        .into_response()
}

/// Headers every response carries unless it set its own.
async fn security_headers(https: bool, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let mut default = |name: HeaderName, value: &'static str| {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    };
    default(header::CONTENT_SECURITY_POLICY, CSP);
    default(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    // `same-origin`: nothing leaves the shelf, and its own forms still say where they come
    // from (`no-referrer` makes browsers send `Origin: null`, as a hostile page would).
    default(header::REFERRER_POLICY, "same-origin");
    default(header::X_FRAME_OPTIONS, "DENY");
    default(header::CACHE_CONTROL, "no-store");
    default(X_ROBOTS_TAG, "noindex, nofollow");
    default(TDM_RESERVATION, "1");
    if https {
        default(header::STRICT_TRANSPORT_SECURITY, "max-age=31536000");
    }
    response
}

/// `?lang=xx` on any page also remembers the choice in a cookie.
async fn language_cookie(request: Request, next: Next) -> Response {
    let chosen = request.uri().query().and_then(lang_param);
    let mut response = next.run(request).await;
    if let Some(locale) = chosen
        && let Ok(value) = HeaderValue::from_str(&format!(
            "ebc_lang={}; Path=/; Max-Age=31536000; SameSite=Lax",
            locale.code()
        ))
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

fn lang_param(query: &str) -> Option<Locale> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| *name == "lang")
        .and_then(|(_, value)| Locale::from_tag(value))
        .filter(|l| Locale::ALL.contains(l))
}

/// A `POST` another site caused is refused (on top of the `SameSite=Strict` cookies and the
/// form tokens): `Sec-Fetch-Site`, which pages cannot forge, must not name another site,
/// and `Origin` must be the shelf. `Origin: null` proves nothing and is refused, unless
/// `Sec-Fetch-Site` says that the form is the shelf's own.
async fn same_origin_posts(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() == Method::POST
        && !is_same_origin(request.headers(), &state.config.public_url)
    {
        return (StatusCode::FORBIDDEN, "cross-site request refused").into_response();
    }
    next.run(request).await
}

fn is_same_origin(headers: &HeaderMap, public_url: &str) -> bool {
    let header = |name: &str| headers.get(name).map(|v| v.to_str().unwrap_or("?"));
    match (header("sec-fetch-site"), header("origin")) {
        (Some("same-origin"), None | Some("null")) => true,
        (None | Some("same-origin" | "none"), Some(origin)) => {
            origin.trim_end_matches('/') == public_url
        }
        // Neither header: an old browser, which `SameSite` and the tokens still cover.
        (None | Some("none"), None) => true,
        _ => false,
    }
}

/// Anything that is not a route.
async fn fallback(State(state): State<AppState>, visitor: Visitor) -> Response {
    not_found(&state, &visitor)
}

/// Who is asking.
#[derive(Debug, Clone)]
pub(crate) struct Visitor {
    /// Language of the page.
    pub(crate) locale: Locale,
    /// Rate-limit key: the client's network (IPv4 /24, IPv6 /56).
    pub(crate) client: String,
    /// The connection (kept with content operations, LCEN).
    pub(crate) connection: Connection,
    /// The session cookie value.
    pub(crate) session: Option<String>,
    /// The cookie of a browser that is not signed in (sign-in forms).
    pub(crate) visit: Option<String>,
    /// The signed-in account.
    pub(crate) account: Option<Account>,
    /// Whether that account is the operator's.
    pub(crate) operator: bool,
    /// The form token of the session.
    pub(crate) csrf: Option<String>,
    /// Path of the request (language links).
    pub(crate) path: String,
}

impl Visitor {
    /// The page context.
    pub(crate) fn chrome<'a>(&'a self, state: &'a AppState) -> Chrome<'a> {
        Chrome {
            locale: self.locale,
            config: &state.config,
            account: self.account.as_ref(),
            operator: self.operator,
            csrf: self.csrf.as_deref(),
            path: &self.path,
        }
    }

    /// Whether the form token matches this session.
    pub(crate) fn csrf_ok(&self, token: Option<&str>) -> bool {
        match (&self.csrf, token) {
            (Some(expected), Some(given)) => ct_eq(expected.as_bytes(), given.as_bytes()),
            _ => false,
        }
    }
}

/// The session cookie's name: `__Host-` prefixed over HTTPS.
pub(crate) fn session_cookie_name(state: &AppState) -> &'static str {
    if state.config.is_https() { "__Host-ebc_shelf" } else { "ebc_shelf" }
}

/// The cookie behind the token of the sign-in forms.
pub(crate) fn visit_cookie_name(state: &AppState) -> &'static str {
    if state.config.is_https() { "__Host-ebc_visit" } else { "ebc_visit" }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, value)| value)
}

impl FromRequestParts<AppState> for Visitor {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Infallible> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
        let trusted = state.config.trust_proxy.then_some(state.config.proxy_header);
        match trusted {
            None if parts.headers.contains_key("x-forwarded-for")
                || parts.headers.contains_key("forwarded") =>
            {
                warn_about_proxy(state, peer);
            }
            Some(header) if forwarded_client(header, &parts.headers).is_none() => {
                warn_about_address(state, header);
            }
            _ => {}
        }
        let (address, port) = client_address(trusted, &parts.headers, peer);
        let token = |name: &str| {
            cookie(&parts.headers, name)
                .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_owned)
        };
        let session = token(session_cookie_name(state));
        let visit = token(visit_cookie_name(state));
        let account = session.as_deref().and_then(|s| state.session_account(s));
        let session = session.filter(|_| account.is_some());
        let csrf = session.as_deref().map(|s| state.csrf_token(s));
        let operator = account.as_ref().is_some_and(|a| state.is_operator(a));
        let version = match parts.version {
            Version::HTTP_10 => "HTTP/1.0",
            Version::HTTP_11 => "HTTP/1.1",
            _ => "HTTP",
        };
        let scheme = if state.config.is_https() { "https" } else { "http" };
        let locale = parts
            .uri
            .query()
            .and_then(lang_param)
            .or_else(|| cookie(&parts.headers, "ebc_lang").and_then(Locale::from_tag))
            .or_else(|| account.as_ref().and_then(|a| Locale::from_tag(&a.locale)))
            .or_else(|| {
                parts
                    .headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(Locale::from_accept_language)
            })
            .unwrap_or_default();
        Ok(Self {
            locale,
            client: network_key(address),
            connection: Connection {
                ip: address.map(|a| a.to_string()),
                port,
                protocol: Some(format!("{scheme} ({version})")),
            },
            session,
            visit,
            account,
            operator,
            csrf,
            path: local_path(parts.uri.path()),
        })
    }
}

/// A path fit for a link on the page itself: `//host/…` would lead to another site.
fn local_path(path: &str) -> String {
    let path: String = path.trim_start_matches(['/', '\\']).chars().take(200).collect();
    format!("/{path}")
}

/// Behind a proxy the shelf does not know about, every visitor has the proxy's address:
/// they share one rate limit, and the log the law asks for names nobody.
fn warn_about_proxy(state: &AppState, peer: Option<SocketAddr>) {
    use std::sync::atomic::Ordering;
    let local = peer.is_none_or(|p| !ebc_partner::is_public_ip(p.ip()));
    if local && !state.config.dev_mode && !state.proxy_warned.swap(true, Ordering::Relaxed) {
        tracing::error!(
            "requests carry X-Forwarded-For but EBC_SHELF_TRUST_PROXY is not 1: all visitors \
             are taken for one, and the connection log holds the proxy's address"
        );
    }
}

/// The client's address and port: the peer's, or — only behind a proxy the operator
/// declared — those of the last entry of the header it writes (`X-Forwarded-For`, or
/// `Forwarded`). Without a port in it, the port is unknown.
fn client_address(
    trusted: Option<ProxyHeader>,
    headers: &HeaderMap,
    peer: Option<SocketAddr>,
) -> (Option<IpAddr>, Option<u16>) {
    let forwarded = trusted.and_then(|header| forwarded_client(header, headers));
    let Some((ip, port)) = forwarded.or_else(|| peer.map(|p| (p.ip(), Some(p.port())))) else {
        return (None, None);
    };
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 @ IpAddr::V4(_) => v4,
    };
    (Some(ip), port)
}

/// The client named by the last line of the proxy's header.
fn forwarded_client(header: ProxyHeader, headers: &HeaderMap) -> Option<(IpAddr, Option<u16>)> {
    header.client(headers.get_all(header.name()).iter().next_back()?.to_str().ok()?)
}

/// Says once that the proxy's header is missing or cannot be read.
fn warn_about_address(state: &AppState, header: ProxyHeader) {
    use std::sync::atomic::Ordering;
    if !state.address_warned.swap(true, Ordering::Relaxed) {
        tracing::error!(
            header = header.name(),
            "the reverse proxy does not say who the client is in the header \
             EBC_SHELF_TRUST_PROXY names, or not in a known form: all visitors are taken for \
             one, and the connection log holds the proxy's address"
        );
    }
}

/// IPv4 /24 or IPv6 /56: one subscriber line is one client.
pub(crate) fn network_key(address: Option<IpAddr>) -> String {
    match address {
        Some(IpAddr::V4(v4)) => {
            let [a, b, c, _] = v4.octets();
            format!("{a}.{b}.{c}.0/24")
        }
        Some(IpAddr::V6(v6)) => {
            let seg = v6.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/56", seg[0], seg[1], seg[2], seg[3] & 0xff00)
        }
        None => "unknown".to_owned(),
    }
}

/// An HTML page.
pub(crate) fn page(status: StatusCode, html: String) -> Response {
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

/// `303 See Other`.
pub(crate) fn see_other(location: &str) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

pub(crate) fn not_found(state: &AppState, visitor: &Visitor) -> Response {
    let text = s(visitor.locale, S::NotFound);
    page(
        StatusCode::NOT_FOUND,
        pages::message(visitor.chrome(state), text, &[], Some(("/", &state.config.name))),
    )
}

pub(crate) fn forbidden(state: &AppState, visitor: &Visitor) -> Response {
    let text = s(visitor.locale, S::Forbidden);
    page(
        StatusCode::FORBIDDEN,
        pages::message(visitor.chrome(state), text, &[], Some(("/", &state.config.name))),
    )
}

pub(crate) fn bad_form(state: &AppState, visitor: &Visitor) -> Response {
    let text = s(visitor.locale, S::BadForm);
    page(
        StatusCode::FORBIDDEN,
        pages::message(
            visitor.chrome(state),
            text,
            &[],
            Some(("/compte", s(visitor.locale, S::NavAccount))),
        ),
    )
}

pub(crate) fn server_error(state: &AppState, visitor: &Visitor) -> Response {
    let text = s(visitor.locale, S::ServerError);
    page(StatusCode::INTERNAL_SERVER_ERROR, pages::message(visitor.chrome(state), text, &[], None))
}

pub(crate) fn too_many(state: &AppState, visitor: &Visitor, wait: i64) -> Response {
    let text = wait_text(visitor.locale, wait);
    let mut response = page(
        StatusCode::TOO_MANY_REQUESTS,
        pages::message(visitor.chrome(state), &text, &[], None),
    );
    if let Ok(value) = HeaderValue::from_str(&wait.max(1).to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_never_reach_the_logs() {
        let token = "ab".repeat(32);
        for (path, expected) in [
            (format!("/connexion/{token}"), "/connexion/…".to_owned()),
            (format!("/f/{token}/le-horla.epub"), "/f/…/…".to_owned()),
            (format!("/decisions/n_1/a_1/{token}"), "/decisions/…/…/…".to_owned()),
            ("/livres/b_0123".to_owned(), "/livres/b_0123".to_owned()),
            ("/connexion".to_owned(), "/connexion".to_owned()),
        ] {
            assert_eq!(redact_path(&path), expected);
        }
        assert!(redact_path(&format!("/{}\r\nfake", "a".repeat(500))).len() <= 70);
    }

    #[test]
    fn clients_are_grouped_by_network_and_forwarding_is_opt_in() {
        let peer = "203.0.113.77:4711".parse::<SocketAddr>().ok();
        let client = |trust: bool, entry: &str| {
            let mut headers = HeaderMap::new();
            if let Ok(value) = HeaderValue::from_str(entry) {
                headers.insert("x-forwarded-for", value);
            }
            let trusted = trust.then_some(ProxyHeader::XForwardedFor);
            let (ip, port) = client_address(trusted, &headers, peer);
            (network_key(ip), port)
        };
        let direct = ("203.0.113.0/24".to_owned(), Some(4711));
        assert_eq!(client(false, ""), direct);
        assert_eq!(client(false, "1.2.3.4, 198.51.100.9"), direct);
        assert_eq!(
            client(true, "1.2.3.4, 198.51.100.9"),
            ("198.51.100.0/24".to_owned(), None),
            "the proxy's own port is not the client's"
        );
        assert_eq!(
            client(true, "1.2.3.4, 198.51.100.9:50123"),
            ("198.51.100.0/24".to_owned(), Some(50_123))
        );
        assert_eq!(client(true, "[2001:db8::1]:443").1, Some(443));
        assert_eq!(client(true, "nonsense"), direct);
        let v6 = "2001:db8:aa:bbcc::1".parse::<IpAddr>().ok();
        assert_eq!(network_key(v6), "2001:db8:aa:bb00::/56");
        assert_eq!(network_key(None), "unknown");
    }

    #[test]
    fn links_to_the_same_page_never_name_another_host() {
        assert_eq!(local_path("//evil.example/x"), "/evil.example/x");
        assert_eq!(local_path("/\\evil.example"), "/evil.example");
        assert_eq!(local_path("/livres/b_1"), "/livres/b_1");
        assert_eq!(local_path("/"), "/");
    }

    #[test]
    fn language_parameters_are_checked() {
        assert_eq!(lang_param("lang=en"), Some(Locale::En));
        assert_eq!(lang_param("x=1&lang=de"), Some(Locale::De));
        assert_eq!(lang_param("lang=xx"), None);
        assert_eq!(lang_param("language=en"), None);
    }
}
