//! Configuration: environment variables (`crates/ebc-shelf/README.md`), with the checks a
//! deployment needs. Development (plain `http`, short published secrets) is an explicit
//! mode, `EBC_SHELF_DEV_MODE=1`: nothing is relaxed because an address looks local.

use std::path::PathBuf;

use ebc_partner::{Keyring, ProxyHeader, Secret, SecretPolicy, Signer, SigningKey, check_url};

/// Who may upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `own`: only the operator's own account exists and uploads — an author or publisher
    /// hosting their own books. Sign-up is closed.
    Own,
    /// `multi`: several rights holders, **by invitation**; the operator moderates. Not
    /// ready for open sign-up, which the shelf does not offer.
    Multi,
}

/// The value `EBC_SHELF_MULTI_ACKNOWLEDGE` must have for `multi` mode.
pub const MULTI_ACKNOWLEDGEMENT: &str = "i-review-uploads-and-notices-every-day";

/// Who may open an account in `multi` mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invitations {
    /// These addresses (`EBC_SHELF_INVITED`).
    Listed(Vec<String>),
    /// Anybody: tests and demos only, refused outside development mode.
    AnybodyInDevelopment,
}

impl Mode {
    /// `own` or `multi`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Multi => "multi",
        }
    }
}

/// How long each kind of record is kept. The basis of each period, and which ones are only
/// our choice, are in the README (all **to confirm with counsel**).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retention {
    /// Identity after an account is closed (décret 2021-1362, art. 2: five years after the
    /// end of the contract).
    pub identity_days: i64,
    /// Connection data of content creation (same décret, art. 5: one year).
    pub connection_days: i64,
    /// Rights declarations after the file is erased (our choice: the limitation period,
    /// five years, Code civil art. 2224).
    pub declaration_days: i64,
    /// Notices, decisions, statements of reasons and complaints (our choice: the same
    /// five years).
    pub notice_days: i64,
    /// Pseudonymised client networks of downloads (security log; the CNIL recommends six
    /// months to one year).
    pub security_log_days: i64,
    /// Delivery records without any client data (our choice: the same five years).
    pub delivery_days: i64,
    /// A book whose gifts were all cancelled keeps its file this many days (our choice).
    pub idle_file_days: i64,
    /// Recipients' names on the shelf's gift list after the gift was made (our choice).
    pub recipient_days: i64,
    /// An account without a sign-in for this long, and without a usable gift, is closed
    /// after a warning (our choice). Without it "the end of the contract" never comes and
    /// identities would be kept for ever.
    pub inactive_account_days: i64,
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            identity_days: 1_826,
            connection_days: 365,
            declaration_days: 1_826,
            notice_days: 1_826,
            security_log_days: 180,
            delivery_days: 1_826,
            idle_file_days: 30,
            recipient_days: 365,
            inactive_account_days: 730,
        }
    }
}

/// The identities shown on the legal notice page (LCEN art. 1-1 since the SREN law of 21 May
/// 2024, formerly art. 6 III: publisher and host).
/// Unset values are shown as "to be completed".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegalInfo {
    /// Operator (natural person's name or company name).
    pub operator_name: Option<String>,
    /// Operator's postal address.
    pub operator_address: Option<String>,
    /// Company registration (RCS/SIREN), share capital, VAT number — free text.
    pub operator_registration: Option<String>,
    /// Director of publication.
    pub publication_director: Option<String>,
    /// The technical host's name.
    pub host_name: Option<String>,
    /// The technical host's address.
    pub host_address: Option<String>,
    /// The technical host's telephone number.
    pub host_phone: Option<String>,
}

/// The shelf's configuration. `Debug` shows neither secrets nor the SMTP URL.
#[derive(Clone)]
pub struct Config {
    /// `EBC_SHELF_DEV_MODE`: development. Plain `http` and short secrets are accepted.
    pub dev_mode: bool,
    /// `EBC_SHELF_BIND`: listen address.
    pub bind: String,
    /// `EBC_SHELF_PUBLIC_URL`: `http(s)://host[:port]`, no path. Download links and the
    /// §4.5 endpoint are on this host, which must be the shelf's `redirect_hosts` entry at
    /// the core.
    pub public_url: String,
    /// `EBC_SHELF_DATA_DIR`: `db.json` and `files/<sha256>`.
    pub data_dir: PathBuf,
    /// `EBC_SHELF_NAME`: the name shown on every page.
    pub name: String,
    /// `EBC_SHELF_MODE`: `own` (default) or `multi`.
    pub mode: Mode,
    /// `EBC_SHELF_OPERATOR_EMAIL`: the operator's account (moderation; in `own` mode the
    /// only account).
    pub operator_email: String,
    /// `EBC_SHELF_INVITED`: who may open an account in `multi` mode.
    pub invitations: Invitations,
    /// `EBC_SHELF_SECRET`: key of form tokens, decision links and pseudonyms.
    pub secret: String,
    /// `EBC_CORE_URL`: where the shelf connects to the core.
    pub core_url: String,
    /// `EBC_CORE_PUBLIC_URL`: the core as browsers reach it (designer link), and the host
    /// the shelf's requests are signed for; defaults to `core_url`.
    pub core_public_url: String,
    /// `EBC_SHELF_PARTNER_ID`: this shelf's `X-EBC-Partner` at the core.
    pub partner_id: String,
    /// `EBC_SHELF_PARTNER_SECRET`: the secret shared with the core.
    pub partner_secret: String,
    /// `EBC_SHELF_PARTNER_PREVIOUS_SECRET`: a second secret still accepted from the core
    /// during a rotation.
    pub partner_previous_secret: Option<String>,
    /// `EBC_SHELF_PARTNER_SIGNING_KEY`: an Ed25519 key (`ebc_ed_…`) to sign the shelf's
    /// requests with, when its public half is registered at the core.
    pub partner_signing_key: Option<String>,
    /// `EBC_SMTP_URL`: sign-in links, acknowledgements, statements of reasons.
    pub smtp_url: Option<String>,
    /// `EBC_SHELF_MAIL_FROM`: sender of every mail.
    pub mail_from: String,
    /// `EBC_SHELF_CONTACT_EMAIL`: single point of contact (DSA arts 11–12).
    pub contact_email: Option<String>,
    /// `EBC_SHELF_MAX_FILE_MB`: largest file accepted.
    pub max_file_bytes: u64,
    /// `EBC_SHELF_QUOTA_ACCOUNT_MB`: storage per account.
    pub account_quota_bytes: u64,
    /// `EBC_SHELF_QUOTA_TOTAL_MB`: storage of the whole shelf.
    pub total_quota_bytes: u64,
    /// `EBC_SHELF_LOGIN_TTL_MIN`: lifetime of a sign-in link, in seconds.
    pub login_ttl_secs: i64,
    /// `EBC_SHELF_SESSION_DAYS`: lifetime of a session, in seconds.
    pub session_ttl_secs: i64,
    /// `EBC_SHELF_LINK_TTL_SECS`: lifetime of a download link handed to the core.
    pub link_ttl_secs: i64,
    /// `EBC_SHELF_SUSPEND_AFTER_UPHELD`: upheld notices before an account is suspended.
    pub suspend_after_upheld: u32,
    /// `EBC_SHELF_SUSPEND_AFTER_FALSE_DECLARATIONS`: false declarations before suspension.
    pub suspend_after_false_declarations: u32,
    /// `EBC_SHELF_APPEAL_DAYS`: how long a decision can be contested. The file of a removed
    /// book is kept out of reach, and its cards suspended, until then. The DSA imposes six
    /// months on online platforms only (art. 20); for a plain host it is our choice.
    pub appeal_days: i64,
    /// `EBC_SHELF_REVIEW_FIRST_UPLOAD`: hold the first book of every account for review
    /// (`multi` mode; default yes).
    pub review_first_upload: bool,
    /// `EBC_SHELF_RETAIN_*`: retention periods.
    pub retention: Retention,
    /// `EBC_SHELF_LEGAL_*`: identities of the legal notice.
    pub legal: LegalInfo,
    /// `EBC_SHELF_RATE_LOGIN_PER_HOUR`: sign-in requests per client network.
    pub rate_login_per_hour: u32,
    /// `EBC_SHELF_RATE_LOGIN_ADDRESS_PER_HOUR`: sign-in links mailed to one address, asked
    /// from networks it never signed in from.
    pub rate_login_address_per_hour: u32,
    /// `EBC_SHELF_RATE_STRANGER_MAILS_PER_HOUR`: mails strangers can cause, all addresses
    /// together: sign-in links from unknown networks, and as many acknowledgements of
    /// notices.
    pub rate_stranger_mails_per_hour: u32,
    /// `EBC_SHELF_RATE_NOTICES_PER_HOUR`: notices per client network.
    pub rate_notices_per_hour: u32,
    /// `EBC_SHELF_RATE_UPLOADS_PER_HOUR`: uploads per account.
    pub rate_uploads_per_hour: u32,
    /// `EBC_SHELF_RATE_FAIL_PER_10MIN`: refused link requests or unknown download links
    /// per client network before `429`.
    pub rate_fail_per_10min: u32,
    /// `EBC_SHELF_MAX_GIFTS_PER_REQUEST`: cards made at once.
    pub max_gifts_per_request: u32,
    /// `EBC_SHELF_MAX_GIFTS_PER_DAY`: cards made by one account in 24 hours.
    pub max_gifts_per_day: u32,
    /// `EBC_SHELF_MAX_GIFTS_PER_BOOK`: gifts of one book that are not cancelled.
    pub max_gifts_per_book: u32,
    /// `EBC_SHELF_RATE_CARDS_PER_HOUR`: cards and codes asked from the core, per account.
    pub rate_cards_per_hour: u32,
    /// `EBC_SHELF_HEADER_TIMEOUT_SECS`.
    pub header_read_timeout_secs: u64,
    /// `EBC_SHELF_REQUEST_TIMEOUT_SECS`.
    pub request_timeout_secs: u64,
    /// `EBC_SHELF_BODY_IDLE_TIMEOUT_SECS`.
    pub body_idle_timeout_secs: u64,
    /// `EBC_SHELF_MAX_CONNECTIONS`.
    pub max_connections: u32,
    /// `EBC_SHELF_MAX_CONCURRENT_UPLOADS`: uploads processed at once (each holds the file
    /// in memory while it is checked).
    pub max_concurrent_uploads: u32,
    /// `EBC_SHELF_TRUST_PROXY`: identify clients by the last `X-Forwarded-For` entry.
    pub trust_proxy: bool,
    /// The header the proxy names the client in: `X-Forwarded-For`, or `Forwarded` with
    /// `EBC_SHELF_TRUST_PROXY=forwarded`.
    pub proxy_header: ProxyHeader,
    /// Time-out of calls to the core and to the SMTP server, in milliseconds.
    pub outbound_timeout_ms: u64,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("dev_mode", &self.dev_mode)
            .field("bind", &self.bind)
            .field("public_url", &self.public_url)
            .field("data_dir", &self.data_dir)
            .field("mode", &self.mode)
            .field("core_url", &self.core_url)
            .field("partner_id", &self.partner_id)
            .field("trust_proxy", &self.trust_proxy)
            .field("smtp", &self.smtp_url.as_ref().map(|_| "***"))
            .finish_non_exhaustive()
    }
}

/// A configuration problem.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{name}: {problem}")]
pub struct ConfigError {
    /// The variable.
    pub name: &'static str,
    /// What is wrong with it.
    pub problem: String,
}

/// The variables that can be read from a file (`…_FILE`).
const SECRET_VARIABLES: [&str; 5] = [
    "EBC_SHELF_SECRET",
    "EBC_SHELF_PARTNER_SECRET",
    "EBC_SHELF_PARTNER_PREVIOUS_SECRET",
    "EBC_SHELF_PARTNER_SIGNING_KEY",
    "EBC_SMTP_URL",
];

fn bad(name: &'static str, problem: impl Into<String>) -> ConfigError {
    ConfigError { name, problem: problem.into() }
}

impl Config {
    /// A configuration for tests and demos: development mode, loopback URLs, `multi` mode
    /// open to anybody, published secrets.
    #[must_use]
    pub fn for_tests() -> Self {
        Self {
            dev_mode: true,
            bind: "127.0.0.1:0".to_owned(),
            public_url: "http://127.0.0.1:8104".to_owned(),
            data_dir: PathBuf::from("./var-shelf"),
            name: "Étagère (test)".to_owned(),
            mode: Mode::Multi,
            operator_email: "moderation@etagere.test".to_owned(),
            invitations: Invitations::AnybodyInDevelopment,
            secret: "test-shelf-secret-0123456789".to_owned(),
            core_url: "http://127.0.0.1:8080".to_owned(),
            core_public_url: "http://127.0.0.1:8080".to_owned(),
            partner_id: "etagere".to_owned(),
            partner_secret: "dev-secret-etagere-0123456789".to_owned(),
            partner_previous_secret: None,
            partner_signing_key: None,
            smtp_url: None,
            mail_from: "etagere@localhost".to_owned(),
            contact_email: Some("contact@etagere.test".to_owned()),
            max_file_bytes: 50 << 20,
            account_quota_bytes: 200 << 20,
            total_quota_bytes: 5 << 30,
            login_ttl_secs: 15 * 60,
            session_ttl_secs: 7 * 86_400,
            link_ttl_secs: 300,
            suspend_after_upheld: 2,
            suspend_after_false_declarations: 1,
            appeal_days: 182,
            review_first_upload: false,
            retention: Retention::default(),
            legal: LegalInfo::default(),
            rate_login_per_hour: 5,
            rate_login_address_per_hour: 20,
            rate_stranger_mails_per_hour: 200,
            rate_notices_per_hour: 10,
            rate_uploads_per_hour: 30,
            rate_fail_per_10min: 30,
            max_gifts_per_request: 50,
            max_gifts_per_day: 200,
            max_gifts_per_book: 2_000,
            rate_cards_per_hour: 120,
            header_read_timeout_secs: 30,
            request_timeout_secs: 300,
            body_idle_timeout_secs: 30,
            max_connections: 1_024,
            max_concurrent_uploads: 4,
            trust_proxy: false,
            proxy_header: ProxyHeader::default(),
            outbound_timeout_ms: 15_000,
        }
    }

    /// Reads the environment (see the README for every variable). A secret can be given
    /// as a file: `EBC_SHELF_SECRET_FILE=/run/secrets/shelf` instead of `EBC_SHELF_SECRET`.
    ///
    /// # Errors
    /// [`ConfigError`] for a missing required value or an unusable one.
    pub fn from_env() -> Result<Self, ConfigError> {
        let mut from_files = std::collections::HashMap::new();
        for name in SECRET_VARIABLES {
            if let Ok(path) = std::env::var(format!("{name}_FILE")) {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| bad(name, format!("{name}_FILE cannot be read: {e}")))?;
                // An empty file would silently do without: with the shared secret, say, in
                // place of the signing key.
                if text.trim().is_empty() {
                    return Err(bad(name, format!("the file of {name}_FILE is empty")));
                }
                if std::env::var(name).is_ok_and(|value| !value.trim().is_empty()) {
                    return Err(bad(
                        name,
                        format!("{name} and {name}_FILE are both set: keep one"),
                    ));
                }
                from_files.insert(name, text);
            }
        }
        Self::from_lookup(|name| from_files.get(name).cloned().or_else(|| std::env::var(name).ok()))
    }

    /// Like [`Config::from_env`], reading variables through `get` (for tests).
    ///
    /// # Errors
    /// See [`Config::from_env`].
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let text = |name: &str| get(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let number = |name: &'static str, default: u64| -> Result<u64, ConfigError> {
            match text(name) {
                Some(value) => {
                    value.parse().map_err(|_| bad(name, format!("not a number: {value:?}")))
                }
                None => Ok(default),
            }
        };
        let days = |name: &'static str, default: i64| -> Result<i64, ConfigError> {
            let value = number(name, u64::try_from(default).unwrap_or(0))?;
            let value = i64::try_from(value).map_err(|_| bad(name, "too large"))?;
            if value < 1 {
                return Err(bad(name, "must be at least 1"));
            }
            Ok(value)
        };
        let small = |name: &'static str, default: u32| -> Result<u32, ConfigError> {
            u32::try_from(number(name, u64::from(default))?).map_err(|_| bad(name, "too large"))
        };
        let defaults = Self::for_tests();

        let flag = |name: &'static str, default: bool| -> Result<bool, ConfigError> {
            match text(name).as_deref() {
                None => Ok(default),
                Some("1" | "true") => Ok(true),
                Some("0" | "false") => Ok(false),
                Some(other) => Err(bad(name, format!("0 or 1, not {other:?}"))),
            }
        };
        let dev_mode = flag("EBC_SHELF_DEV_MODE", false)?;
        let bind = text("EBC_SHELF_BIND").unwrap_or_else(|| "127.0.0.1:8104".to_owned());
        let url = |name: &'static str, value: String| -> Result<String, ConfigError> {
            let value = value.trim_end_matches('/').to_owned();
            check_base_url(name, &value, dev_mode)?;
            Ok(value)
        };
        let public_url = match text("EBC_SHELF_PUBLIC_URL") {
            Some(value) => url("EBC_SHELF_PUBLIC_URL", value)?,
            None if dev_mode => "http://127.0.0.1:8104".to_owned(),
            None => {
                return Err(bad("EBC_SHELF_PUBLIC_URL", "required, e.g. https://etagere.example"));
            }
        };
        if dev_mode && !check_url(&public_url, true).is_ok_and(|u| ebc_partner::is_private_host(&u))
        {
            return Err(bad(
                "EBC_SHELF_DEV_MODE",
                "switches protections off: refused with a public EBC_SHELF_PUBLIC_URL",
            ));
        }

        let operator_email = text("EBC_SHELF_OPERATOR_EMAIL")
            .ok_or_else(|| bad("EBC_SHELF_OPERATOR_EMAIL", "required (the operator's account)"))?;
        let operator_email = normalise_email(&operator_email)
            .ok_or_else(|| bad("EBC_SHELF_OPERATOR_EMAIL", "not an e-mail address"))?;
        let mut invited = Vec::new();
        for entry in text("EBC_SHELF_INVITED").unwrap_or_default().split([',', ' ', ';', '\n']) {
            if entry.trim().is_empty() {
                continue;
            }
            invited.push(normalise_email(entry).ok_or_else(|| {
                bad("EBC_SHELF_INVITED", format!("not an e-mail address: {entry:?}"))
            })?);
        }
        let mode = match text("EBC_SHELF_MODE").as_deref() {
            None | Some("own") => Mode::Own,
            Some("multi") => Mode::Multi,
            Some(other) => {
                return Err(bad("EBC_SHELF_MODE", format!("own or multi, not {other:?}")));
            }
        };
        if mode == Mode::Multi {
            if text("EBC_SHELF_MULTI_ACKNOWLEDGE").as_deref() != Some(MULTI_ACKNOWLEDGEMENT) {
                return Err(bad(
                    "EBC_SHELF_MULTI_ACKNOWLEDGE",
                    format!(
                        "multi mode makes you the host of other people's files; read \
                         \"Several rights holders\" in the README, then set \
                         {MULTI_ACKNOWLEDGEMENT}"
                    ),
                ));
            }
            if invited.is_empty() {
                return Err(bad(
                    "EBC_SHELF_INVITED",
                    "multi mode is by invitation: list the e-mail addresses that may open an account",
                ));
            }
        }

        let policy = if dev_mode { SecretPolicy::Development } else { SecretPolicy::Production };
        let checked = |name: &'static str, value: String| -> Result<String, ConfigError> {
            Secret::parse(&value, policy).map_err(|e| bad(name, e.to_string()))?;
            Ok(value)
        };
        let secret = match text("EBC_SHELF_SECRET") {
            Some(secret) => checked("EBC_SHELF_SECRET", secret)?,
            // Generated by the binary in the data directory in development.
            None if dev_mode => String::new(),
            None => {
                return Err(bad("EBC_SHELF_SECRET", "required: generate one, `ebc-shelf genkey`"));
            }
        };
        let core_url = match text("EBC_CORE_URL") {
            Some(value) => value.trim_end_matches('/').to_owned(),
            None if dev_mode => "http://127.0.0.1:8080".to_owned(),
            None => return Err(bad("EBC_CORE_URL", "required, e.g. https://ebk.example")),
        };
        // The core on the same machine may be reached without TLS; anywhere else its
        // answers, which carry gift codes, need it.
        let local_or_tls = is_loopback(&core_url) || core_url.starts_with("https://");
        check_base_url("EBC_CORE_URL", &core_url, dev_mode || local_or_tls)?;
        let core_public_url = match text("EBC_CORE_PUBLIC_URL") {
            Some(value) => url("EBC_CORE_PUBLIC_URL", value)?,
            None => url("EBC_CORE_PUBLIC_URL", core_url.clone())?,
        };
        let partner_id = text("EBC_SHELF_PARTNER_ID").unwrap_or_else(|| "etagere".to_owned());
        if !is_token(&partner_id) {
            return Err(bad("EBC_SHELF_PARTNER_ID", "letters, digits, '-' and '_' only"));
        }
        let partner_secret = text("EBC_SHELF_PARTNER_SECRET").ok_or_else(|| {
            bad("EBC_SHELF_PARTNER_SECRET", "required (shared with the core's EBC_PARTNERS)")
        })?;
        let partner_secret = checked("EBC_SHELF_PARTNER_SECRET", partner_secret)?;
        if !dev_mode && partner_secret == secret {
            return Err(bad("EBC_SHELF_PARTNER_SECRET", "must differ from EBC_SHELF_SECRET"));
        }
        let partner_previous_secret = text("EBC_SHELF_PARTNER_PREVIOUS_SECRET")
            .map(|v| checked("EBC_SHELF_PARTNER_PREVIOUS_SECRET", v))
            .transpose()?;
        let partner_signing_key = text("EBC_SHELF_PARTNER_SIGNING_KEY");
        if let Some(key) = &partner_signing_key {
            SigningKey::parse(key)
                .and_then(|key| key.check(policy))
                .map_err(|e| bad("EBC_SHELF_PARTNER_SIGNING_KEY", e.to_string()))?;
        }
        let mb = |name: &'static str, default: u64| -> Result<u64, ConfigError> {
            let value = number(name, default)?;
            if value == 0 {
                return Err(bad(name, "must be at least 1"));
            }
            value.checked_mul(1 << 20).ok_or_else(|| bad(name, "too large"))
        };
        let contact_email = match text("EBC_SHELF_CONTACT_EMAIL") {
            Some(value) => Some(
                normalise_email(&value)
                    .ok_or_else(|| bad("EBC_SHELF_CONTACT_EMAIL", "not an e-mail address"))?,
            ),
            None => None,
        };
        let r = Retention::default();
        let retention = Retention {
            identity_days: days("EBC_SHELF_RETAIN_IDENTITY_DAYS", r.identity_days)?,
            connection_days: days("EBC_SHELF_RETAIN_CONNECTION_DAYS", r.connection_days)?,
            declaration_days: days("EBC_SHELF_RETAIN_DECLARATION_DAYS", r.declaration_days)?,
            notice_days: days("EBC_SHELF_RETAIN_NOTICE_DAYS", r.notice_days)?,
            security_log_days: days("EBC_SHELF_RETAIN_SECURITY_LOG_DAYS", r.security_log_days)?,
            delivery_days: days("EBC_SHELF_RETAIN_DELIVERY_DAYS", r.delivery_days)?,
            idle_file_days: days("EBC_SHELF_IDLE_FILE_DAYS", r.idle_file_days)?,
            recipient_days: days("EBC_SHELF_RETAIN_RECIPIENT_DAYS", r.recipient_days)?,
            inactive_account_days: days(
                "EBC_SHELF_INACTIVE_ACCOUNT_DAYS",
                r.inactive_account_days,
            )?,
        };
        let legal = LegalInfo {
            operator_name: text("EBC_SHELF_LEGAL_OPERATOR_NAME"),
            operator_address: text("EBC_SHELF_LEGAL_OPERATOR_ADDRESS"),
            operator_registration: text("EBC_SHELF_LEGAL_OPERATOR_REGISTRATION"),
            publication_director: text("EBC_SHELF_LEGAL_PUBLICATION_DIRECTOR"),
            host_name: text("EBC_SHELF_LEGAL_HOST_NAME"),
            host_address: text("EBC_SHELF_LEGAL_HOST_ADDRESS"),
            host_phone: text("EBC_SHELF_LEGAL_HOST_PHONE"),
        };
        let suspend_after_upheld = small("EBC_SHELF_SUSPEND_AFTER_UPHELD", 2)?;
        let suspend_after_false_declarations =
            small("EBC_SHELF_SUSPEND_AFTER_FALSE_DECLARATIONS", 1)?;
        if suspend_after_upheld == 0 || suspend_after_false_declarations == 0 {
            return Err(bad("EBC_SHELF_SUSPEND_AFTER_*", "must be at least 1"));
        }
        let forwarded = text("EBC_SHELF_TRUST_PROXY").as_deref() == Some("forwarded");
        let config = Self {
            dev_mode,
            bind,
            public_url,
            data_dir: PathBuf::from(
                text("EBC_SHELF_DATA_DIR").unwrap_or_else(|| "./var-shelf".to_owned()),
            ),
            name: text("EBC_SHELF_NAME").unwrap_or_else(|| "Étagère eBook Cadeau".to_owned()),
            mode,
            operator_email,
            invitations: Invitations::Listed(invited),
            secret,
            core_url,
            core_public_url,
            partner_id,
            partner_secret,
            partner_previous_secret,
            partner_signing_key,
            smtp_url: text("EBC_SMTP_URL"),
            mail_from: text("EBC_SHELF_MAIL_FROM")
                .unwrap_or_else(|| "etagere@localhost".to_owned()),
            contact_email,
            max_file_bytes: mb("EBC_SHELF_MAX_FILE_MB", 50)?,
            account_quota_bytes: mb("EBC_SHELF_QUOTA_ACCOUNT_MB", 200)?,
            total_quota_bytes: mb("EBC_SHELF_QUOTA_TOTAL_MB", 5_120)?,
            login_ttl_secs: days("EBC_SHELF_LOGIN_TTL_MIN", 15)? * 60,
            session_ttl_secs: days("EBC_SHELF_SESSION_DAYS", 7)? * 86_400,
            link_ttl_secs: days("EBC_SHELF_LINK_TTL_SECS", 300)?,
            suspend_after_upheld,
            suspend_after_false_declarations,
            appeal_days: days("EBC_SHELF_APPEAL_DAYS", 182)?,
            review_first_upload: flag("EBC_SHELF_REVIEW_FIRST_UPLOAD", true)?,
            retention,
            legal,
            rate_login_per_hour: small(
                "EBC_SHELF_RATE_LOGIN_PER_HOUR",
                defaults.rate_login_per_hour,
            )?,
            rate_login_address_per_hour: small(
                "EBC_SHELF_RATE_LOGIN_ADDRESS_PER_HOUR",
                defaults.rate_login_address_per_hour,
            )?,
            rate_stranger_mails_per_hour: small(
                "EBC_SHELF_RATE_STRANGER_MAILS_PER_HOUR",
                defaults.rate_stranger_mails_per_hour,
            )?,
            rate_notices_per_hour: small(
                "EBC_SHELF_RATE_NOTICES_PER_HOUR",
                defaults.rate_notices_per_hour,
            )?,
            rate_uploads_per_hour: small(
                "EBC_SHELF_RATE_UPLOADS_PER_HOUR",
                defaults.rate_uploads_per_hour,
            )?,
            rate_fail_per_10min: small(
                "EBC_SHELF_RATE_FAIL_PER_10MIN",
                defaults.rate_fail_per_10min,
            )?,
            max_gifts_per_request: small("EBC_SHELF_MAX_GIFTS_PER_REQUEST", 50)?.clamp(1, 500),
            max_gifts_per_day: small("EBC_SHELF_MAX_GIFTS_PER_DAY", defaults.max_gifts_per_day)?,
            max_gifts_per_book: small("EBC_SHELF_MAX_GIFTS_PER_BOOK", defaults.max_gifts_per_book)?,
            rate_cards_per_hour: small(
                "EBC_SHELF_RATE_CARDS_PER_HOUR",
                defaults.rate_cards_per_hour,
            )?,
            header_read_timeout_secs: number("EBC_SHELF_HEADER_TIMEOUT_SECS", 30)?,
            request_timeout_secs: number("EBC_SHELF_REQUEST_TIMEOUT_SECS", 300)?,
            body_idle_timeout_secs: number("EBC_SHELF_BODY_IDLE_TIMEOUT_SECS", 30)?,
            max_connections: small("EBC_SHELF_MAX_CONNECTIONS", 1_024)?,
            max_concurrent_uploads: small("EBC_SHELF_MAX_CONCURRENT_UPLOADS", 4)?.max(1),
            trust_proxy: forwarded || flag("EBC_SHELF_TRUST_PROXY", false)?,
            proxy_header: if forwarded {
                ProxyHeader::Forwarded
            } else {
                ProxyHeader::XForwardedFor
            },
            outbound_timeout_ms: 15_000,
        };
        if config.link_ttl_secs > 3_600 {
            return Err(bad("EBC_SHELF_LINK_TTL_SECS", "at most 3600 (links must be short-lived)"));
        }
        Ok(config)
    }

    /// Whether the public URL is `https` (the session cookie is then `Secure` and
    /// `__Host-` prefixed).
    #[must_use]
    pub fn is_https(&self) -> bool {
        self.public_url.starts_with("https://")
    }

    /// `host[:port]` of the public URL: the entry to list in the core's `redirect_hosts`.
    #[must_use]
    pub fn public_host(&self) -> &str {
        self.public_url.split_once("://").map_or(self.public_url.as_str(), |(_, host)| host)
    }

    /// Whether the public URL points to this machine.
    #[must_use]
    pub fn is_loopback(&self) -> bool {
        is_loopback(&self.public_url)
    }

    fn secret_policy(&self) -> SecretPolicy {
        if self.dev_mode { SecretPolicy::Development } else { SecretPolicy::Production }
    }

    /// The secrets accepted from the core.
    pub(crate) fn keyring(&self) -> Result<Keyring, ConfigError> {
        let policy = self.secret_policy();
        let current = Secret::parse(&self.partner_secret, policy)
            .map_err(|e| bad("EBC_SHELF_PARTNER_SECRET", e.to_string()))?;
        let previous = self
            .partner_previous_secret
            .as_deref()
            .map(|text| Secret::parse(text, policy))
            .transpose()
            .map_err(|e| bad("EBC_SHELF_PARTNER_PREVIOUS_SECRET", e.to_string()))?;
        Ok(Keyring::with_previous(current, previous))
    }

    /// What the shelf's requests to the core are signed with.
    pub(crate) fn signer(&self) -> Result<Signer, ConfigError> {
        match &self.partner_signing_key {
            Some(key) => SigningKey::parse(key)
                .map(Signer::Ed25519)
                .map_err(|e| bad("EBC_SHELF_PARTNER_SIGNING_KEY", e.to_string())),
            None => Ok(Signer::Shared(self.keyring()?.current().clone())),
        }
    }

    /// Checks what [`Config::from_lookup`] checks, for a configuration built by hand.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        Secret::parse(&self.secret, self.secret_policy())
            .map_err(|e| bad("EBC_SHELF_SECRET", e.to_string()))?;
        self.keyring()?;
        self.signer()?;
        if self.invitations == Invitations::AnybodyInDevelopment && !self.dev_mode {
            return Err(bad("EBC_SHELF_INVITED", "an invitation list is required"));
        }
        Ok(())
    }

    /// The §4.5 endpoint as the core must call it (`delivery.url` of every gift).
    #[must_use]
    pub fn link_endpoint(&self) -> String {
        format!("{}/api/ebc/link", self.public_url)
    }
}

/// `scheme://host[:port]`; `https` unless `plain_http` (development, or a loopback core).
fn check_base_url(name: &'static str, url: &str, plain_http: bool) -> Result<(), ConfigError> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| bad(name, "must start with https://"))?;
    let rest = rest.trim_end_matches('/');
    if rest.is_empty()
        || rest.contains(['/', '?', '#', '@', ' '])
        || rest.chars().any(char::is_control)
    {
        return Err(bad(name, "scheme and host[:port] only, no path"));
    }
    check_url(url, plain_http).map_err(|e| {
        bad(name, format!("{e} (EBC_SHELF_DEV_MODE=1 allows plain http on a private host)"))
    })?;
    Ok(())
}

fn is_loopback(url: &str) -> bool {
    let host = url.split_once("://").map_or(url, |(_, h)| h);
    let host = host
        .rsplit_once(':')
        .map_or(host, |(h, port)| if port.bytes().all(|b| b.is_ascii_digit()) { h } else { host });
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An e-mail address in canonical form (trimmed, lower case), or `None` when it is not a
/// plain `local@domain` address that can safely go into a mail header.
#[must_use]
pub fn normalise_email(text: &str) -> Option<String> {
    let text = text.trim().to_lowercase();
    let (local, domain) = text.split_once('@')?;
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '\''))
    };
    let ok = text.len() <= 254
        && plain(local)
        && plain(domain)
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !text.contains("..");
    ok.then_some(text)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> =
            pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        move |name| map.get(name).cloned()
    }

    const BASE: [(&str, &str); 3] = [
        ("EBC_SHELF_DEV_MODE", "1"),
        ("EBC_SHELF_OPERATOR_EMAIL", " Autrice@Exemple.FR "),
        ("EBC_SHELF_PARTNER_SECRET", "dev-secret-etagere-0123456789"),
    ];

    #[test]
    fn development_defaults_are_a_loopback_single_author_shelf() {
        let config = Config::from_lookup(lookup(&BASE)).unwrap();
        assert_eq!(config.mode, Mode::Own);
        assert_eq!(config.operator_email, "autrice@exemple.fr");
        assert_eq!(config.public_host(), "127.0.0.1:8104");
        assert_eq!(config.link_endpoint(), "http://127.0.0.1:8104/api/ebc/link");
        assert!(config.secret.is_empty(), "generated by the binary in development");
        assert_eq!(config.max_file_bytes, 50 << 20);
        assert_eq!(config.retention, Retention::default());
        assert!(!config.is_https() && config.dev_mode);
    }

    /// Computed: a key written here would be a published one.
    fn key(name: &str) -> &'static str {
        let digest = ebc_partner::hmac_sha256(b"shelf configuration tests", name.as_bytes());
        ebc_partner::hex(&digest).leak()
    }

    fn production(changes: &[(&'static str, &'static str)]) -> Result<Config, ConfigError> {
        let mut pairs = vec![
            ("EBC_SHELF_PUBLIC_URL", "https://etagere.example"),
            ("EBC_SHELF_OPERATOR_EMAIL", "a@exemple.fr"),
            ("EBC_SHELF_SECRET", key("a")),
            ("EBC_SHELF_PARTNER_SECRET", key("b")),
            ("EBC_CORE_URL", "https://ebk.example"),
        ];
        for change in changes {
            pairs.retain(|(name, _)| *name != change.0);
            pairs.push(*change);
        }
        Config::from_lookup(lookup(&pairs))
    }

    #[test]
    fn a_real_shelf_needs_https_and_random_secrets_wherever_it_runs() {
        let config = production(&[]).unwrap();
        assert!(config.is_https() && !config.dev_mode && config.mode == Mode::Own);
        assert_eq!(config.public_host(), "etagere.example");
        assert!(config.check().is_ok());
        // The core on the same machine is reached without TLS, signed for its public host.
        let local = [
            ("EBC_CORE_URL", "http://127.0.0.1:8080"),
            ("EBC_CORE_PUBLIC_URL", "https://ebk.example"),
        ];
        assert!(production(&local).is_ok());
        for (name, value) in [
            ("EBC_SHELF_PUBLIC_URL", ""),
            ("EBC_SHELF_PUBLIC_URL", "http://etagere.example"),
            ("EBC_SHELF_PUBLIC_URL", "http://127.0.0.1:8104"),
            ("EBC_CORE_URL", ""),
            ("EBC_CORE_URL", "http://ebk.example"),
            ("EBC_CORE_PUBLIC_URL", "http://ebk.example"),
            ("EBC_SHELF_SECRET", ""),
            ("EBC_SHELF_SECRET", "short"),
            ("EBC_SHELF_SECRET", "a-long-enough-secret-value"),
            ("EBC_SHELF_PARTNER_SECRET", key("a")),
            ("EBC_SHELF_PARTNER_SECRET", "dev-secret-etagere-0123456789"),
            ("EBC_SHELF_PARTNER_PREVIOUS_SECRET", "aaaaaaaaaaaaaaaa"),
            ("EBC_SHELF_PARTNER_SIGNING_KEY", "ebc_ed_1"),
        ] {
            assert_eq!(production(&[(name, value)]).unwrap_err().name, name, "{name}={value}");
        }
        assert_eq!(
            production(&[("EBC_SHELF_DEV_MODE", "1")]).unwrap_err().name,
            "EBC_SHELF_DEV_MODE",
            "no development mode on a public address"
        );
        let mut by_hand = Config::for_tests();
        by_hand.dev_mode = false;
        assert!(by_hand.check().is_err(), "published secrets only in development");
    }

    #[test]
    fn multi_mode_needs_an_acknowledgement_and_an_invitation_list() {
        let multi = ("EBC_SHELF_MODE", "multi");
        let accepted = ("EBC_SHELF_MULTI_ACKNOWLEDGE", MULTI_ACKNOWLEDGEMENT);
        let invited = ("EBC_SHELF_INVITED", "A@exemple.fr, b@exemple.fr");
        let refused = |changes: &[_]| production(changes).unwrap_err().name;
        assert_eq!(refused(&[multi]), "EBC_SHELF_MULTI_ACKNOWLEDGE");
        assert_eq!(refused(&[multi, ("EBC_SHELF_MULTI_ACKNOWLEDGE", "yes"), invited]), accepted.0);
        assert_eq!(refused(&[multi, accepted]), "EBC_SHELF_INVITED");
        assert_eq!(refused(&[multi, accepted, ("EBC_SHELF_INVITED", "a")]), "EBC_SHELF_INVITED");
        let config = production(&[multi, accepted, invited]).unwrap();
        assert!(config.review_first_upload);
        assert_eq!(
            config.invitations,
            Invitations::Listed(vec!["a@exemple.fr".to_owned(), "b@exemple.fr".to_owned()])
        );
    }

    #[test]
    fn debug_output_shows_no_secret() {
        let mut config = production(&[]).unwrap();
        config.smtp_url = Some("smtps://user:smtp-password@mail.example".to_owned());
        let shown = format!("{config:?}");
        for secret in [key("a"), key("b"), "smtp-password"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }

    #[test]
    fn bad_values_are_named() {
        let cases: [(&str, &str, &str); 10] = [
            ("EBC_SHELF_TRUST_PROXY", "yes", "EBC_SHELF_TRUST_PROXY"),
            ("EBC_SHELF_MODE", "shared", "EBC_SHELF_MODE"),
            ("EBC_SHELF_PUBLIC_URL", "https://x.example/path", "EBC_SHELF_PUBLIC_URL"),
            ("EBC_SHELF_PUBLIC_URL", "ftp://x.example", "EBC_SHELF_PUBLIC_URL"),
            ("EBC_CORE_URL", "x.example", "EBC_CORE_URL"),
            ("EBC_SHELF_MAX_FILE_MB", "0", "EBC_SHELF_MAX_FILE_MB"),
            ("EBC_SHELF_MAX_FILE_MB", "lots", "EBC_SHELF_MAX_FILE_MB"),
            ("EBC_SHELF_RETAIN_IDENTITY_DAYS", "0", "EBC_SHELF_RETAIN_IDENTITY_DAYS"),
            ("EBC_SHELF_LINK_TTL_SECS", "86400", "EBC_SHELF_LINK_TTL_SECS"),
            ("EBC_SHELF_PARTNER_ID", "a b", "EBC_SHELF_PARTNER_ID"),
        ];
        for (name, value, expected) in cases {
            let mut pairs = BASE.to_vec();
            pairs.push((name, value));
            let error = Config::from_lookup(lookup(&pairs)).unwrap_err();
            assert_eq!(error.name, expected, "{name}={value}");
        }
        let no_operator = lookup(&[
            ("EBC_SHELF_DEV_MODE", "1"),
            ("EBC_SHELF_PARTNER_SECRET", "dev-secret-etagere-0123456789"),
        ]);
        assert_eq!(Config::from_lookup(no_operator).unwrap_err().name, "EBC_SHELF_OPERATOR_EMAIL");
    }

    #[test]
    fn e_mail_addresses_are_plain() {
        assert_eq!(normalise_email(" A.B+c@Exemple.fr ").as_deref(), Some("a.b+c@exemple.fr"));
        for bad in [
            "",
            "a",
            "a@b",
            "@b.fr",
            "a@.fr",
            "a@b.fr.",
            "a b@c.fr",
            "a@b.fr\r\nBcc: x@y.fr",
            "\"a\"@b.fr",
            "a@b@c.fr",
            "a..b@c.fr",
            "<a@b.fr>",
        ] {
            assert_eq!(normalise_email(bad), None, "{bad:?}");
        }
    }
}
