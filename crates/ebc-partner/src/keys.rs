//! Keys: shared secrets and the keys derived from them, Ed25519 key pairs, key ids,
//! rotation, and what a usable secret looks like.

use ring::signature::{Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use serde::Deserialize;

use crate::bytes::{hex, hmac_sha256, sha256_hex, unhex};

/// What a signature is for. Every purpose has its own key ([`Secret::derive`]) and its own
/// first line in the signed string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Purpose {
    /// A request of the partner to the core's API (`docs/api.md` §4.1).
    PartnerRequest,
    /// The recipient's browser sent to the store's activation page (§4.3). The recipient
    /// sees this signature: it must open nothing else.
    Redirect,
    /// The core asking the partner for a download link (§4.5).
    LinkRequest,
    /// The core asking the store for a licence file (§4.5).
    LicenceRequest,
    /// An event of the core (§4.4).
    Webhook,
}

impl Purpose {
    /// The label used in key derivation and in the signed string.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PartnerRequest => "partner-request",
            Self::Redirect => "redirect",
            Self::LinkRequest => "link-request",
            Self::LicenceRequest => "licence-request",
            Self::Webhook => "webhook",
        }
    }
}

/// Why a key is refused. No variant carries the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum KeyError {
    /// Shorter than 32 random bytes would be.
    #[error("the secret is too short: use `ebc-server genkey` (or `openssl rand -hex 32`)")]
    TooShort,
    /// Longer than 256 characters, or with spaces, control or non-ASCII characters.
    #[error("the secret must be 1 to 256 printable ASCII characters without spaces")]
    BadCharacters,
    /// Too regular to be random: repeated pattern, few distinct characters.
    #[error("the secret is not random: use `ebc-server genkey` (or `openssl rand -hex 32`)")]
    NotRandom,
    /// A secret published in the project's repository.
    #[error("this secret is published in the eBook Cadeau repository: generate a new one")]
    Published,
    /// Not `ebc_pk_` followed by 64 hexadecimal digits.
    #[error("an Ed25519 public key is `ebc_pk_` followed by 64 hexadecimal digits")]
    BadPublicKey,
    /// Not `ebc_ed_` followed by 64 hexadecimal digits.
    #[error("an Ed25519 private key is `ebc_ed_` followed by 64 hexadecimal digits")]
    BadSigningKey,
}

/// How strict [`Secret::parse`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretPolicy {
    /// Only secrets that look like at least 32 random bytes; published ones refused.
    Production,
    /// Anything of 16 characters or more. Only for an explicit development mode.
    Development,
}

/// Prefix of generated shared secrets; it makes a leaked one easy to recognise and scan
/// for. It is part of the secret.
const SECRET_PREFIX: &str = "ebc_sk_";
const PUBLIC_PREFIX: &str = "ebc_pk_";
const SIGNING_PREFIX: &str = "ebc_ed_";

/// A secret shared by a partner and the core. Its text is used **exactly as written**,
/// prefix included, as an HMAC key from which the key of each purpose is derived.
///
/// `Debug` never shows it.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl Secret {
    /// A new secret from 32 random bytes of the operating system's generator:
    /// `ebc_sk_` + 64 hexadecimal digits.
    #[must_use]
    pub fn generate(random: &[u8; 32]) -> Self {
        Self(format!("{SECRET_PREFIX}{}", hex(random)))
    }

    /// Takes a secret from a configuration, checked against `policy`.
    ///
    /// # Errors
    /// See [`KeyError`]; the error never contains the secret.
    pub fn parse(text: &str, policy: SecretPolicy) -> Result<Self, KeyError> {
        check_secret(text, policy)?;
        Ok(Self(text.to_owned()))
    }

    /// Checks a secret that was deserialised without a policy.
    ///
    /// # Errors
    /// See [`KeyError`].
    pub fn check(&self, policy: SecretPolicy) -> Result<(), KeyError> {
        check_secret(&self.0, policy)
    }

    /// The bytes of the secret, for uses outside this protocol (e.g. gift-code hashing).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// The text of the secret, to write it to a configuration file. Never log it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The key of `purpose`: `HMAC-SHA-256(secret, "ebc-key-v2:" + label)`.
    #[must_use]
    pub fn derive(&self, purpose: Purpose) -> [u8; 32] {
        hmac_sha256(self.0.as_bytes(), format!("ebc-key-v2:{}", purpose.label()).as_bytes())
    }

    /// The public name of the secret: the first 16 hexadecimal digits of
    /// `HMAC-SHA-256(secret, "ebc-key-id-v2")`. Both sides compute it, nothing has to be
    /// configured, and it tells which secret signed a message during a rotation.
    #[must_use]
    pub fn key_id(&self) -> String {
        hex(&hmac_sha256(self.0.as_bytes(), b"ebc-key-id-v2")[..8])
    }
}

/// Fragments of the secrets published in this repository and of common placeholders.
const PUBLISHED: [&str; 7] = [
    "dev-secret",
    "not-for-production",
    "for-tests",
    "test-secret",
    "changeme",
    "change-me",
    "example",
];

fn check_secret(text: &str, policy: SecretPolicy) -> Result<(), KeyError> {
    if text.is_empty() || text.len() > 256 || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(KeyError::BadCharacters);
    }
    if policy == SecretPolicy::Development {
        return if text.len() < 16 { Err(KeyError::TooShort) } else { Ok(()) };
    }
    let lower = text.to_ascii_lowercase();
    if PUBLISHED.iter().any(|known| lower.contains(known)) {
        return Err(KeyError::Published);
    }
    let body = text.strip_prefix(SECRET_PREFIX).unwrap_or(text);
    let all_hex = body.bytes().all(|b| b.is_ascii_hexdigit());
    // 32 random bytes are 64 hexadecimal digits or 43 base64 characters.
    if body.len() < if all_hex { 64 } else { 43 } {
        return Err(KeyError::TooShort);
    }
    let bytes = body.as_bytes();
    let distinct = bytes.iter().collect::<std::collections::BTreeSet<_>>().len();
    let periodic = (1..=bytes.len() / 2).any(|period| {
        bytes.iter().skip(period).zip(bytes).all(|(later, earlier)| later == earlier)
    });
    // Sequences: most neighbours one apart ("0123456789abcdef…").
    let steps = bytes.windows(2).filter(|pair| pair[0].abs_diff(pair[1]) <= 1).count();
    // 64 random hexadecimal digits have 15.7 distinct ones on average, 43 random base64
    // characters about 31; fewer than these never happens by chance.
    let enough = if all_hex { 10 } else { 20 };
    if distinct < enough || periodic || steps * 2 > bytes.len() {
        return Err(KeyError::NotRandom);
    }
    Ok(())
}

/// The secrets in force for one partner: the one that signs, and optionally a second one
/// that is still (or already) accepted.
///
/// To rotate without an interruption, in three steps, each in any order between the two
/// sides: (1) both add the new secret as `previous`; (2) both make it `current` and keep
/// the old one as `previous`; (3) both remove the old one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyring {
    current: Secret,
    previous: Option<Secret>,
}

impl Keyring {
    /// A ring with one secret.
    #[must_use]
    pub fn new(current: Secret) -> Self {
        Self { current, previous: None }
    }

    /// A ring with a second secret accepted for verification.
    #[must_use]
    pub fn with_previous(current: Secret, previous: Option<Secret>) -> Self {
        Self { current, previous }
    }

    /// The secret that signs.
    #[must_use]
    pub fn current(&self) -> &Secret {
        &self.current
    }

    /// The accepted secret with this key id.
    #[must_use]
    pub fn find(&self, key_id: &str) -> Option<&Secret> {
        std::iter::once(&self.current)
            .chain(self.previous.as_ref())
            .find(|secret| secret.key_id() == key_id)
    }

    /// The secrets, the signing one first.
    pub fn iter(&self) -> impl Iterator<Item = &Secret> {
        std::iter::once(&self.current).chain(self.previous.as_ref())
    }
}

/// A partner's Ed25519 public key: `ebc_pk_` + 64 hexadecimal digits. Not a secret.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey([u8; 32]);

impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PublicKey({})", self.to_text())
    }
}

impl PublicKey {
    /// Parses `ebc_pk_…`.
    ///
    /// # Errors
    /// [`KeyError::BadPublicKey`].
    pub fn parse(text: &str) -> Result<Self, KeyError> {
        text.strip_prefix(PUBLIC_PREFIX)
            .and_then(unhex)
            .and_then(|bytes| <[u8; 32]>::try_from(bytes.as_slice()).ok())
            // The all-zero key is a point of small order: it verifies forged messages.
            .filter(|bytes| *bytes != [0u8; 32])
            .map(Self)
            .ok_or(KeyError::BadPublicKey)
    }

    /// The text form.
    #[must_use]
    pub fn to_text(&self) -> String {
        format!("{PUBLIC_PREFIX}{}", hex(&self.0))
    }

    /// The first 16 hexadecimal digits of `SHA-256("ebc-key-id-v2:" + text form)`.
    #[must_use]
    pub fn key_id(&self) -> String {
        sha256_hex(format!("ebc-key-id-v2:{}", self.to_text()).as_bytes())[..16].to_owned()
    }

    /// Whether `signature` (64 bytes) is this key's signature of `message`.
    #[must_use]
    pub fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ring::signature::ED25519, &self.0)
            .verify(message, signature)
            .is_ok()
    }
}

/// A partner's Ed25519 private key: `ebc_ed_` + the 32-byte seed in hexadecimal. It stays
/// with the partner; the core only ever sees the [`PublicKey`]. `Debug` never shows it.
#[derive(Clone)]
pub struct SigningKey {
    seed: [u8; 32],
    public: PublicKey,
}

impl std::fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SigningKey(***, {})", self.public.to_text())
    }
}

impl SigningKey {
    /// A key pair from 32 random bytes of the operating system's generator.
    ///
    /// # Errors
    /// [`KeyError::BadSigningKey`] only if the cryptographic library refuses the seed,
    /// which it does for no 32-byte value.
    pub fn generate(random: &[u8; 32]) -> Result<Self, KeyError> {
        let pair =
            Ed25519KeyPair::from_seed_unchecked(random).map_err(|_| KeyError::BadSigningKey)?;
        let public = <[u8; 32]>::try_from(pair.public_key().as_ref())
            .map_err(|_| KeyError::BadSigningKey)?;
        Ok(Self { seed: *random, public: PublicKey(public) })
    }

    /// Parses `ebc_ed_…`.
    ///
    /// # Errors
    /// [`KeyError::BadSigningKey`].
    pub fn parse(text: &str) -> Result<Self, KeyError> {
        let seed = text
            .strip_prefix(SIGNING_PREFIX)
            .and_then(unhex)
            .and_then(|bytes| <[u8; 32]>::try_from(bytes.as_slice()).ok())
            .ok_or(KeyError::BadSigningKey)?;
        Self::generate(&seed)
    }

    /// The text form, to write it to a configuration file. Never log it.
    #[must_use]
    pub fn expose(&self) -> String {
        format!("{SIGNING_PREFIX}{}", hex(&self.seed))
    }

    /// The public half, to register with the core.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        self.public
    }

    /// Signs `message` (64 bytes; empty only if the library refuses the seed, see
    /// [`generate`](Self::generate), and then no verifier accepts it).
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        Ed25519KeyPair::from_seed_unchecked(&self.seed)
            .map(|pair| pair.sign(message).as_ref().to_vec())
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const HEX: &str = "8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01";

    #[test]
    fn production_only_takes_random_secrets() {
        let production = |text: &str| Secret::parse(text, SecretPolicy::Production).map(|_| ());
        assert_eq!(production(HEX), Ok(()));
        assert_eq!(production(&format!("ebc_sk_{HEX}")), Ok(()));
        assert_eq!(production("k8Jq2+Zt/7VwYpL0sXbN3uRfGhA9cDeM5iKoWl1TzQ4="), Ok(()));
        for (weak, why) in [
            ("", KeyError::BadCharacters),
            ("mot de passe", KeyError::BadCharacters),
            ("aaaaaaaaaaaaaaaa", KeyError::TooShort),
            ("0123456789012345", KeyError::TooShort),
            ("motdepasse123456", KeyError::TooShort),
            (&HEX[..62], KeyError::TooShort),
            (&"a".repeat(64), KeyError::NotRandom),
            (&"0123456789abcdef".repeat(4), KeyError::NotRandom),
            (&"motdepasse123456".repeat(4), KeyError::NotRandom),
            ("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ", KeyError::NotRandom),
            ("lalibrairieduboulevardvenddeslivrescadeauxdepuis", KeyError::NotRandom),
            ("dev-secret-grande-enseigne-0123456789", KeyError::Published),
            ("ebc-test-code-secret-not-for-production", KeyError::Published),
        ] {
            assert_eq!(production(weak), Err(why), "{weak:?}");
        }
    }

    #[test]
    fn a_thousand_generated_secrets_all_pass() {
        for i in 0u32..1000 {
            let random = hmac_sha256(b"audit", &i.to_be_bytes());
            assert_eq!(Secret::generate(&random).check(SecretPolicy::Production), Ok(()));
            assert_eq!(check_secret(&hex(&random), SecretPolicy::Production), Ok(()));
        }
    }

    #[test]
    fn development_takes_sixteen_characters() {
        let development = |text: &str| Secret::parse(text, SecretPolicy::Development).map(|_| ());
        assert_eq!(development("dev-secret-septante-0123456789"), Ok(()));
        assert_eq!(development("short"), Err(KeyError::TooShort));
    }

    #[test]
    fn keys_differ_by_purpose_and_never_show_in_debug() {
        let secret = Secret::generate(&[7; 32]);
        let all = [
            Purpose::PartnerRequest,
            Purpose::Redirect,
            Purpose::LinkRequest,
            Purpose::LicenceRequest,
            Purpose::Webhook,
        ];
        let keys: std::collections::BTreeSet<_> = all.iter().map(|p| secret.derive(*p)).collect();
        assert_eq!(keys.len(), all.len());
        let signing = SigningKey::generate(&[9; 32]).unwrap();
        let shown = format!("{secret:?} {:?} {signing:?}", Keyring::new(secret.clone()));
        assert!(!shown.contains(&hex(&[7; 32])) && !shown.contains(&hex(&[9; 32])), "{shown}");
    }

    #[test]
    fn ed25519_matches_rfc_8032_test_1_and_round_trips() {
        let seed = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        let key = SigningKey::parse(&format!("ebc_ed_{seed}")).unwrap();
        assert_eq!(
            key.public_key().to_text(),
            "ebc_pk_d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );
        let signature = key.sign(b"");
        assert!(hex(&signature).starts_with("e5564300c360ac729086e2cc806e828a"));
        let public = PublicKey::parse(&key.public_key().to_text()).unwrap();
        assert!(public.verifies(b"", &signature) && !public.verifies(b"x", &signature));
        for bad in ["", "ebc_pk_", "ebc_pk_00", &format!("ebc_pk_{}", "0".repeat(64)), seed] {
            assert_eq!(PublicKey::parse(bad), Err(KeyError::BadPublicKey));
        }
        assert!(SigningKey::parse(seed).is_err());
    }

    #[test]
    fn a_ring_finds_both_secrets_by_id() {
        let (new, old) = (Secret::generate(&[1; 32]), Secret::generate(&[2; 32]));
        let ring = Keyring::with_previous(new.clone(), Some(old.clone()));
        assert_eq!(ring.find(&new.key_id()), Some(&new));
        assert_eq!(ring.find(&old.key_id()), Some(&old));
        assert_eq!(ring.find("0000000000000000"), None);
        assert_eq!(Keyring::new(new).find(&old.key_id()), None);
    }
}
