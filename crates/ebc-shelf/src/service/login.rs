//! Sign-in by e-mail link, sessions, form tokens, identification.

use ebc_model::Locale;
use ebc_partner::sha256_hex;

use super::{Connection, Internal, internal};
use crate::config::{Invitations, Mode, normalise_email};
use crate::mail::OutgoingMail;
use crate::state::{AppState, WriteError};
use crate::store::{Account, AccountStatus, Identity, LoginToken, Session};
use crate::text::{S, sf};

/// Networks remembered per account.
const KNOWN_NETWORKS: usize = 5;

/// What happened to a sign-in request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LoginRequest {
    /// A link was sent (or the address may not sign in, or has had enough links: the
    /// answer is the same).
    Sent,
    /// `own` mode, another address.
    Closed,
    /// Not an address.
    Invalid,
    /// The mail could not be sent.
    MailFailed,
    /// Rate limit of the client network: seconds to wait.
    TooMany(i64),
    /// Storage or randomness failed.
    Internal,
}

/// Whether somebody may still sign in to this account.
fn is_open(account: &Account) -> bool {
    matches!(account.status, AccountStatus::Active | AccountStatus::Suspended { .. })
}

impl AppState {
    /// Whether `email` may open an account here.
    fn is_invited(&self, email: &str) -> bool {
        email == self.config.operator_email
            || (self.config.mode == Mode::Multi
                && match &self.config.invitations {
                    Invitations::Listed(list) => list.iter().any(|a| a == email),
                    Invitations::AnybodyInDevelopment => true,
                })
    }

    /// Counts one mail of a `kind` that a stranger causes to `address`; `false` when
    /// `per_address` per `window` seconds, or the hourly total of the kind, is spent. Nobody
    /// can use the shelf to flood somebody's mailbox, or spoil the reputation of its mail
    /// domain; and a flood of notices does not stop sign-in.
    pub(crate) fn may_mail_stranger(
        &self,
        kind: &str,
        address: &str,
        per_address: u32,
        window: i64,
    ) -> bool {
        let now = self.now();
        let total = self.config.rate_stranger_mails_per_hour;
        self.counters.hit(&format!("mail-{kind}:{address}"), per_address, window, now).is_ok()
            && self.counters.hit(&format!("mails-{kind}"), total, 3_600, now).is_ok()
    }

    /// Sends a sign-in link to `email_raw`. Answers [`LoginRequest::Sent`] whether or not
    /// the address has or may have an account, so the page tells nobody which addresses
    /// exist (`own` mode excepted, where there is one account and its address is public).
    ///
    /// Limits: per client network; per address, for networks the account never signed in
    /// from. The second one stays silent, and does not apply to the holder's usual
    /// networks: spending it does not lock them out.
    pub(crate) async fn request_login(
        &self,
        email_raw: &str,
        locale: Locale,
        client: &str,
    ) -> LoginRequest {
        let Some(email) = normalise_email(email_raw) else {
            return LoginRequest::Invalid;
        };
        let now = self.now();
        let limit = self.config.rate_login_per_hour;
        if let Err(wait) = self.counters.hit(&format!("login-net:{client}"), limit, 3_600, now) {
            return LoginRequest::TooMany(wait);
        }
        if self.config.mode == Mode::Own && email != self.config.operator_email {
            return LoginRequest::Closed;
        }
        let account = self.read(|db| db.accounts.iter().find(|a| a.email == email).cloned());
        let allowed = account.as_ref().map_or_else(|| self.is_invited(&email), is_open);
        if !allowed {
            // Not invited, closed or banned. A closed or banned account cannot come back
            // under the same address; a decision is contested with the link in its mail.
            return LoginRequest::Sent;
        }
        let pseudonym = self.pseudonym(client);
        let known = account.is_some_and(|a| a.known_networks.contains(&pseudonym));
        let per_address = self.config.rate_login_address_per_hour;
        if !known && !self.may_mail_stranger("login", &email, per_address, 3_600) {
            tracing::warn!("too many sign-in links asked from unknown networks; none sent");
            return LoginRequest::Sent;
        }
        let Ok(token) = self.random_hex(32) else {
            return LoginRequest::Internal;
        };
        let record = LoginToken {
            token_hash: sha256_hex(token.as_bytes()),
            email: email.clone(),
            locale: locale.code().to_owned(),
            expires_at: now + self.config.login_ttl_secs,
        };
        let stored = self.write(|db| {
            db.login_tokens.retain(|t| t.expires_at > now);
            db.login_tokens.push(record);
            Ok::<(), ()>(())
        });
        if stored.is_err() {
            return LoginRequest::Internal;
        }
        let minutes = (self.config.login_ttl_secs / 60).to_string();
        let shelf = self.config.name.as_str();
        let link = format!("{}/connexion/{token}", self.config.public_url);
        let mail = OutgoingMail {
            to: email,
            subject: sf(locale, S::MailLoginSubject, &[("shelf", shelf)]),
            text: sf(
                locale,
                S::MailLoginBody,
                &[("shelf", shelf), ("minutes", &minutes), ("link", &link)],
            ),
        };
        // Sent directly, never through the outbox: the link is a secret, and is not stored.
        match self.mailer.send(mail, now).await {
            Ok(()) => LoginRequest::Sent,
            Err(error) => {
                tracing::warn!(%error, "sign-in mail not sent");
                LoginRequest::MailFailed
            }
        }
    }

    /// The pending sign-in link behind `token`, if it is still valid.
    pub(crate) fn login_token(&self, token: &str) -> Option<LoginToken> {
        let hash = sha256_hex(token.as_bytes());
        let now = self.now();
        self.read(|db| {
            db.login_tokens.iter().find(|t| t.token_hash == hash && t.expires_at > now).cloned()
        })
    }

    /// Uses a sign-in link (once): creates the account on first use, opens a session, ends
    /// the other links of the address. Returns the session cookie value.
    pub(crate) fn consume_login(
        &self,
        token: &str,
        client: &str,
    ) -> Result<Option<String>, Internal> {
        let hash = sha256_hex(token.as_bytes());
        let now = self.now();
        let session = self.random_hex(32).map_err(internal)?;
        let account_id = self.new_id("a_").map_err(internal)?;
        let session_hash = sha256_hex(session.as_bytes());
        let ttl = self.config.session_ttl_secs;
        let network = self.pseudonym(client);
        let result = self.write(|db| {
            let login = db
                .login_tokens
                .iter()
                .find(|t| t.token_hash == hash && t.expires_at > now)
                .cloned()
                .ok_or(())?;
            db.login_tokens.retain(|t| t.email != login.email);
            if !db.accounts.iter().any(|a| a.email == login.email) {
                if !self.is_invited(&login.email) {
                    return Err(());
                }
                db.accounts.push(Account {
                    id: account_id,
                    email: login.email.clone(),
                    created_at: now,
                    verified_at: now,
                    locale: login.locale.clone(),
                    identity: None,
                    status: AccountStatus::Active,
                    upheld_notices: 0,
                    false_declarations: 0,
                    erased_at: None,
                    last_seen_at: now,
                    inactivity_warned_at: None,
                    isbn_prefixes: Vec::new(),
                    known_networks: Vec::new(),
                    accepted_at: None,
                });
            }
            let account = db.accounts.iter_mut().find(|a| a.email == login.email).ok_or(())?;
            if !is_open(account)
                || (self.config.mode == Mode::Own && login.email != self.config.operator_email)
            {
                return Err(());
            }
            account.last_seen_at = now;
            account.inactivity_warned_at = None;
            account.known_networks.retain(|n| *n != network);
            account.known_networks.insert(0, network);
            account.known_networks.truncate(KNOWN_NETWORKS);
            let id = account.id.clone();
            db.sessions.retain(|s| s.expires_at > now);
            db.sessions.push(Session {
                token_hash: session_hash,
                account_id: id,
                expires_at: now + ttl,
            });
            Ok(())
        });
        match result {
            Ok(()) => Ok(Some(session)),
            Err(WriteError::Refused(())) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The account of a session cookie value.
    pub(crate) fn session_account(&self, session: &str) -> Option<Account> {
        let hash = sha256_hex(session.as_bytes());
        let now = self.now();
        self.read(|db| {
            let session =
                db.sessions.iter().find(|s| s.token_hash == hash && s.expires_at > now)?;
            db.account(&session.account_id).cloned()
        })
    }

    /// Ends a session.
    pub(crate) fn sign_out(&self, session: &str) {
        let hash = sha256_hex(session.as_bytes());
        let _ = self.write(|db| {
            db.sessions.retain(|s| s.token_hash != hash);
            Ok::<(), ()>(())
        });
    }

    /// The form token of a session (`csrf` field of every signed-in form).
    pub(crate) fn csrf_token(&self, session: &str) -> String {
        self.keyed("csrf", session)
    }

    /// The form token of a browser that is not signed in (sign-in forms), bound to its
    /// `ebc_visit` cookie.
    pub(crate) fn visit_token(&self, visit: &str) -> String {
        self.keyed("visit", visit)
    }

    /// Records the identification data.
    pub(crate) fn save_identity(
        &self,
        account_id: &str,
        identity: Identity,
        connection: &Connection,
    ) -> Result<(), Internal> {
        let event = connection.event(self.now(), account_id, account_id, "identity");
        self.write(|db| {
            let account = db.account_mut(account_id).ok_or(())?;
            account.identity = Some(identity);
            db.content_log.push(event);
            Ok::<(), ()>(())
        })
        .map_err(Into::into)
    }
}
