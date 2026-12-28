//! The protocol end to end: purposes, audiences and partners do not mix, keys rotate, and
//! the vectors published in `docs/api.md` hold.
#![allow(clippy::unwrap_used, missing_docs)]

use ebc_partner::*;
use url::Url;

const NOW: i64 = 1_800_000_000;

fn secret(n: u8) -> Secret {
    Secret::generate(&hmac_sha256(b"protocol tests", &[n]))
}

fn inbox(keys: Keyring) -> CoreInbox {
    CoreInbox::new("septante", "https://store.example", keys).unwrap()
}

/// The core's side of a link or licence request.
fn ask(secret: &Secret, purpose: Purpose, url: &str, nonce: u8) -> (String, SignedHeaders) {
    let mut url = Url::parse(url).unwrap();
    LinkRequest { gift_id: "g_1".into(), order_ref: "2026.77".into(), claim: 2 }
        .append_to(&mut url);
    let target = Request::target_of(&url);
    let request = Request::new(purpose, "septante", &target, "GET", b"", NOW, &[nonce; 16]);
    let headers = Signer::Shared(secret.clone()).sign(&request).unwrap();
    (target.1, headers)
}

fn lookup(headers: &SignedHeaders) -> impl Fn(&'static str) -> Option<&'static str> {
    let pairs: Vec<(&'static str, &'static str)> =
        headers.pairs().into_iter().map(|(k, v)| (k, &*v.leak())).collect();
    move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| *value)
}

#[test]
fn a_link_request_is_accepted_once_within_a_minute() {
    let s = secret(1);
    let inbox = inbox(Keyring::new(s.clone()));
    let (path, headers) = ask(&s, Purpose::LinkRequest, "https://store.example/f?lang=fr", 1);
    assert_eq!(path, "/f?lang=fr&ebc_gift=g_1&ebc_order=2026.77&ebc_claim=2");
    assert_eq!(inbox.link_request(&path, lookup(&headers), NOW + 61), Err(ProtocolError::Stale));
    assert_eq!(inbox.link_request(&path, lookup(&headers), NOW - 61), Err(ProtocolError::Stale));
    let got = inbox.link_request(&path, lookup(&headers), NOW + 60).unwrap();
    assert_eq!((got.gift_id.as_str(), got.order_ref.as_str(), got.claim), ("g_1", "2026.77", 2));
    assert_eq!(inbox.link_request(&path, lookup(&headers), NOW + 1), Err(ProtocolError::Replayed));
}

#[test]
fn a_signature_is_worthless_for_another_purpose_partner_host_or_content() {
    let s = secret(1);
    let keys = Keyring::new(s.clone());
    let (path, headers) = ask(&s, Purpose::LinkRequest, "https://store.example/f", 1);
    let bad = Err(ProtocolError::BadSignature);
    assert_eq!(inbox(keys.clone()).licence_request(&path, lookup(&headers), NOW), bad);
    let other_order = path.replace("2026.77", "2026.78");
    assert_eq!(inbox(keys.clone()).link_request(&other_order, lookup(&headers), NOW), bad);
    let elsewhere = CoreInbox::new("septante", "https://other.example", keys.clone()).unwrap();
    assert_eq!(elsewhere.link_request(&path, lookup(&headers), NOW), bad);
    // The same secret registered twice: the partner id is signed.
    let other = CoreInbox::new("autre", "https://store.example", keys.clone()).unwrap();
    assert_eq!(other.link_request(&path, lookup(&headers), NOW), Err(ProtocolError::UnknownKey));
    let received = Received::from_lookup(lookup(&headers)).unwrap();
    let as_partner_request = Verifier::Shared(&keys).verify(
        &received,
        Purpose::PartnerRequest,
        "store.example",
        "GET",
        &path,
        &sha256_hex(b""),
    );
    assert_eq!(as_partner_request, bad.map(|_: LinkRequest| unreachable!()));
}

#[test]
fn what_the_browser_sees_opens_only_the_activation_page() {
    let s = secret(1);
    let inbox = inbox(Keyring::new(s.clone()));
    let page = Url::parse("https://store.example/activer?lang=fr").unwrap();
    let redirect = Redirect { gift_id: "g_1".into(), order_ref: "2026.77".into(), timestamp: NOW };
    let url = redirect.signed_url(&s, "septante", &page).unwrap();
    let query = url.query().unwrap();
    assert_eq!(inbox.redirect(query, NOW + 900), Ok(redirect.clone()));
    assert_eq!(inbox.redirect(query, NOW + 901), Err(ProtocolError::Stale));
    // On the file endpoint: no signed header, nothing.
    let path = format!("/f?{query}&ebc_claim=1");
    assert_eq!(inbox.link_request(&path, |_| None, NOW), Err(ProtocolError::Malformed));
    // The MAC of the redirect put in the headers: another key, another string.
    let pairs: std::collections::BTreeMap<String, String> =
        url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let forged = |name: &'static str| -> Option<&'static str> {
        Some(match name {
            HEADER_PARTNER => "septante",
            HEADER_KEY => pairs["ebc_key"].clone().leak(),
            HEADER_TIMESTAMP => pairs["ebc_ts"].clone().leak(),
            HEADER_NONCE => "0123456789abcdef",
            HEADER_CONTENT_SHA256 => return None,
            _ => format!("hmac-sha256={}", pairs["ebc_sig"]).leak(),
        })
    };
    assert_eq!(inbox.link_request(&path, forged, NOW), Err(ProtocolError::BadSignature));
    // Gift and order cannot be shifted into each other.
    let shifted = query.replace("ebc_gift=g_1", "ebc_gift=g_1.2026").replace("2026.77", "77");
    assert_eq!(inbox.redirect(&shifted, NOW), Err(ProtocolError::BadSignature));
    // Repeated parameters are refused.
    let twice = format!("{query}&ebc_gift=g_2");
    assert_eq!(inbox.redirect(&twice, NOW), Err(ProtocolError::Malformed));
}

#[test]
fn both_secrets_of_a_ring_verify_and_a_removed_one_does_not() {
    let (old, new) = (secret(1), secret(2));
    let ring = Keyring::with_previous(new.clone(), Some(old.clone()));
    for (nonce, signer) in [(1, &old), (2, &new)] {
        let (path, headers) = ask(signer, Purpose::LinkRequest, "https://store.example/f", nonce);
        assert!(inbox(ring.clone()).link_request(&path, lookup(&headers), NOW).is_ok());
    }
    let (path, headers) = ask(&old, Purpose::LinkRequest, "https://store.example/f", 3);
    assert_eq!(
        inbox(Keyring::new(new)).link_request(&path, lookup(&headers), NOW),
        Err(ProtocolError::UnknownKey)
    );
}

#[test]
fn a_registered_public_key_shuts_the_shared_secret_out_and_makes_evidence() {
    let key = SigningKey::generate(&[3; 32]).unwrap();
    let public = [key.public_key()];
    let target = ("ebk.example".to_owned(), "/api/partner/v1/gifts".to_owned());
    let request =
        Request::new(Purpose::PartnerRequest, "septante", &target, "post", b"{}", NOW, &[4; 16]);
    let check = |signer: Signer, verifier: Verifier<'_>| {
        let headers = signer.sign(&request).unwrap();
        let received = Received::from_lookup(lookup(&headers)).unwrap();
        verifier.verify(
            &received,
            Purpose::PartnerRequest,
            "EBK.example",
            "POST",
            "/api/partner/v1/gifts",
            &sha256_hex(b"{}"),
        )
    };
    let evidence = check(Signer::Ed25519(key.clone()), Verifier::Public(&public)).unwrap();
    assert!(evidence.proves(&public[0]));
    let mut forged = evidence.clone();
    forged.body_sha256 = sha256_hex(b"{\"other\":1}");
    assert!(!forged.proves(&public[0]));
    assert!(!evidence.proves(&SigningKey::generate(&[5; 32]).unwrap().public_key()));

    let shared = secret(1);
    let ring = Keyring::new(shared.clone());
    let refused = check(Signer::Shared(shared.clone()), Verifier::Public(&public));
    assert_eq!(refused, Err(ProtocolError::WrongAlgorithm));
    let refused = check(Signer::Ed25519(key), Verifier::Shared(&ring));
    assert_eq!(refused, Err(ProtocolError::WrongAlgorithm));
    // A shared-secret record proves nothing to a third party.
    let record = check(Signer::Shared(shared), Verifier::Shared(&ring)).unwrap();
    assert!(!record.proves(&public[0]));
}

#[test]
fn webhooks_are_signed_over_the_body_and_accepted_once() {
    let s = secret(1);
    let inbox = inbox(Keyring::new(s.clone()));
    let target = ("store.example".to_owned(), "/hook?x=1".to_owned());
    let request = Request::new(Purpose::Webhook, "septante", &target, "POST", b"{}", NOW, &[1; 16]);
    let headers = Signer::Shared(s).sign(&request).unwrap();
    assert_eq!(
        inbox.webhook("/hook?x=1", lookup(&headers), b"{ }", NOW),
        Err(ProtocolError::BadSignature)
    );
    assert_eq!(inbox.webhook("/hook?x=1", lookup(&headers), b"{}", NOW + 300), Ok(()));
    assert_eq!(
        inbox.webhook("/hook?x=1", lookup(&headers), b"{}", NOW),
        Err(ProtocolError::Replayed)
    );
}

#[test]
fn malformed_headers_and_lines_are_refused() {
    let good = |name: &'static str| -> Option<&'static str> {
        Some(match name {
            HEADER_PARTNER => "septante",
            HEADER_KEY => "0123456789abcdef",
            HEADER_TIMESTAMP => "1800000000",
            HEADER_NONCE => "0123456789abcdef",
            HEADER_CONTENT_SHA256 => {
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
            }
            _ => "hmac-sha256=8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01",
        })
    };
    assert!(Received::from_lookup(good).is_ok());
    for (name, value) in [
        (HEADER_PARTNER, ""),
        (HEADER_PARTNER, "a b"),
        (HEADER_PARTNER, "a\nb"),
        (HEADER_KEY, "é"),
        (HEADER_TIMESTAMP, "+1800000000"),
        (HEADER_TIMESTAMP, "01800000000"),
        (HEADER_TIMESTAMP, "-5"),
        (HEADER_TIMESTAMP, "9999999999999"),
        (HEADER_NONCE, "short"),
        (HEADER_NONCE, "0123456789abcdef\n"),
        (HEADER_SIGNATURE, "v1=00"),
        (HEADER_SIGNATURE, "hmac-sha256=00"),
        (HEADER_SIGNATURE, "ed25519=00"),
        (HEADER_SIGNATURE, ""),
        (HEADER_CONTENT_SHA256, "e3b0"),
        (HEADER_CONTENT_SHA256, ""),
    ] {
        let headers = |asked: &'static str| if asked == name { Some(value) } else { good(asked) };
        let outcome = Received::from_lookup(headers);
        // A trailing line break is trimmed like any header white space.
        let trimmed = value.ends_with('\n') && value.trim().len() == 16;
        assert_eq!(outcome.is_ok(), trimmed, "{name}: {value:?}");
        // The announced hash is the core's requirement, not the format's.
        let without = Received::from_lookup(|n| (n != name).then(|| good(n)).flatten());
        assert_eq!(without.is_ok(), name == HEADER_CONTENT_SHA256, "{name}");
    }
    let target = ("a".to_owned(), "/x\ny".to_owned());
    let request = Request::new(Purpose::Webhook, "p", &target, "GET", b"", NOW, &[1; 16]);
    assert_eq!(request.canonical("k"), Err(ProtocolError::Malformed));
    let redirect = Redirect { gift_id: "g".into(), order_ref: "a\nb".into(), timestamp: NOW };
    assert_eq!(redirect.canonical("k", "p", "a"), Err(ProtocolError::Malformed));
}

/// The vectors of `docs/api.md` §4.7: any implementation must reproduce them.
#[test]
fn published_vectors() {
    let secret = Secret::parse(
        "ebc_sk_8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01",
        // Published: refused in production.
        SecretPolicy::Development,
    )
    .unwrap();
    let body = br#"{"order_ref":"ORD-1"}"#;
    let target = ("ebk.example".to_owned(), "/api/partner/v1/gifts".to_owned());
    let mut request =
        Request::new(Purpose::PartnerRequest, "septante", &target, "POST", body, NOW, &[0; 16]);
    request.nonce = "3f2a9c5e7b1d4860a1b2c3d4e5f60718".to_owned();
    let shared = Signer::Shared(secret.clone()).sign(&request).unwrap();
    let key = SigningKey::parse(
        "ebc_ed_9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
    )
    .unwrap();
    let signed = Signer::Ed25519(key.clone()).sign(&request).unwrap();
    let redirect = Redirect { gift_id: "g_1".into(), order_ref: "ORD-1".into(), timestamp: NOW };
    let page = Url::parse("https://store.example/activer").unwrap();
    let url = redirect.signed_url(&secret, "septante", &page).unwrap();
    let lines = [
        format!("shared key id: {}", secret.key_id()),
        format!("shared signature: {}", shared.pairs()[4].1),
        format!("ed25519 key id: {}", key.public_key().key_id()),
        format!("ed25519 signature: {}", signed.pairs()[4].1),
        format!("redirect: {url}"),
    ];
    assert_eq!(lines.join("\n"), include_str!("vectors.txt").trim());
}

fn received(pairs: &[(&'static str, String)]) -> Received {
    Received::from_lookup(|name| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str()))
        .unwrap()
}

#[test]
fn a_public_key_is_no_shared_secret_and_a_signature_has_one_form() {
    let s = secret(3);
    let key = SigningKey::generate(&[9; 32]).unwrap();
    let target = ("ebk.example".to_owned(), "/api/partner/v1/gifts".to_owned());
    let request =
        Request::new(Purpose::PartnerRequest, "septante", &target, "POST", b"{}", NOW, &[1; 16]);
    let hmac = received(&Signer::Shared(s.clone()).sign(&request).unwrap().pairs());
    let signed = received(&Signer::Ed25519(key.clone()).sign(&request).unwrap().pairs());
    let publics = [key.public_key()];
    let ring = Keyring::new(s);
    let verify = |verifier: Verifier<'_>, r: &Received| {
        verifier.verify(
            r,
            Purpose::PartnerRequest,
            "ebk.example",
            "POST",
            "/api/partner/v1/gifts",
            &sha256_hex(b"{}"),
        )
    };
    assert!(verify(Verifier::Public(&publics), &hmac).is_err());
    assert!(verify(Verifier::Shared(&ring), &signed).is_err());
    assert!(verify(Verifier::Public(&publics), &signed).is_ok());
    // The public key used as an HMAC secret.
    let as_secret = Secret::parse(&key.public_key().to_text(), SecretPolicy::Development).unwrap();
    let mut confused = received(&Signer::Shared(as_secret).sign(&request).unwrap().pairs());
    assert!(verify(Verifier::Public(&publics), &confused).is_err());
    confused.key_id = key.public_key().key_id();
    assert!(verify(Verifier::Public(&publics), &confused).is_err());
    // s + L: the classic second valid form of the same signature.
    const L: [u8; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
    ];
    let mut twisted = signed;
    if let ebc_partner::Signature::Ed25519(bytes) = &mut twisted.signature {
        let mut carry = 0u16;
        for i in 0..32 {
            let sum = u16::from(bytes[32 + i]) + u16::from(L[i]) + carry;
            bytes[32 + i] = sum as u8;
            carry = sum >> 8;
        }
    }
    assert!(verify(Verifier::Public(&publics), &twisted).is_err());
}

#[test]
fn private_addresses_wrapped_in_ipv6_are_not_public() {
    for ip in [
        "::ffff:169.254.169.254",
        "64:ff9b::7f00:1",
        "64:ff9b::a9fe:a9fe",
        "64:ff9b:1::a00:1",
        "2002:a00:1::",
        "2001:0:53aa:64c:0:0:f5ff:fffe",
        "::127.0.0.1",
        "fec0::1",
        "fe80::1",
        "::ffff:0:127.0.0.1",
        "100:0:0:1::1",
        "5f00::1",
        "192.0.0.170",
        "255.255.255.255",
    ] {
        assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
    }
}

#[test]
fn a_link_request_is_bound_to_host_port_partner_and_path() {
    let s = secret(2);
    let ring = || Keyring::new(s.clone());
    let mut url = "https://store.example/ebc/file".parse().unwrap();
    LinkRequest { gift_id: "g_1".into(), order_ref: "O".into(), claim: 1 }.append_to(&mut url);
    let target = Request::target_of(&url);
    let request =
        Request::new(Purpose::LinkRequest, "septante", &target, "GET", b"", NOW, &[7; 16]);
    let pairs = Signer::Shared(s.clone()).sign(&request).unwrap().pairs();
    let look = |name: &'static str| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str());
    let inbox = CoreInbox::new("septante", "https://store.example", ring()).unwrap();
    let other_host = CoreInbox::new("septante", "https://preprod.example", ring()).unwrap();
    let other_port = CoreInbox::new("septante", "https://store.example:8443", ring()).unwrap();
    let other_partner = CoreInbox::new("autre", "https://store.example", ring()).unwrap();
    for wrong in [&other_host, &other_port, &other_partner] {
        assert!(wrong.link_request(&target.1, look, NOW).is_err());
    }
    assert!(inbox.licence_request(&target.1, look, NOW).is_err(), "another purpose");
    assert!(inbox.link_request(&target.1.replace("claim=1", "claim=2"), look, NOW).is_err());
    assert!(inbox.link_request(&target.1, look, NOW + 61).is_err());
    assert!(inbox.link_request(&target.1, look, NOW - 61).is_err());
    assert!(inbox.link_request(&target.1, look, NOW).is_ok());
    for later in [0, 1, 59, 60] {
        assert!(inbox.link_request(&target.1, look, NOW + later).is_err(), "once");
    }
}
