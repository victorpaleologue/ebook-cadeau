//! Secrets the server mints and how they are stored: gift codes and pair codes (kept only
//! as HMAC-SHA-256 under the server secret), bearer tokens (kept as SHA-256) and random
//! identifiers. The signatures of the partner protocol are in `ebc-partner`.

use ebc_model::code::{GiftCode, PairCode};
pub use ebc_partner::{ct_eq, hex, hmac_sha256, sha256_hex, unhex};

use crate::clock::{Entropy, EntropyError};

/// The stored form of a gift code: hex HMAC-SHA-256 of its compact form under the server
/// secret. The clear code exists only in the creation response and on the card.
#[must_use]
pub fn gift_code_hash(secret: &[u8], code: &GiftCode) -> String {
    hex(&hmac_sha256(secret, format!("ebc:gift-code:v1:{}", code.compact()).as_bytes()))
}

/// The stored form of a pair code.
#[must_use]
pub fn pair_code_hash(secret: &[u8], code: &PairCode) -> String {
    hex(&hmac_sha256(secret, format!("ebc:pair-code:v1:{}", code.compact()).as_bytes()))
}

/// The stored form of a bearer token (manage token).
#[must_use]
pub fn token_hash(token: &str) -> String {
    sha256_hex(format!("ebc:token:v1:{token}").as_bytes())
}

/// `n` random bytes as hexadecimal (`2n` characters).
///
/// # Errors
/// When the random source fails.
pub fn random_hex(entropy: &dyn Entropy, n: usize) -> Result<String, EntropyError> {
    let mut bytes = vec![0u8; n];
    entropy.fill(&mut bytes)?;
    Ok(hex(&bytes))
}

/// The code a partner gift's card carries, re-derivable from a stored random nonce.
///
/// Partner gifts must be renderable server-side after creation
/// (`GET /api/partner/v1/gifts/{id}/card.pdf`), yet the clear code is never stored. The
/// code is therefore `GiftCode::from_random_bytes(HMAC(secret, nonce ‖ counter))` for a
/// random 128-bit nonce kept with the gift: without the server secret the nonce reveals
/// nothing (HMAC is a pseudo-random function), exactly like the stored code hash.
/// `counter` skips the rare candidates rejected by
/// [`GiftCode::has_unfortunate_letters`]; it is returned so the caller can store it.
///
/// Returns `None` only if the model refuses 32 random bytes, which it never does.
#[must_use]
pub fn derive_gift_code(
    secret: &[u8],
    nonce_hex: &str,
    start_counter: u32,
) -> Option<(GiftCode, u32)> {
    (start_counter..start_counter.saturating_add(64)).find_map(|counter| {
        let material = hmac_sha256(
            secret,
            format!("ebc:derived-gift-code:v1:{nonce_hex}:{counter}").as_bytes(),
        );
        let code = GiftCode::from_random_bytes(&material).ok()?;
        (!code.has_unfortunate_letters()).then_some((code, counter))
    })
}

/// A fresh random gift code (never one flagged by `has_unfortunate_letters`).
///
/// # Errors
/// When the random source fails.
pub fn random_gift_code(entropy: &dyn Entropy) -> Result<GiftCode, EntropyError> {
    for _ in 0..64 {
        let mut bytes = [0u8; 32];
        entropy.fill(&mut bytes)?;
        if let Ok(code) = GiftCode::from_random_bytes(&bytes)
            && !code.has_unfortunate_letters()
        {
            return Ok(code);
        }
    }
    Err(EntropyError("could not draw an acceptable gift code".to_owned()))
}

/// A fresh random pair code.
///
/// # Errors
/// When the random source fails.
pub fn random_pair_code(entropy: &dyn Entropy) -> Result<PairCode, EntropyError> {
    let mut bytes = [0u8; 32];
    entropy.fill(&mut bytes)?;
    PairCode::from_random_bytes(&bytes).map_err(|e| EntropyError(e.to_string()))
}

/// Twelve symbols of the code alphabet from `at` on, in either case, with or without
/// separators: where they end, and what they are.
fn code_like(chars: &[char], at: usize) -> Option<(usize, String)> {
    let symbol = |c: char| "BCDFGHJKLMNPQRSTVWXZ".contains(c.to_ascii_uppercase());
    let separator =
        |c: char| matches!(c, ' ' | '-' | '.' | '_' | '\u{a0}' | '\u{2011}' | '\u{2013}');
    let (mut end, mut letters, mut gap) = (at, String::new(), 0);
    while letters.len() < GiftCode::LEN {
        let c = *chars.get(end)?;
        if symbol(c) {
            letters.push(c.to_ascii_uppercase());
            gap = 0;
        } else if separator(c) && gap < 3 && !letters.is_empty() {
            gap += 1;
        } else {
            return None;
        }
        end += 1;
    }
    Some((end, letters))
}

/// The gift codes in a free text — a sentence, a pasted address — whose check letter is
/// right. The caller looks them up; they are not to be stored.
#[must_use]
pub fn find_codes(text: &str) -> Vec<GiftCode> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        match code_like(&chars, at).and_then(|(end, c)| Some((end, GiftCode::parse(&c).ok()?))) {
            Some((end, code)) => {
                found.push(code);
                at = end;
            }
            None => at += 1,
        }
    }
    found
}

/// Replaces every gift code in a free text — twelve symbols of the code alphabet, in
/// either case, with or without separators, right or mistyped — by `[code]`. No word is
/// made of twelve consonants, so ordinary text is left alone.
#[must_use]
pub fn mask_codes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        if let Some((end, _)) = code_like(&chars, at) {
            out.push_str("[code]");
            at = end;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::clock::OsEntropy;

    #[test]
    fn code_hashes_depend_on_secret_code_and_kind() {
        let code = GiftCode::from_random_bytes(&[7u8; 16]).unwrap();
        let other = GiftCode::from_random_bytes(&[8u8; 16]).unwrap();
        let hash = gift_code_hash(b"secret-a", &code);
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, gift_code_hash(b"secret-a", &code));
        assert_ne!(hash, gift_code_hash(b"secret-b", &code));
        assert_ne!(hash, gift_code_hash(b"secret-a", &other));
        assert!(!hash.contains(&code.compact().to_lowercase()));
        let pair = PairCode::from_random_bytes(&[9u8; 16]).unwrap();
        assert_ne!(pair_code_hash(b"secret-a", &pair), pair_code_hash(b"secret-b", &pair));
        assert_ne!(token_hash("a"), token_hash("b"));
        assert!(!token_hash("my-token").contains("my-token"));
    }

    #[test]
    fn derived_codes_are_stable_and_secret_dependent() {
        let (code, counter) =
            derive_gift_code(b"secret", "00112233445566778899aabbccddeeff", 0).unwrap();
        let (again, same) =
            derive_gift_code(b"secret", "00112233445566778899aabbccddeeff", counter).unwrap();
        assert_eq!((code, counter), (again, same));
        assert!(!code.has_unfortunate_letters());
        let (other, _) =
            derive_gift_code(b"other-secret", "00112233445566778899aabbccddeeff", 0).unwrap();
        assert_ne!(code, other);
        let (third, _) =
            derive_gift_code(b"secret", "ffffffffffffffffffffffffffffffff", 0).unwrap();
        assert_ne!(code, third);
        // Derived codes are well-formed codes.
        assert_eq!(GiftCode::parse(&code.grouped()), Ok(code));
    }

    #[test]
    fn random_values_are_distinct_and_well_formed() {
        let a = random_gift_code(&OsEntropy).unwrap();
        let b = random_gift_code(&OsEntropy).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.compact().len(), GiftCode::LEN);
        let p = random_pair_code(&OsEntropy).unwrap();
        assert_eq!(p.compact().len(), PairCode::LEN);
        let token = random_hex(&OsEntropy, 16).unwrap();
        assert_eq!(token.len(), 32);
        assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(token, random_hex(&OsEntropy, 16).unwrap());
    }

    #[test]
    fn a_failing_random_source_is_an_error_not_a_weak_code() {
        struct Broken;
        impl Entropy for Broken {
            fn fill(&self, _: &mut [u8]) -> Result<(), EntropyError> {
                Err(EntropyError("no entropy".into()))
            }
        }
        assert!(random_gift_code(&Broken).is_err());
        assert!(random_pair_code(&Broken).is_err());
        assert!(random_hex(&Broken, 16).is_err());
    }

    #[test]
    fn codes_are_masked_in_free_text_and_words_are_not() {
        let code = GiftCode::from_payload(987_654_321).unwrap();
        for written in [
            code.grouped(),
            code.compact(),
            code.compact().to_lowercase(),
            code.grouped().replace('-', " "),
            code.grouped().replace('-', " - "),
            code.grouped().replace('-', "."),
        ] {
            let masked = mask_codes(&format!("Carte {written}, reçue hier"));
            assert_eq!(masked, "Carte [code], reçue hier", "{written}");
            assert_eq!(find_codes(&format!("La carte {written} (reçue hier)")), [code]);
        }
        let pasted = format!("Mots https://ebk.example/k/{}?device=kobo.", code.compact());
        assert_eq!(find_codes(&pasted), [code]);
        assert_eq!(find_codes("Le Horla, ISBN 978-2-07-036002-4"), []);
        let url = format!("https://ebk.example/k/{}?device=kobo", code.compact());
        assert_eq!(mask_codes(&url), "https://ebk.example/k/[code]?device=kobo");
        let encoded = mask_codes(&format!("k%2F{}", code.compact()));
        assert!(!encoded.contains(&code.compact()[..11]), "{encoded}");
        for plain in [
            "",
            "Le Horla, de Guy de Maupassant, ISBN 978-2-07-036002-4",
            "Schtroumpf rythmes « à l’étranger » BCDF-GHJK",
            "g_0123456789abcdef0123456789abcdef",
        ] {
            assert_eq!(mask_codes(plain), plain);
        }
    }
}
