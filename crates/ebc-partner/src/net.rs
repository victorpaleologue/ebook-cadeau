//! Which URLs a service of the protocol may talk to: https with a public host, and — once
//! the name is resolved — only public unicast addresses.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use url::{Host, Url};

/// Why a URL is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UrlError {
    /// Not an absolute URL with a host.
    #[error("not an absolute URL")]
    Invalid,
    /// Neither `https` nor, in development and on this machine or network, `http`.
    #[error("the URL must use https")]
    NotHttps,
    /// `user:password@` in the URL.
    #[error("the URL must not carry credentials")]
    Credentials,
    /// `localhost`, a private address, an internal name.
    #[error("the URL points to a private host")]
    PrivateHost,
}

/// Checks a URL a service is told to call or to send people to, and parses it.
///
/// `https` with a public host is required. With `development`, private hosts
/// ([`is_private_host`]) are accepted too, and — for those only — plain `http`.
///
/// This looks at the text only: a public *name* may still resolve to a private address.
/// Whoever connects must check every resolved address with [`is_public_ip`].
///
/// # Errors
/// See [`UrlError`].
pub fn check_url(url: &str, development: bool) -> Result<Url, UrlError> {
    let parsed = Url::parse(url).map_err(|_| UrlError::Invalid)?;
    if !parsed.has_host() {
        return Err(UrlError::Invalid);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UrlError::Credentials);
    }
    let private = is_private_host(&parsed);
    match parsed.scheme() {
        "https" => {}
        "http" if development && private => {}
        _ => return Err(UrlError::NotHttps),
    }
    if private && !development {
        return Err(UrlError::PrivateHost);
    }
    Ok(parsed)
}

/// The **audience** a message to `url` is signed for: its host in lower case, with
/// `:port` when the port is not the scheme's default (`ebk.example`, `127.0.0.1:8080`).
#[must_use]
pub fn audience_of(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str().filter(|h| !h.is_empty())?.to_ascii_lowercase();
    Some(match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

/// Whether the host of `url` is this machine: `localhost`, `*.localhost`, a loopback
/// address.
#[must_use]
pub fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // Only http(s) hosts are recognised as addresses by the parser: `smtp:` ones
            // arrive here.
            name == "localhost"
                || name.ends_with(".localhost")
                || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Whether the host of `url` is, by its text alone, not a public one: a loopback host, an
/// address that is not public, a name without a dot, or a name under a suffix reserved
/// for private networks.
#[must_use]
pub fn is_private_host(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.')
                || [".localhost", ".local", ".internal", ".lan", ".home.arpa"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        Some(Host::Ipv4(ip)) => !is_public_ip(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => !is_public_ip(IpAddr::V6(ip)),
        None => true,
    }
}

/// Whether `ip` is a public unicast address: the only kind a server may be sent to by
/// somebody else's DNS. Everything the IANA registries reserve for private, local,
/// shared, documentation, benchmarking, transition or multicast use is refused, and so
/// is an IPv4 address of those kinds wrapped in an IPv6 one.
#[must_use]
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let reserved = matches!(
        (a, b, c),
        (0 | 10 | 127, _, _)
            | (100, 64..=127, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 0, 0 | 2)
            | (192, 88, 99)
            | (192, 168, _)
            | (198, 18 | 19, _)
            | (198, 51, 100)
            | (203, 0, 113)
            | (224.., _, _)
    );
    !reserved
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let s = ip.segments();
    let embedded = |high: u16, low: u16| {
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        Ipv4Addr::new(a, b, c, d)
    };
    match s {
        // NAT64: the IPv4 address it stands for decides.
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => is_public_v4(embedded(high, low)),
        // 2001::/23 (Teredo, ORCHID…), documentation, 6to4, documentation again.
        [0x2001, 0..=0x01ff, ..] | [0x2001, 0x0db8, ..] | [0x2002, ..] => false,
        [0x3fff, 0..=0x0fff, ..] => false,
        [first, ..] => (0x2000..=0x3fff).contains(&first),
    }
}

/// The header in which a trusted reverse proxy says who the client is. The operator chooses
/// one: a header the proxy does not write is the client's own word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProxyHeader {
    /// `X-Forwarded-For` (Caddy, nginx, Traefik, most others).
    #[default]
    XForwardedFor,
    /// `Forwarded` (RFC 7239).
    Forwarded,
}

impl ProxyHeader {
    /// The header's name, in lower case.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::XForwardedFor => "x-forwarded-for",
            Self::Forwarded => "forwarded",
        }
    }

    /// The client of the **last** entry of the header's last line, the one the proxy
    /// appended (earlier ones are whatever the client sent), with its port when it is
    /// given: `203.0.113.9`, `203.0.113.9:40001`, `2001:db8::1`, `[2001:db8::1]:40001`, and
    /// for `Forwarded` the same behind `for=`, quoted or not. `None` when it cannot be read.
    #[must_use]
    pub fn client(self, line: &str) -> Option<(IpAddr, Option<u16>)> {
        let entry = split_outside_quotes(line, ',').pop()?.trim();
        let node = match self {
            Self::XForwardedFor => entry,
            Self::Forwarded => split_outside_quotes(entry, ';').into_iter().find_map(|pair| {
                let (name, value) = pair.split_once('=')?;
                name.trim().eq_ignore_ascii_case("for").then(|| value.trim())
            })?,
        };
        parse_node(node.trim_matches('"'))
    }
}

/// Splits at `separator`, but not inside double quotes. Never empty.
fn split_outside_quotes(text: &str, separator: char) -> Vec<&str> {
    let mut quoted = false;
    text.split(|c| {
        quoted ^= c == '"';
        c == separator && !quoted
    })
    .collect()
}

/// An address with or without a port, IPv6 with or without brackets.
fn parse_node(text: &str) -> Option<(IpAddr, Option<u16>)> {
    if let Ok(ip) = text.parse::<IpAddr>() {
        return Some((ip, None));
    }
    if let Ok(socket) = text.parse::<SocketAddr>() {
        return Some((socket.ip(), Some(socket.port())));
    }
    let bare = text.strip_prefix('[')?.strip_suffix(']')?;
    bare.parse::<Ipv6Addr>().ok().map(|ip| (IpAddr::V6(ip), None))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_client_is_read_from_every_common_shape_of_the_proxy_headers() {
        let v4 = "203.0.113.9".parse::<IpAddr>().unwrap();
        let v6 = "2001:db8::17".parse::<IpAddr>().unwrap();
        for (line, expected) in [
            ("203.0.113.9", Some((v4, None))),
            ("203.0.113.9:40001", Some((v4, Some(40_001)))),
            ("1.2.3.4, 5.6.7.8:1 , 203.0.113.9:40001", Some((v4, Some(40_001)))),
            ("2001:db8::17", Some((v6, None))),
            ("[2001:db8::17]", Some((v6, None))),
            ("[2001:db8::17]:443", Some((v6, Some(443)))),
            ("", None),
            ("unknown", None),
            ("203.0.113.9:port", None),
            ("203.0.113.9, <script>", None),
        ] {
            assert_eq!(ProxyHeader::XForwardedFor.client(line), expected, "{line}");
        }
        for (line, expected) in [
            ("for=203.0.113.9", Some((v4, None))),
            (
                "for=1.2.3.4, For=\"203.0.113.9:40001\";proto=https;by=10.0.0.1",
                Some((v4, Some(40_001))),
            ),
            ("proto=https; for=\"[2001:db8::17]:443\"", Some((v6, Some(443)))),
            ("for=\"a,b;for=1.2.3.4\", for=203.0.113.9", Some((v4, None))),
            ("for=unknown", None),
            ("for=_hidden", None),
            ("by=203.0.113.9", None),
            ("203.0.113.9", None),
            ("", None),
        ] {
            assert_eq!(ProxyHeader::Forwarded.client(line), expected, "{line}");
        }
    }

    #[test]
    fn only_public_unicast_addresses_pass() {
        for public in [
            "1.1.1.1",
            "93.184.216.34",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700::1111",
            "2a00:1450:4007:80e::200e",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ] {
            assert!(is_public_ip(public.parse().unwrap()), "{public}");
        }
        for private in [
            "0.0.0.0",
            "10.1.2.3",
            "127.0.0.1",
            "127.9.9.9",
            "100.64.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "192.0.0.8",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::7f00:1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "ff02::1",
            "2001:db8::1",
            "2001::1",
            "2002:7f00:1::1",
            "3fff::1",
            "100::1",
        ] {
            assert!(!is_public_ip(private.parse().unwrap()), "{private}");
        }
    }

    #[test]
    fn https_is_required_except_for_private_hosts_in_development() {
        assert!(check_url("https://store.example/a?x=1", false).is_ok());
        assert_eq!(check_url("http://store.example/a", false), Err(UrlError::NotHttps));
        assert_eq!(check_url("http://store.example/a", true), Err(UrlError::NotHttps));
        for private in [
            "http://127.0.0.1:8101/x",
            "http://localhost:8101/x",
            "http://[::1]:1/x",
            "http://192.168.1.10/x",
            "http://mail:25/",
            "http://printer.local/",
        ] {
            assert!(check_url(private, true).is_ok(), "{private}");
            assert_eq!(check_url(private, false), Err(UrlError::NotHttps), "{private}");
            let tls = private.replace("http:", "https:");
            assert_eq!(check_url(&tls, false), Err(UrlError::PrivateHost), "{tls}");
        }
        // Other spellings of 127.0.0.1 are normalised by the URL parser.
        for odd in
            ["https://2130706433/", "https://0x7f.1/", "https://127.1/", "https://localhost./"]
        {
            assert_eq!(check_url(odd, false), Err(UrlError::PrivateHost), "{odd}");
        }
        for (bad, why) in [
            ("store.example", UrlError::Invalid),
            ("//store.example/x", UrlError::Invalid),
            ("", UrlError::Invalid),
            ("javascript:alert(1)", UrlError::Invalid),
            ("ftp://store.example/", UrlError::NotHttps),
            ("https://user:pw@store.example/", UrlError::Credentials),
            ("https://store.example@evil.example/", UrlError::Credentials),
        ] {
            assert_eq!(check_url(bad, true), Err(why), "{bad}");
        }
    }

    #[test]
    fn audiences() {
        assert_eq!(audience_of("https://Store.Example/a").as_deref(), Some("store.example"));
        assert_eq!(audience_of("https://store.example:443/").as_deref(), Some("store.example"));
        assert_eq!(audience_of("http://127.0.0.1:8080").as_deref(), Some("127.0.0.1:8080"));
        assert_eq!(audience_of("https://[::1]:8443/").as_deref(), Some("[::1]:8443"));
        assert_eq!(audience_of("nope"), None);
        for local in ["http://a.localhost/", "smtp://127.0.0.1:25", "smtp://[::1]"] {
            assert!(is_loopback_host(&Url::parse(local).unwrap()), "{local}");
        }
        assert!(!is_loopback_host(&Url::parse("smtp://relay.example").unwrap()));
    }
}
