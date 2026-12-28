//! Server configuration: the environment variables of `docs/api.md` §6 and the partners file.

use std::path::{Path, PathBuf};

use ebc_partner::{
    Keyring, ProxyHeader, PublicKey, Secret, SecretPolicy, Verifier, check_url, is_loopback_host,
    is_private_host,
};
use serde::Deserialize;

use crate::error::ServerError;

/// What a partner may do and how much of it (`docs/api.md` §6.1). The defaults are the
/// careful ones: no file delivery, no Send to Kindle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPolicy {
    /// `new_gifts`: whether the partner may create gifts. Switched off at the end of a
    /// contract, its existing gifts keep working.
    pub new_gifts: bool,
    /// `unavailable`: the partner cannot deliver at the moment (or any more). Its gift
    /// pages say so and give its [`customer_contact`](Partner::customer_contact); nothing
    /// is asked of it and no claim is counted.
    pub unavailable: bool,
    /// `partner_file`: whether this partner may create gifts whose *file* is handed to
    /// whoever holds the card. Off by default: account delivery is the default lane.
    pub partner_file: bool,
    /// `reseller_licence`: whether this partner may create gifts that hand over a licence
    /// file (LCP, ACSM). Off by default, like the file lane.
    pub reseller_licence: bool,
    /// `send_to_device`: whether recipients may have this partner's files e-mailed to a
    /// reading device (Send to Kindle). Off by default; needs `EBC_SMTP_URL` too.
    pub send_to_device: bool,
    /// `max_claims`: claims of a gift that asks for no number of its own, and the most a
    /// gift may ask for (1 to 10).
    pub max_claims: u32,
    /// `gifts_per_day`: gifts created per 24 hours.
    pub gifts_per_day: u32,
    /// `print_orders_per_day`: print orders per 24 hours.
    pub print_orders_per_day: u32,
    /// `print_copies_per_day`: copies printed per 24 hours, all orders together.
    pub print_copies_per_day: u32,
    /// `print_copies_per_order`: largest `quantity` of one order.
    pub print_copies_per_order: u32,
    /// `storage_mb`: covers and card PDFs held for this partner, in bytes.
    pub storage_bytes: u64,
    /// `sends_per_day`: files e-mailed to devices per 24 hours.
    pub sends_per_day: u32,
    /// `pending_webhooks`: events waiting for delivery before new ones are dropped (the
    /// gift list of §4.8 is the way to catch up).
    pub pending_webhooks: u32,
    /// `requests_per_minute`: signed requests answered per minute; beyond, `429`.
    pub requests_per_minute: u32,
}

impl Default for PartnerPolicy {
    fn default() -> Self {
        Self {
            new_gifts: true,
            unavailable: false,
            partner_file: false,
            reseller_licence: false,
            send_to_device: false,
            max_claims: 5,
            gifts_per_day: 2_000,
            print_orders_per_day: 50,
            print_copies_per_day: 100,
            print_copies_per_order: 10,
            storage_bytes: 1024 * 1024 * 1024,
            sends_per_day: 200,
            pending_webhooks: 1_000,
            requests_per_minute: 600,
        }
    }
}

/// One registered partner: a store, or a shelf (`docs/api.md` §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partner {
    /// Value of the `X-EBC-Partner` header.
    pub id: String,
    /// Trading name shown to recipients ("add to my {name} library") and named as the
    /// controller of the recipient's data on the privacy page.
    pub name: String,
    /// The shared secrets in force. `Debug` never shows them.
    pub keys: Keyring,
    /// Ed25519 public keys for the partner's requests to the core. When there is one, the
    /// shared secret is refused for that direction.
    pub public_keys: Vec<PublicKey>,
    /// Where signed events are POSTed; `None` disables webhooks for this partner.
    pub webhook_url: Option<String>,
    /// Hosts (`host` or `host:port`) the partner's delivery URLs and download links may
    /// point to. Without a port, 443 only (any port in development).
    pub redirect_hosts: Vec<String>,
    /// How recipients reach the partner's customer service: an e-mail address, a
    /// telephone number or a URL. Shown when the partner does not deliver, and on the
    /// privacy page.
    pub customer_contact: Option<String>,
    /// The partner's postal address, named on the privacy page with its name.
    pub postal_address: Option<String>,
    /// How to reach the partner's data protection officer, if it has one.
    pub data_protection_officer: Option<String>,
    /// When set, the gift pages and typed codes of this partner's gifts redirect here,
    /// with the code in `ebc_code`: the partner serves its cards itself from now on.
    pub successor_url: Option<String>,
    /// What the partner may do.
    pub policy: PartnerPolicy,
}

impl Partner {
    /// A partner with the default [`PartnerPolicy`] and no host yet.
    #[must_use]
    pub fn new(id: &str, name: &str, secret: Secret) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            keys: Keyring::new(secret),
            public_keys: Vec::new(),
            webhook_url: None,
            redirect_hosts: Vec::new(),
            customer_contact: None,
            postal_address: None,
            data_protection_officer: None,
            successor_url: None,
            policy: PartnerPolicy::default(),
        }
    }

    /// The name to show to people: `name`, or the id when no name is configured.
    #[must_use]
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() { &self.id } else { &self.name }
    }

    /// The keys that verify this partner's requests to the core.
    #[must_use]
    pub fn request_verifier(&self) -> Verifier<'_> {
        if self.public_keys.is_empty() {
            Verifier::Shared(&self.keys)
        } else {
            Verifier::Public(&self.public_keys)
        }
    }

    /// Whether `url` may be called or handed to a recipient for this partner: acceptable
    /// to [`check_url`] and on one of the [`redirect_hosts`](Self::redirect_hosts). An
    /// entry with a port only matches that port; one without matches 443 (any port in
    /// development).
    #[must_use]
    pub fn allows_url(&self, url: &str, development: bool) -> bool {
        let Ok(parsed) = check_url(url, development) else { return false };
        let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else { return false };
        let port = parsed.port_or_known_default();
        self.redirect_hosts.iter().any(|entry| {
            let entry = entry.trim().to_ascii_lowercase();
            match entry.rsplit_once(':') {
                // `[::1]:8443` or `host:8443`; a bare IPv6 literal has no numeric tail.
                Some((entry_host, entry_port)) if entry_port.parse::<u16>().is_ok() => {
                    entry_host == host && entry_port.parse::<u16>().ok() == port
                }
                _ => entry == host && (development || port == Some(443)),
            }
        })
    }
}

/// One `[[partners]]` table as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartnerEntry {
    id: String,
    #[serde(default)]
    name: String,
    secret: Secret,
    previous_secret: Option<Secret>,
    public_key: Option<String>,
    previous_public_key: Option<String>,
    webhook_url: Option<String>,
    #[serde(default)]
    redirect_hosts: Vec<String>,
    customer_contact: Option<String>,
    postal_address: Option<String>,
    data_protection_officer: Option<String>,
    successor_url: Option<String>,
    new_gifts: Option<bool>,
    #[serde(default)]
    unavailable: bool,
    #[serde(default)]
    partner_file: bool,
    #[serde(default)]
    reseller_licence: bool,
    #[serde(default)]
    send_to_device: bool,
    max_claims: Option<u32>,
    gifts_per_day: Option<u32>,
    print_orders_per_day: Option<u32>,
    print_copies_per_day: Option<u32>,
    print_copies_per_order: Option<u32>,
    storage_mb: Option<u32>,
    sends_per_day: Option<u32>,
    pending_webhooks: Option<u32>,
    requests_per_minute: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartnersToml {
    #[serde(default)]
    partners: Vec<PartnerEntry>,
}

/// The partners file (`EBC_PARTNERS`): a TOML document with one `[[partners]]` table per
/// partner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartnersFile {
    /// The partners.
    pub partners: Vec<Partner>,
}

/// Line and column (from 1) of a byte offset.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset.min(text.len())).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    (line, before.rsplit('\n').next().unwrap_or("").chars().count() + 1)
}

impl PartnersFile {
    /// Parses and validates the TOML text. With `development`, short and published
    /// secrets and `http` URLs of this machine or network are accepted.
    ///
    /// # Errors
    /// [`ServerError::Config`]. The message never quotes the file, which holds secrets:
    /// it gives the line and the column.
    pub fn parse(text: &str, development: bool) -> Result<Self, ServerError> {
        let file: PartnersToml = toml::from_str(text).map_err(|error| {
            let (line, column) = position(text, error.span().map_or(0, |span| span.start));
            ServerError::Config(format!(
                "partners file: line {line}, column {column} is not valid TOML, or not a member \
                 of a [[partners]] table (docs/api.md §6.1); its content is not shown because \
                 the file holds secrets"
            ))
        })?;
        let mut partners: Vec<Partner> = Vec::new();
        for entry in file.partners {
            let partner = Self::check(entry, development)?;
            if partners.iter().any(|other| other.id == partner.id) {
                return Err(ServerError::Config(format!("duplicate partner id {:?}", partner.id)));
            }
            let shared = partners.iter().find(|other| {
                other.keys.iter().any(|a| partner.keys.iter().any(|b| a == b))
                    || other.public_keys.iter().any(|key| partner.public_keys.contains(key))
            });
            if let Some(other) = shared {
                return Err(ServerError::Config(format!(
                    "partners {:?} and {:?} share a key: every partner needs its own",
                    other.id, partner.id
                )));
            }
            partners.push(partner);
        }
        Ok(Self { partners })
    }

    fn check(entry: PartnerEntry, development: bool) -> Result<Partner, ServerError> {
        let id_ok = (1..=64).contains(&entry.id.len())
            && entry.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !id_ok {
            return Err(ServerError::Config(format!(
                "partner id {:?} must be 1-64 characters from A-Z a-z 0-9 - _",
                entry.id.chars().take(64).collect::<String>()
            )));
        }
        let id = entry.id;
        let refuse = |what: String| ServerError::Config(format!("partner {id:?}: {what}"));
        let policy = secret_policy(development);
        for (name, secret) in
            [("secret", Some(&entry.secret)), ("previous_secret", entry.previous_secret.as_ref())]
        {
            if let Some(secret) = secret {
                secret.check(policy).map_err(|error| refuse(format!("{name}: {error}")))?;
            }
        }
        let mut public_keys = Vec::new();
        if entry.previous_public_key.is_some() && entry.public_key.is_none() {
            return Err(refuse("previous_public_key needs a public_key".to_owned()));
        }
        for key in [&entry.public_key, &entry.previous_public_key].into_iter().flatten() {
            public_keys.push(PublicKey::parse(key).map_err(|error| refuse(error.to_string()))?);
        }
        if let Some(url) = &entry.webhook_url {
            check_url(url, development).map_err(|error| refuse(format!("webhook_url: {error}")))?;
        }
        let filled = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let defaults = PartnerPolicy::default();
        let max_claims = entry.max_claims.unwrap_or(defaults.max_claims);
        if !(1..=MAX_CLAIMS).contains(&max_claims) {
            return Err(refuse(format!("max_claims must be 1 to {MAX_CLAIMS}")));
        }
        let partner = Partner {
            name: entry.name,
            keys: Keyring::with_previous(entry.secret, entry.previous_secret),
            public_keys,
            webhook_url: entry.webhook_url,
            redirect_hosts: entry.redirect_hosts,
            customer_contact: filled(entry.customer_contact),
            postal_address: filled(entry.postal_address),
            data_protection_officer: filled(entry.data_protection_officer),
            successor_url: entry.successor_url,
            policy: PartnerPolicy {
                new_gifts: entry.new_gifts.unwrap_or(defaults.new_gifts),
                unavailable: entry.unavailable,
                partner_file: entry.partner_file,
                reseller_licence: entry.reseller_licence,
                send_to_device: entry.send_to_device,
                max_claims,
                gifts_per_day: entry.gifts_per_day.unwrap_or(defaults.gifts_per_day),
                print_orders_per_day: entry
                    .print_orders_per_day
                    .unwrap_or(defaults.print_orders_per_day),
                print_copies_per_day: entry
                    .print_copies_per_day
                    .unwrap_or(defaults.print_copies_per_day),
                print_copies_per_order: entry
                    .print_copies_per_order
                    .unwrap_or(defaults.print_copies_per_order)
                    .clamp(1, 1_000),
                storage_bytes: entry
                    .storage_mb
                    .map_or(defaults.storage_bytes, |mb| u64::from(mb) * 1024 * 1024),
                sends_per_day: entry.sends_per_day.unwrap_or(defaults.sends_per_day),
                pending_webhooks: entry.pending_webhooks.unwrap_or(defaults.pending_webhooks),
                requests_per_minute: entry
                    .requests_per_minute
                    .unwrap_or(defaults.requests_per_minute)
                    .max(1),
            },
            id: id.clone(),
        };
        if partner.successor_url.as_deref().is_some_and(|url| !partner.allows_url(url, development))
        {
            return Err(refuse(
                "successor_url must be an https URL on one of the redirect_hosts".to_owned(),
            ));
        }
        Ok(partner)
    }
}

/// The most claims a gift may ever allow.
pub const MAX_CLAIMS: u32 = 10;

const fn secret_policy(development: bool) -> SecretPolicy {
    if development { SecretPolicy::Development } else { SecretPolicy::Production }
}

/// Retry policy of webhook deliveries (`docs/api.md` §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebhookPolicy {
    /// Deliveries attempted before an event is given up (at least 1).
    pub max_attempts: u32,
    /// Delay before the second attempt; doubled after each failure.
    pub base_delay_ms: u64,
    /// Upper bound of the delay between two attempts.
    pub max_delay_ms: u64,
    /// Time allowed for one delivery.
    pub timeout_ms: u64,
}

impl Default for WebhookPolicy {
    /// 8 attempts over about 10 minutes: 5 s, 10 s, 20 s … capped at 5 minutes.
    fn default() -> Self {
        Self { max_attempts: 8, base_delay_ms: 5_000, max_delay_ms: 300_000, timeout_ms: 10_000 }
    }
}

impl WebhookPolicy {
    /// Delay to wait after the `failed_attempts`-th failure (1-based): exponential
    /// backoff, capped.
    #[must_use]
    pub fn delay_after(&self, failed_attempts: u32) -> std::time::Duration {
        let shift = failed_attempts.saturating_sub(1).min(32);
        let delay = self.base_delay_ms.saturating_mul(1u64 << shift).min(self.max_delay_ms);
        std::time::Duration::from_millis(delay)
    }
}

/// Everything the server needs to know. Built from the environment with
/// [`Config::from_env`], or by hand for tests and demos ([`Config::for_tests`]).
#[derive(Clone)]
pub struct Config {
    /// `EBC_BIND`: listen address.
    pub bind: String,
    /// `EBC_PUBLIC_URL`: base of claim URLs, without trailing slash.
    pub public_url: String,
    /// `EBC_DATA_DIR`: database and uploaded files.
    pub data_dir: PathBuf,
    /// `EBC_DEV_MODE`: explicit development mode. Accepts short and published secrets,
    /// `http` and private addresses. Refused when the public URL is a public host.
    pub dev_mode: bool,
    /// `EBC_CODE_SECRET` and `EBC_CODE_SECRET_PREVIOUS`: HMAC keys of the gift codes. New
    /// codes use the first; codes issued under either keep working.
    pub code_keys: Keyring,
    /// Partners loaded from `EBC_PARTNERS`.
    pub partners: Vec<Partner>,
    /// `EBC_SMTP_URL`: `smtp://host:port` for send-to-device; `None` disables the feature.
    pub smtp_url: Option<String>,
    /// `EBC_SEND_FROM`: sender address recipients must approve (Send to Kindle).
    pub send_from: String,
    /// `EBC_SEND_DOMAINS`: allowed device e-mail domains, lower case.
    pub send_domains: Vec<String>,
    /// `EBC_PRINTER_URL`: print provider base URL.
    pub printer_url: Option<String>,
    /// `EBC_RATE_UNKNOWN_PER_10MIN`: unknown-code attempts per client before `429`
    /// (0 disables the per-client limit).
    pub rate_unknown_per_10min: u32,
    /// `EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN`: unknown codes from all clients before every
    /// further wrong guess gets `429` (0 disables the global budget).
    pub rate_unknown_global_per_10min: u32,
    /// `EBC_RATE_PARTNER_FAIL_PER_10MIN`: failed partner authentications (bad or stale
    /// signature, unknown partner) per client network before `/api/partner/*` answers
    /// `429` without reading anything (0 = off).
    pub rate_partner_fail_per_10min: u32,
    /// `EBC_MAX_INFLIGHT_BODY_MB`: request-body bytes held in memory by all requests
    /// together; beyond, a request answers `503 server_busy` (at least 1 MiB).
    pub max_inflight_body_bytes: usize,
    /// `EBC_RETENTION_DAYS`: how long a cancelled or expired gift keeps its record before
    /// it is anonymised (names, message, cover and card files removed). Names and message
    /// of a cancelled gift are blanked at once.
    pub retention_secs: i64,
    /// `EBC_RETENTION_AFTER_CLAIM_DAYS`: how long after its first claim a gift keeps the
    /// giver's and recipient's names and the message (default 365 days); the gift keeps
    /// working without them.
    pub retention_after_claim_secs: i64,
    /// `EBC_RETENTION_UNCLAIMED_DAYS`: how long a gift nobody claimed keeps the names and
    /// the message (default 730 days); the gift keeps working without them.
    pub retention_unclaimed_secs: i64,
    /// `EBC_RETENTION_CARD_PDF_DAYS`: how long a card PDF uploaded for a print order is
    /// kept when no order is placed (default 30 days). An accepted order deletes it.
    pub retention_card_pdf_secs: i64,
    /// `EBC_RETENTION_ORDER_REF_DAYS`: how long the partner's order reference is kept once
    /// the gift can no longer be claimed (default 730 days).
    pub retention_order_ref_secs: i64,
    /// `EBC_RETENTION_LOG_DAYS`: how long a line of the event log is kept (default 2190
    /// days, six years: the five years within which a contract can be sued on, and one).
    /// The log is archived month by month and deleted by whole files.
    pub retention_log_secs: i64,
    /// `EBC_BLOCKLIST`: path of the operator's file of blocked ISBNs and ISBN prefixes.
    pub blocklist: Option<PathBuf>,
    /// `EBC_OPERATOR`: who operates the service (name, address, registration), shown on
    /// the terms page.
    pub operator: Option<String>,
    /// `EBC_CONTACT_EMAIL`: the service's single point of contact (DSA arts 11–12; notices
    /// about a gift record), shown in the footer and on the help page.
    pub contact_email: Option<String>,
    /// `EBC_ACCESS_LOG_DAYS`: how long the reverse proxy keeps its log with visitors' IP
    /// addresses, said on the privacy page (`None`: no such log, nothing is said).
    pub access_log_days: Option<u32>,
    /// `EBC_SEND_MAX_MB`: largest file fetched from a partner and attached to a
    /// send-to-device e-mail (default 50 MB, Send to Kindle's own limit). The file is only
    /// held in memory while it is sent.
    pub max_send_bytes: u64,
    /// `EBC_SEND_CONCURRENCY`: files held and mailed at the same time.
    pub send_concurrency: u32,
    /// `EBC_SEND_PER_ADDRESS_PER_DAY`: files mailed to one device address per 24 hours.
    pub sends_per_address_per_day: u32,
    /// `EBC_SEND_GLOBAL_PER_DAY`: files mailed to devices per 24 hours, all together.
    pub sends_global_per_day: u32,
    /// `EBC_HEADER_TIMEOUT_SECS`: time a client has to send the request line and headers
    /// (also bounds idle keep-alive connections).
    pub header_read_timeout_secs: u64,
    /// `EBC_REQUEST_TIMEOUT_SECS`: time a request may take until its response starts,
    /// body upload included (`408` beyond).
    pub request_timeout_secs: u64,
    /// `EBC_BODY_IDLE_TIMEOUT_SECS`: longest pause between two pieces of a request body.
    pub body_idle_timeout_secs: u64,
    /// `EBC_MAX_CONNECTIONS`: open connections served at once; further ones wait in the
    /// listen backlog.
    pub max_connections: u32,
    /// `EBC_WEB_DIR`: directory of the static web app served at `/app/`.
    pub web_dir: Option<PathBuf>,
    /// `EBC_TRUST_PROXY`: believe the reverse proxy about who the client is.
    pub trust_proxy: bool,
    /// The header it says it in: `X-Forwarded-For` with `1`, `Forwarded` (RFC 7239) with
    /// `forwarded`.
    pub proxy_header: ProxyHeader,

    /// Largest accepted cover image, in bytes (20 MB).
    pub max_cover_bytes: usize,
    /// Largest accepted card PDF, in bytes.
    pub max_card_pdf_bytes: usize,
    /// Lifetime of a download session, in seconds.
    pub session_ttl_secs: i64,
    /// Lifetime of a pair code, in seconds (15 minutes).
    pub pair_ttl_secs: i64,
    /// Download links a partner is asked for during one session.
    pub max_links_per_session: u32,
    /// Times the code of a gift may be replaced.
    pub max_reissues: u32,
    /// Print orders accepted for one gift.
    pub max_print_orders_per_gift: u32,
    /// Failed claims of one gift per 10 minutes before the partner is no longer asked.
    pub failed_claims_per_10min: u32,
    /// Unknown codes a partner may look up per 10 minutes.
    pub partner_lookups_per_10min: u32,
    /// Notices accepted per client network and 10 minutes.
    pub notices_per_10min: u32,
    /// Accepted clock difference on signed partner requests, in seconds.
    pub partner_clock_skew_secs: i64,
    /// How long an `Idempotency-Key` is remembered, in seconds.
    pub idempotency_ttl_secs: i64,
    /// Webhook retry policy.
    pub webhook: WebhookPolicy,
    /// Time allowed for a call to the print provider or a partner's licence or file
    /// endpoint.
    pub outbound_timeout_ms: u64,
}

impl std::fmt::Debug for Config {
    /// Redacts the code secret (partners redact theirs).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("bind", &self.bind)
            .field("public_url", &self.public_url)
            .field("data_dir", &self.data_dir)
            .field("dev_mode", &self.dev_mode)
            .field("code_keys", &"***")
            .field("partners", &self.partners)
            .field("smtp_url", &self.smtp_url.as_ref().map(|_| "***"))
            .field("send_from", &self.send_from)
            .field("send_domains", &self.send_domains)
            .field("printer_url", &self.printer_url)
            .field("rate_unknown_per_10min", &self.rate_unknown_per_10min)
            .field("rate_unknown_global_per_10min", &self.rate_unknown_global_per_10min)
            .field("rate_partner_fail_per_10min", &self.rate_partner_fail_per_10min)
            .field("max_inflight_body_bytes", &self.max_inflight_body_bytes)
            .field("retention_secs", &self.retention_secs)
            .field("retention_after_claim_secs", &self.retention_after_claim_secs)
            .field("retention_unclaimed_secs", &self.retention_unclaimed_secs)
            .field("retention_card_pdf_secs", &self.retention_card_pdf_secs)
            .field("retention_order_ref_secs", &self.retention_order_ref_secs)
            .field("blocklist", &self.blocklist)
            .field("contact_email", &self.contact_email)
            .field("max_send_bytes", &self.max_send_bytes)
            .field("header_read_timeout_secs", &self.header_read_timeout_secs)
            .field("request_timeout_secs", &self.request_timeout_secs)
            .field("body_idle_timeout_secs", &self.body_idle_timeout_secs)
            .field("max_connections", &self.max_connections)
            .field("web_dir", &self.web_dir)
            .field("trust_proxy", &self.trust_proxy)
            .finish_non_exhaustive()
    }
}

/// The published secret of [`Config::for_tests`].
fn development_secret() -> Secret {
    // Sixteen characters are all the development policy asks for; `generate` is only the
    // fallback that keeps this function total.
    Secret::parse("ebc-test-code-secret-not-for-production", SecretPolicy::Development)
        .unwrap_or_else(|_| Secret::generate(&[0; 32]))
}

/// Name of the file under the data directory where a development code secret is kept.
const DEV_SECRET_FILE: &str = "code-secret";

impl Config {
    /// The documented defaults, with a fixed development secret. **Not for production**:
    /// the code secret is public.
    #[must_use]
    pub fn for_tests() -> Self {
        Self {
            bind: "127.0.0.1:8080".to_owned(),
            public_url: "http://127.0.0.1:8080".to_owned(),
            data_dir: PathBuf::from("./var"),
            dev_mode: true,
            code_keys: Keyring::new(development_secret()),
            partners: Vec::new(),
            smtp_url: None,
            send_from: "livraison@localhost".to_owned(),
            send_domains: vec!["kindle.com".to_owned(), "pbsync.com".to_owned()],
            printer_url: None,
            rate_unknown_per_10min: 10,
            rate_unknown_global_per_10min: 500,
            rate_partner_fail_per_10min: 30,
            max_inflight_body_bytes: 256 * 1024 * 1024,
            retention_secs: 30 * 86_400,
            retention_after_claim_secs: 365 * 86_400,
            retention_unclaimed_secs: 730 * 86_400,
            retention_card_pdf_secs: 30 * 86_400,
            retention_order_ref_secs: 730 * 86_400,
            retention_log_secs: 2_190 * 86_400,
            blocklist: None,
            operator: None,
            contact_email: None,
            access_log_days: None,
            max_send_bytes: 50 * 1024 * 1024,
            send_concurrency: 2,
            sends_per_address_per_day: 5,
            sends_global_per_day: 1_000,
            header_read_timeout_secs: 30,
            request_timeout_secs: 300,
            body_idle_timeout_secs: 30,
            max_connections: 1_024,
            web_dir: None,
            trust_proxy: false,
            proxy_header: ProxyHeader::default(),
            max_cover_bytes: 20 * 1024 * 1024,
            max_card_pdf_bytes: 64 * 1024 * 1024,
            session_ttl_secs: 15 * 60,
            pair_ttl_secs: 15 * 60,
            max_links_per_session: 2,
            max_reissues: 5,
            max_print_orders_per_gift: 3,
            failed_claims_per_10min: 10,
            partner_lookups_per_10min: 30,
            notices_per_10min: 3,
            partner_clock_skew_secs: 300,
            idempotency_ttl_secs: 24 * 3600,
            webhook: WebhookPolicy::default(),
            outbound_timeout_ms: 15_000,
        }
    }

    /// Reads the configuration from the process environment (`docs/api.md` §6).
    ///
    /// # Errors
    /// [`ServerError::Config`] for unusable values, a missing `EBC_CODE_SECRET` outside
    /// development, or an unreadable partners file.
    pub fn from_env() -> Result<Self, ServerError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Like [`from_env`](Self::from_env), reading variables through `lookup` (testable).
    ///
    /// # Errors
    /// See [`from_env`](Self::from_env).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ServerError> {
        let get = |name: &str| lookup(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let mut config = Self::for_tests();

        if let Some(bind) = get("EBC_BIND") {
            config.bind = bind;
        }
        if let Some(url) = get("EBC_PUBLIC_URL") {
            config.public_url = url;
        }
        config.dev_mode = flag("EBC_DEV_MODE", get("EBC_DEV_MODE"))?;
        config.public_url = normalise_public_url(&config.public_url, config.dev_mode)?;
        if let Some(dir) = get("EBC_DATA_DIR") {
            config.data_dir = PathBuf::from(dir);
        }
        let development = config.dev_mode;
        // `NAME`, or the content of the file named by `NAME_FILE`.
        let secret_text = |name: &str| -> Result<Option<String>, ServerError> {
            let path = match (get(name), get(&format!("{name}_FILE"))) {
                (Some(_), Some(_)) => {
                    return Err(ServerError::Config(format!(
                        "{name} and {name}_FILE are both set: keep one"
                    )));
                }
                (None, None) => return Ok(None),
                (value @ Some(_), None) => return Ok(value),
                (None, Some(path)) => path,
            };
            let text = std::fs::read_to_string(&path)
                .map_err(|e| ServerError::Config(format!("{name}_FILE ({path}): {e}")))?;
            match text.trim() {
                "" => Err(ServerError::Config(format!("{name}_FILE ({path}) is empty"))),
                text => Ok(Some(text.to_owned())),
            }
        };
        let secret = |name: &str| -> Result<Option<Secret>, ServerError> {
            secret_text(name)?
                .map(|text| Secret::parse(&text, secret_policy(development)))
                .transpose()
                .map_err(|error| ServerError::Config(format!("{name}: {error}")))
        };
        let current = match secret("EBC_CODE_SECRET")? {
            Some(secret) => secret,
            None if config.dev_mode => dev_secret(&config.data_dir)?,
            None => {
                return Err(ServerError::Config(
                    "EBC_CODE_SECRET is required: generate it with `ebc-server genkey` and keep a \
                     copy offline (without it every printed card is dead)"
                        .to_owned(),
                ));
            }
        };
        config.code_keys = Keyring::with_previous(current, secret("EBC_CODE_SECRET_PREVIOUS")?);
        if let Some(path) = get("EBC_PARTNERS") {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| ServerError::Config(format!("EBC_PARTNERS ({path}): {e}")))?;
            config.partners = PartnersFile::parse(&text, config.dev_mode)?.partners;
        }
        config.blocklist = get("EBC_BLOCKLIST").map(PathBuf::from);
        config.operator = get("EBC_OPERATOR");
        config.smtp_url = secret_text("EBC_SMTP_URL")?;
        if let Some(url) = &config.smtp_url {
            let ok = reqwest::Url::parse(url)
                .is_ok_and(|u| matches!(u.scheme(), "smtp" | "smtps") && u.has_host());
            if !ok {
                return Err(ServerError::Config(
                    "EBC_SMTP_URL must look like smtp://host:port".to_owned(),
                ));
            }
        }
        if let Some(from) = get("EBC_SEND_FROM") {
            if from.parse::<lettre::message::Mailbox>().is_err() {
                return Err(ServerError::Config(
                    "EBC_SEND_FROM must be an e-mail address".to_owned(),
                ));
            }
            config.send_from = from;
        }
        if let Some(domains) = get("EBC_SEND_DOMAINS") {
            config.send_domains = parse_domains(&domains)?;
        }
        config.printer_url = match get("EBC_PRINTER_URL") {
            Some(url) => {
                check_url(&url, config.dev_mode)
                    .map_err(|error| ServerError::Config(format!("EBC_PRINTER_URL: {error}")))?;
                Some(url.trim_end_matches('/').to_owned())
            }
            None => None,
        };
        let number = |name: &str, default: u32| -> Result<u32, ServerError> {
            match get(name) {
                Some(text) => text.parse::<u32>().map_err(|_| {
                    ServerError::Config(format!("{name} must be a non-negative integer"))
                }),
                None => Ok(default),
            }
        };
        config.rate_unknown_per_10min =
            number("EBC_RATE_UNKNOWN_PER_10MIN", config.rate_unknown_per_10min)?;
        config.rate_unknown_global_per_10min =
            number("EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN", config.rate_unknown_global_per_10min)?;
        config.rate_partner_fail_per_10min =
            number("EBC_RATE_PARTNER_FAIL_PER_10MIN", config.rate_partner_fail_per_10min)?;
        const MIB: u64 = 1024 * 1024;
        let positive = |name: &str, default: u32| -> Result<u32, ServerError> {
            match number(name, default)? {
                0 => Err(ServerError::Config(format!("{name} must be at least 1"))),
                value => Ok(value),
            }
        };
        if get("EBC_MAX_INFLIGHT_BODY_MB").is_some() {
            let mb = positive("EBC_MAX_INFLIGHT_BODY_MB", 1)?;
            config.max_inflight_body_bytes =
                usize::try_from(u64::from(mb) * MIB).unwrap_or(usize::MAX);
        }
        let days = number("EBC_RETENTION_DAYS", 30)?;
        config.retention_secs = i64::from(days) * 86_400;
        let days = positive("EBC_RETENTION_AFTER_CLAIM_DAYS", 365)?;
        config.retention_after_claim_secs = i64::from(days) * 86_400;
        let days = positive("EBC_RETENTION_UNCLAIMED_DAYS", 730)?;
        config.retention_unclaimed_secs = i64::from(days) * 86_400;
        let days = positive("EBC_RETENTION_CARD_PDF_DAYS", 30)?;
        config.retention_card_pdf_secs = i64::from(days) * 86_400;
        let days = positive("EBC_RETENTION_ORDER_REF_DAYS", 730)?;
        config.retention_order_ref_secs = i64::from(days) * 86_400;
        config.access_log_days = Some(number("EBC_ACCESS_LOG_DAYS", 0)?).filter(|days| *days > 0);
        let days = positive("EBC_RETENTION_LOG_DAYS", 2_190)?;
        config.retention_log_secs = i64::from(days) * 86_400;
        config.send_concurrency = positive("EBC_SEND_CONCURRENCY", config.send_concurrency)?;
        config.sends_per_address_per_day =
            positive("EBC_SEND_PER_ADDRESS_PER_DAY", config.sends_per_address_per_day)?;
        config.sends_global_per_day =
            positive("EBC_SEND_GLOBAL_PER_DAY", config.sends_global_per_day)?;
        config.max_send_bytes = u64::from(positive("EBC_SEND_MAX_MB", 50)?) * MIB;
        config.contact_email = match get("EBC_CONTACT_EMAIL") {
            Some(address) => {
                let plain = address.len() <= 254
                    && !address.contains(['<', '>', '"', ' '])
                    && address.parse::<lettre::Address>().is_ok();
                if !plain {
                    return Err(ServerError::Config(
                        "EBC_CONTACT_EMAIL must be a plain e-mail address".to_owned(),
                    ));
                }
                Some(address)
            }
            None => None,
        };
        config.header_read_timeout_secs = u64::from(positive("EBC_HEADER_TIMEOUT_SECS", 30)?);
        config.request_timeout_secs = u64::from(positive("EBC_REQUEST_TIMEOUT_SECS", 300)?);
        config.body_idle_timeout_secs = u64::from(positive("EBC_BODY_IDLE_TIMEOUT_SECS", 30)?);
        config.max_connections = positive("EBC_MAX_CONNECTIONS", 1_024)?;
        config.web_dir = get("EBC_WEB_DIR").map(PathBuf::from);
        match get("EBC_TRUST_PROXY") {
            Some(value) if value.eq_ignore_ascii_case("forwarded") => {
                (config.trust_proxy, config.proxy_header) = (true, ProxyHeader::Forwarded);
            }
            value => config.trust_proxy = flag("EBC_TRUST_PROXY", value)?,
        }
        for partner in &config.partners {
            if partner.keys.iter().any(|a| config.code_keys.iter().any(|b| a == b)) {
                return Err(ServerError::Config(format!(
                    "EBC_CODE_SECRET is also the secret of partner {:?}: every use needs its own",
                    partner.id
                )));
            }
        }
        Ok(config)
    }

    /// What the operator should know before going on: a public URL that is hard to type,
    /// mail in clear, missing legal information. Empty in development.
    ///
    /// The card prints the host in lower case and its QR code encodes the URL in upper
    /// case, so the host should be short and made of letters and dots only
    /// (`docs/research/05-ereader-distribution-ux.md`, implication 23).
    #[must_use]
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if self.dev_mode {
            return warnings;
        }
        let host = self.public_host();
        if !host.bytes().all(|b| b.is_ascii_lowercase() || b == b'.') {
            warnings.push(format!(
                "EBC_PUBLIC_URL host {host:?} is not made of lower-case letters and dots only: \
                 it is typed by hand on e-readers and upper-cased in the QR code"
            ));
        }
        if host.len() > 12 {
            warnings.push(format!("EBC_PUBLIC_URL host {host:?} is long to type on an e-reader"));
        }
        let mail = self.smtp_url.as_deref().and_then(|url| reqwest::Url::parse(url).ok());
        if mail.is_some_and(|url| {
            url.scheme() == "smtp"
                && !is_loopback_host(&url)
                && !url.query().is_some_and(|q| q.contains("tls=required"))
        }) {
            warnings.push(
                "EBC_SMTP_URL is plain SMTP to another machine: device addresses and books \
                 travel in clear; use smtps:// or ?tls=required"
                    .to_owned(),
            );
        }
        if self.contact_email.is_none() {
            warnings.push(
                "EBC_CONTACT_EMAIL is not set: a contact point is a legal duty (DSA art. 11, 12)"
                    .to_owned(),
            );
        }
        if self.operator.is_none() {
            warnings.push("EBC_OPERATOR is not set: the terms page names no operator".to_owned());
        }
        for partner in self.partners.iter().filter(|p| p.customer_contact.is_none()) {
            warnings.push(format!(
                "partner {:?} has no customer_contact: its recipients cannot be told whom to ask",
                partner.id
            ));
        }
        for partner in self.partners.iter().filter(|p| p.postal_address.is_none()) {
            warnings.push(format!(
                "partner {:?} has no postal_address: /confidentialite cannot fully name the \
                 controller (GDPR art. 14)",
                partner.id
            ));
        }
        warnings
    }

    /// What [`Db::purge`](crate::store::Db::purge) drops, and when.
    #[must_use]
    pub fn purge_policy(&self) -> crate::store::PurgePolicy {
        crate::store::PurgePolicy {
            idempotency_ttl_secs: self.idempotency_ttl_secs,
            retention_secs: self.retention_secs,
            retention_after_claim_secs: self.retention_after_claim_secs,
            retention_unclaimed_secs: self.retention_unclaimed_secs,
            retention_card_pdf_secs: self.retention_card_pdf_secs,
            retention_order_ref_secs: self.retention_order_ref_secs,
            retention_record_secs: self.retention_log_secs,
        }
    }

    /// The audience partners sign their requests for: the host of the public URL.
    #[must_use]
    pub fn audience(&self) -> String {
        ebc_partner::audience_of(&self.public_url).unwrap_or_default()
    }

    /// The header in which a trusted reverse proxy names the client; `None` without one.
    #[must_use]
    pub fn trusted_header(&self) -> Option<ProxyHeader> {
        self.trust_proxy.then_some(self.proxy_header)
    }

    /// The partner with this id, if configured.
    #[must_use]
    pub fn partner(&self, id: &str) -> Option<&Partner> {
        self.partners.iter().find(|p| p.id == id)
    }

    /// The host (and port, if any) of the public URL, as people type it: `ebk.example`.
    #[must_use]
    pub fn public_host(&self) -> &str {
        let rest = self.public_url.split_once("://").map_or(self.public_url.as_str(), |(_, r)| r);
        rest.split('/').next().unwrap_or(rest)
    }
}

/// `0`/`1` (also `true`, `false`, `yes`, `no`, `on`, `off`); absent is `0`.
fn flag(name: &str, value: Option<String>) -> Result<bool, ServerError> {
    match value.as_deref() {
        None | Some("0" | "false" | "no" | "off") => Ok(false),
        Some("1" | "true" | "yes" | "on") => Ok(true),
        Some(other) => Err(ServerError::Config(format!("{name} must be 0 or 1, got {other:?}"))),
    }
}

/// Validates `EBC_PUBLIC_URL` and strips trailing slashes: a private host needs the
/// development mode, and the development mode a private host.
fn normalise_public_url(url: &str, development: bool) -> Result<String, ServerError> {
    let trimmed = url.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|e| ServerError::Config(format!("EBC_PUBLIC_URL: {e}")))?;
    let plain = matches!(parsed.scheme(), "http" | "https")
        && parsed.has_host()
        && parsed.path() == "/"
        && parsed.query().is_none()
        && parsed.fragment().is_none()
        && parsed.username().is_empty();
    if !plain {
        return Err(ServerError::Config(
            "EBC_PUBLIC_URL must be http(s)://host[:port] without path, query or credentials"
                .to_owned(),
        ));
    }
    if development && !is_private_host(&parsed) {
        return Err(ServerError::Config(
            "EBC_DEV_MODE=1 switches protections off: it is refused with a public EBC_PUBLIC_URL"
                .to_owned(),
        ));
    }
    if !development {
        check_url(trimmed, false).map_err(|error| {
            ServerError::Config(format!(
                "EBC_PUBLIC_URL: {error} (set EBC_DEV_MODE=1 for a trial on this machine)"
            ))
        })?;
    }
    Ok(trimmed.to_owned())
}

/// Loads the development secret from the data directory, creating it on first use.
fn dev_secret(data_dir: &Path) -> Result<Secret, ServerError> {
    let path = data_dir.join(DEV_SECRET_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path)
        && let Ok(secret) = Secret::parse(existing.trim(), SecretPolicy::Production)
    {
        return Ok(secret);
    }
    let secret = generate_secret()?;
    crate::files::create_private_dir(data_dir)
        .and_then(|()| crate::files::write_private(&path, secret.expose().as_bytes()))
        .map_err(|e| ServerError::Storage(format!("{}: {e}", path.display())))?;
    tracing::warn!(
        path = %path.display(),
        "EBC_CODE_SECRET is not set: generated a development secret"
    );
    Ok(secret)
}

/// A new shared secret from the operating system's random generator.
///
/// # Errors
/// [`ServerError::Config`] when the generator fails.
pub fn generate_secret() -> Result<Secret, ServerError> {
    use crate::clock::Entropy;
    let mut bytes = [0u8; 32];
    crate::clock::OsEntropy.fill(&mut bytes).map_err(|e| ServerError::Config(e.to_string()))?;
    Ok(Secret::generate(&bytes))
}

/// A new Ed25519 key pair for a partner's requests.
///
/// # Errors
/// [`ServerError::Config`] when the random generator fails.
pub fn generate_signing_key() -> Result<ebc_partner::SigningKey, ServerError> {
    use crate::clock::Entropy;
    let mut bytes = [0u8; 32];
    crate::clock::OsEntropy.fill(&mut bytes).map_err(|e| ServerError::Config(e.to_string()))?;
    ebc_partner::SigningKey::generate(&bytes).map_err(|e| ServerError::Config(e.to_string()))
}

/// Parses a comma-separated list of e-mail domains.
fn parse_domains(list: &str) -> Result<Vec<String>, ServerError> {
    let mut domains = Vec::new();
    for raw in list.split(',') {
        let domain = raw.trim().trim_start_matches('@').to_ascii_lowercase();
        if domain.is_empty() {
            continue;
        }
        let ok = domain.len() <= 253
            && domain.contains('.')
            && domain.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && !label.starts_with('-')
                    && !label.ends_with('-')
            });
        if !ok {
            return Err(ServerError::Config(format!(
                "EBC_SEND_DOMAINS: {raw:?} is not a domain name"
            )));
        }
        if !domains.contains(&domain) {
            domains.push(domain);
        }
    }
    Ok(domains)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> =
            pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn the_development_partners_file_of_the_readme_is_valid() {
        let file = PartnersFile::parse(include_str!("../partners.dev.toml"), true).unwrap();
        let ids: Vec<&str> = file.partners.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["septante", "grande-enseigne", "etagere"]);
        assert!(file.partners[0].allows_url("http://127.0.0.1:8101/cadeau/activer", true));
        assert!(!file.partners[0].allows_url("http://127.0.0.1:8102/cadeau/activer", true));
        assert!(file.partners[2].allows_url("http://127.0.0.1:8104/api/ebc/link", true));
        assert!(file.partners.iter().all(|p| p.name.contains("démo")), "demo names say so");
    }

    const DEV: (&str, &str) = ("EBC_DEV_MODE", "1");
    /// A secret nobody published: drawn anew for each test run.
    fn random_secret() -> String {
        generate_secret().unwrap().expose().to_owned()
    }

    #[test]
    fn warnings_flag_hosts_that_are_hard_to_type_and_missing_legal_information() {
        let with = |url: &str| {
            let mut config = Config::for_tests();
            config.dev_mode = false;
            config.contact_email = Some("contact@ebk.example".to_owned());
            config.operator = Some("Demo".to_owned());
            config.public_url = url.to_owned();
            config
        };
        assert!(Config::for_tests().warnings().is_empty(), "development");
        assert!(with("https://ebk.example").warnings().is_empty());
        assert_eq!(with("https://e-book4u.example").warnings().len(), 2, "hyphen, and long");
        assert_eq!(with("https://cadeau.livres.example").warnings().len(), 1, "long");
        let mut bare = with("https://ebk.example");
        (bare.contact_email, bare.operator) = (None, None);
        bare.smtp_url = Some("smtp://relay.example:25".to_owned());
        bare.partners = PartnersFile::parse(PARTNERS, true).unwrap().partners;
        assert_eq!(bare.warnings().len(), 7, "{:?}", bare.warnings());
        for tls in
            ["smtps://relay.example", "smtp://relay.example?tls=required", "smtp://127.0.0.1"]
        {
            bare.smtp_url = Some(tls.to_owned());
            assert_eq!(bare.warnings().len(), 6, "{tls}");
        }
    }

    #[test]
    fn defaults_match_the_contract() {
        let dir = tempfile::tempdir().unwrap();
        let config =
            Config::from_lookup(env(&[DEV, ("EBC_DATA_DIR", dir.path().to_str().unwrap())]))
                .unwrap();
        assert_eq!(config.bind, "127.0.0.1:8080");
        assert_eq!(config.public_url, "http://127.0.0.1:8080");
        assert_eq!(config.send_from, "livraison@localhost");
        assert_eq!(config.send_domains, ["kindle.com", "pbsync.com"]);
        assert_eq!(config.rate_unknown_per_10min, 10);
        assert_eq!(config.rate_unknown_global_per_10min, 500);
        assert!(!config.trust_proxy);
        assert!(config.smtp_url.is_none() && config.printer_url.is_none());
        assert!(config.web_dir.is_none() && config.partners.is_empty());
        assert_eq!(config.pair_ttl_secs, 900);
        assert_eq!(config.max_links_per_session, 2);
        assert_eq!(PartnerPolicy::default().max_claims, 5);
        assert_eq!(config.retention_unclaimed_secs, 730 * 86_400);
        assert_eq!(config.retention_card_pdf_secs, 30 * 86_400);
        assert_eq!(config.retention_order_ref_secs, 730 * 86_400);
        assert_eq!((config.send_concurrency, config.sends_per_address_per_day), (2, 5));
        assert_eq!(config.partner_clock_skew_secs, 300);
        assert_eq!(config.retention_secs, 30 * 86_400);
        assert_eq!(config.retention_after_claim_secs, 365 * 86_400);
        assert_eq!(config.max_send_bytes, 50 * 1024 * 1024);
        assert!(config.contact_email.is_none());
        assert_eq!(config.header_read_timeout_secs, 30);
        assert_eq!(config.request_timeout_secs, 300);
        assert_eq!(config.body_idle_timeout_secs, 30);
        assert_eq!(config.max_connections, 1_024);
        assert_eq!(config.max_inflight_body_bytes, 256 * 1024 * 1024);
        assert_eq!(config.rate_partner_fail_per_10min, 30);
        // A development secret was generated and is stable across restarts.
        assert_eq!(config.code_keys.current().check(SecretPolicy::Production), Ok(()));
        let again =
            Config::from_lookup(env(&[DEV, ("EBC_DATA_DIR", dir.path().to_str().unwrap())]))
                .unwrap();
        assert_eq!(again.code_keys, config.code_keys);
        // Never without saying so.
        assert!(Config::from_lookup(env(&[])).is_err(), "a loopback URL is not enough");
    }

    #[test]
    fn secret_is_required_outside_development() {
        let error = Config::from_lookup(env(&[("EBC_PUBLIC_URL", "https://ebk.example")]))
            .unwrap_err()
            .to_string();
        assert!(error.contains("EBC_CODE_SECRET"), "{error}");
        let own = random_secret();
        let config = Config::from_lookup(env(&[
            ("EBC_PUBLIC_URL", "https://ebk.example/"),
            ("EBC_CODE_SECRET", &own),
        ]))
        .unwrap();
        assert_eq!(config.public_url, "https://ebk.example");
        assert_eq!(
            (config.public_host(), config.audience().as_str()),
            ("ebk.example", "ebk.example")
        );
        assert_eq!(config.code_keys.current().expose(), own);
        // From a file, as service managers hand secrets over.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        std::fs::write(&path, format!("{own}\n")).unwrap();
        let public = ("EBC_PUBLIC_URL", "https://ebk.example/");
        let file = ("EBC_CODE_SECRET_FILE", path.to_str().unwrap());
        let config = Config::from_lookup(env(&[public, file])).unwrap();
        assert_eq!(config.code_keys.current().expose(), own);
        // Both at once: which one counts would be a guess. An empty file is a mistake.
        assert!(Config::from_lookup(env(&[public, file, ("EBC_CODE_SECRET", &own)])).is_err());
        std::fs::write(&path, "\n").unwrap();
        assert!(Config::from_lookup(env(&[public, file])).is_err());
        // The secret of the codes is nobody else's.
        std::fs::write(&path, format!("[[partners]]\nid = \"a\"\nsecret = \"{own}\"\n")).unwrap();
        let shared = [public, ("EBC_CODE_SECRET", &own), ("EBC_PARTNERS", path.to_str().unwrap())];
        let error = Config::from_lookup(env(&shared)).unwrap_err().to_string();
        assert!(error.contains("own") && !error.contains(&own), "{error}");
    }

    #[test]
    fn unusable_values_are_refused() {
        let secret = ("EBC_CODE_SECRET", "0123456789abcdef0123");
        for (name, value) in [
            ("EBC_PUBLIC_URL", "ebk.example"),
            ("EBC_PUBLIC_URL", "https://ebk.example/path"),
            ("EBC_PUBLIC_URL", "https://user:pw@ebk.example"),
            ("EBC_PUBLIC_URL", "ftp://ebk.example"),
            ("EBC_PUBLIC_URL", "https://ebk.example?x=1"),
            ("EBC_PUBLIC_URL", "https://ebk.example"),
            ("EBC_DEV_MODE", "maybe"),
            ("EBC_RETENTION_UNCLAIMED_DAYS", "0"),
            ("EBC_SEND_CONCURRENCY", "0"),
            ("EBC_SMTP_URL", "localhost:25"),
            ("EBC_SMTP_URL", "http://localhost"),
            ("EBC_PRINTER_URL", "printer.example"),
            ("EBC_RATE_UNKNOWN_PER_10MIN", "-1"),
            ("EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN", "many"),
            ("EBC_TRUST_PROXY", "maybe"),
            ("EBC_SEND_DOMAINS", "kindle.com, not a domain"),
            ("EBC_PARTNERS", "/nonexistent/partners.toml"),
            ("EBC_HEADER_TIMEOUT_SECS", "0"),
            ("EBC_MAX_CONNECTIONS", "0"),
            ("EBC_MAX_INFLIGHT_BODY_MB", "0"),
            ("EBC_RETENTION_DAYS", "-3"),
            ("EBC_RETENTION_AFTER_CLAIM_DAYS", "0"),
            ("EBC_RETENTION_AFTER_CLAIM_DAYS", "a year"),
            ("EBC_SEND_MAX_MB", "0"),
            ("EBC_CONTACT_EMAIL", "not an address"),
            ("EBC_CONTACT_EMAIL", "Abuse <abuse@ebk.example>"),
        ] {
            let result = Config::from_lookup(env(&[DEV, secret, (name, value)]));
            assert!(result.is_err(), "{name}={value} should be refused");
        }
    }

    #[test]
    fn values_are_parsed() {
        let config = Config::from_lookup(env(&[
            DEV,
            ("EBC_CODE_SECRET", "0123456789abcdef0123"),
            ("EBC_BIND", "0.0.0.0:9000"),
            ("EBC_SMTP_URL", "smtp://127.0.0.1:2525"),
            ("EBC_SEND_FROM", "cadeau@ebk.example"),
            ("EBC_SEND_DOMAINS", " Kindle.com , @pbsync.com,kindle.com ,"),
            ("EBC_PRINTER_URL", "http://127.0.0.1:8091/"),
            ("EBC_RATE_UNKNOWN_PER_10MIN", "3"),
            ("EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN", "40"),
            ("EBC_WEB_DIR", "/srv/web"),
            ("EBC_TRUST_PROXY", "1"),
            ("EBC_RETENTION_DAYS", "7"),
            ("EBC_RETENTION_AFTER_CLAIM_DAYS", "90"),
            ("EBC_CONTACT_EMAIL", "contact@ebk.example"),
            ("EBC_SEND_MAX_MB", "20"),
            ("EBC_MAX_INFLIGHT_BODY_MB", "64"),
            ("EBC_HEADER_TIMEOUT_SECS", "10"),
            ("EBC_REQUEST_TIMEOUT_SECS", "60"),
            ("EBC_BODY_IDLE_TIMEOUT_SECS", "5"),
            ("EBC_MAX_CONNECTIONS", "64"),
            ("EBC_RATE_PARTNER_FAIL_PER_10MIN", "5"),
        ]))
        .unwrap();
        assert_eq!(config.retention_secs, 7 * 86_400);
        assert_eq!(config.retention_after_claim_secs, 90 * 86_400);
        assert_eq!(config.contact_email.as_deref(), Some("contact@ebk.example"));
        assert_eq!(config.max_send_bytes, 20 * 1024 * 1024);
        assert_eq!(config.max_inflight_body_bytes, 64 * 1024 * 1024);
        assert_eq!((config.header_read_timeout_secs, config.request_timeout_secs), (10, 60));
        assert_eq!((config.body_idle_timeout_secs, config.max_connections), (5, 64));
        assert_eq!(config.rate_partner_fail_per_10min, 5);
        assert_eq!(config.bind, "0.0.0.0:9000");
        assert_eq!(config.smtp_url.as_deref(), Some("smtp://127.0.0.1:2525"));
        assert_eq!(config.send_from, "cadeau@ebk.example");
        assert_eq!(config.send_domains, ["kindle.com", "pbsync.com"]);
        assert_eq!(config.printer_url.as_deref(), Some("http://127.0.0.1:8091"));
        assert_eq!(config.rate_unknown_per_10min, 3);
        assert_eq!(config.rate_unknown_global_per_10min, 40);
        assert_eq!(config.web_dir.as_deref(), Some(Path::new("/srv/web")));
        assert!(config.trust_proxy && config.proxy_header == ProxyHeader::XForwardedFor);
        let rfc = Config::from_lookup(env(&[
            DEV,
            ("EBC_CODE_SECRET", "0123456789abcdef0123"),
            ("EBC_TRUST_PROXY", "forwarded"),
        ]))
        .unwrap();
        assert!(rfc.trust_proxy && rfc.proxy_header == ProxyHeader::Forwarded);
        assert_eq!(config.public_host(), "127.0.0.1:8080");
    }

    const PARTNERS: &str = r#"
[[partners]]
id = "librairie-demo"
name = "Librairie Démo"
secret = "0123456789abcdef-demo"
webhook_url = "http://127.0.0.1:8090/webhooks/ebc"
redirect_hosts = ["127.0.0.1:8090", "store.example"]

[[partners]]
id = "autre"
secret = "another-secret-of-16+"
"#;

    #[test]
    fn partners_file_is_parsed_and_validated() {
        let file = PartnersFile::parse(PARTNERS, true).unwrap();
        assert_eq!(file.partners.len(), 2);
        let demo = &file.partners[0];
        assert_eq!(demo.display_name(), "Librairie Démo");
        assert_eq!(demo.webhook_url.as_deref(), Some("http://127.0.0.1:8090/webhooks/ebc"));
        assert_eq!(file.partners[1].display_name(), "autre");
        assert!(file.partners[1].redirect_hosts.is_empty());
        // The secret never appears in debug output.
        assert!(!format!("{demo:?}").contains("0123456789abcdef-demo"));

        let through_env = {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("partners.toml");
            std::fs::write(&path, PARTNERS).unwrap();
            Config::from_lookup(env(&[
                DEV,
                ("EBC_CODE_SECRET", "0123456789abcdef0123"),
                ("EBC_PARTNERS", path.to_str().unwrap()),
            ]))
            .unwrap()
        };
        assert!(through_env.partner("librairie-demo").is_some());
        assert!(through_env.partner("nobody").is_none());
        assert!(!format!("{through_env:?}").contains("0123456789abcdef"));

        for bad in [
            "partners = 3",
            "[[partners]]\nid = \"a\"\n",
            "[[partners]]\nid = \"a\"\nsecret = \"short\"\n",
            "[[partners]]\nid = \"a b\"\nsecret = \"0123456789abcdef\"\n",
            "[[partners]]\nid = \"\"\nsecret = \"0123456789abcdef\"\n",
            "[[partners]]\nid = \"a\"\nsecret = \"0123456789abcdef\"\nwebhook_url = \"ftp://x\"\n",
            "[[partners]]\nid = \"a\"\nsecret = \"0123456789abcdef\"\n[[partners]]\nid = \"a\"\nsecret = \"0123456789abcdef\"\n",
            "not toml at all [",
        ] {
            assert!(PartnersFile::parse(bad, true).is_err(), "{bad:?}");
        }
        assert!(PartnersFile::parse("", true).unwrap().partners.is_empty());
    }

    #[test]
    fn redirect_hosts_gate_delivery_urls() {
        let partner = &PartnersFile::parse(PARTNERS, true).unwrap().partners[0];
        for allowed in [
            "http://127.0.0.1:8090/gift/redeem",
            "https://store.example/gift/redeem?x=1",
            "https://STORE.EXAMPLE:8443/x",
        ] {
            assert!(partner.allows_url(allowed, true), "{allowed}");
        }
        for refused in [
            "http://127.0.0.1:8091/gift/redeem",
            "http://127.0.0.1/gift/redeem",
            "https://evil.example/gift/redeem",
            "http://store.example/",
            "https://store.example.evil.example/",
            "https://evil.example/?h=store.example",
            "https://store.example@evil.example/",
            "https://user:pw@store.example/",
            "javascript:alert(1)",
            "ftp://store.example/",
            "//store.example/x",
            "store.example",
            "",
        ] {
            assert!(!partner.allows_url(refused, true), "{refused}");
        }
        assert!(partner.allows_url("https://store.example/x", false));
        for refused in ["https://store.example:8443/x", "http://127.0.0.1:8090/gift/redeem"] {
            assert!(!partner.allows_url(refused, false), "{refused}");
        }
        let nobody = &PartnersFile::parse(PARTNERS, true).unwrap().partners[1];
        assert!(!nobody.allows_url("https://store.example/", true));
    }

    #[test]
    fn webhook_backoff_doubles_and_is_capped() {
        let policy =
            WebhookPolicy { max_attempts: 5, base_delay_ms: 100, max_delay_ms: 450, timeout_ms: 1 };
        let delays: Vec<u128> = (1..=5).map(|n| policy.delay_after(n).as_millis()).collect();
        assert_eq!(delays, [100, 200, 400, 450, 450]);
        assert_eq!(policy.delay_after(0).as_millis(), 100);
        assert_eq!(policy.delay_after(u32::MAX).as_millis(), 450);
    }
}
