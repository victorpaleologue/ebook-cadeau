//! Every HTTP request the service makes — to partners, their file hosts, their webhooks
//! and the print provider — goes through here.
//!
//! * `https` only, to a public host ([`check_url`]), unless the development mode is on.
//! * The name is resolved here, **every resolved address** must be public
//!   ([`is_public_ip`]), and the connection goes to the address that was checked: a
//!   partner that controls its DNS cannot send the service to an internal address, not
//!   even by answering differently the second time. Connections are not kept, so every
//!   request is checked again.
//! * No redirect is ever followed, and the proxy variables of the environment are
//!   ignored: a proxy would resolve the names itself.

use std::net::SocketAddr;
use std::time::Duration;

use ebc_partner::{UrlError, check_url, is_public_ip};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use crate::error::ServerError;

/// Resolves names with the system's resolver and refuses non-public addresses.
struct GuardedResolver {
    development: bool,
}

/// A name that resolves to an address the service must not reach.
#[derive(Debug, thiserror::Error)]
#[error("the host resolves to an address that is not public")]
struct NotPublic;

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let development = self.development;
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            // One private address among public ones is no accident: refuse them all.
            if !development && found.iter().any(|address| !is_public_ip(address.ip())) {
                return Err(Box::new(NotPublic) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// The outbound HTTP client.
#[derive(Debug, Clone)]
pub struct Outbound {
    client: reqwest::Client,
    development: bool,
}

/// Why a request was not made or got no usable answer. Never contains the URL.
#[derive(Debug, thiserror::Error)]
pub(crate) enum OutboundError {
    #[error("{0}")]
    Url(#[from] UrlError),
    #[error("{0}")]
    Http(String),
    #[error("the answer is too large")]
    TooLarge,
}

impl From<reqwest::Error> for OutboundError {
    fn from(error: reqwest::Error) -> Self {
        // URLs may carry tokens in their query: never in an error, never in a log. The
        // cause says whether the address was refused.
        let mut cause = String::new();
        let mut source = std::error::Error::source(&error);
        while let Some(inner) = source {
            cause = format!(" ({inner})");
            source = inner.source();
        }
        Self::Http(format!("{}{cause}", error.without_url()))
    }
}

impl Outbound {
    /// Builds the client.
    ///
    /// # Errors
    /// [`ServerError::Client`] when TLS cannot be initialised.
    pub fn new(development: bool, timeout: Duration) -> Result<Self, ServerError> {
        // reqwest is built without a bundled TLS provider: install ring's once. An error
        // only means a provider is already installed, which is what we want.
        // rustls prefers its other provider for post-quantum key exchange; that one needs a C
        // toolchain, which this project does not allow (CLAUDE.md, rule 3).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .pool_max_idle_per_host(0)
            .dns_resolver(std::sync::Arc::new(GuardedResolver { development }))
            .timeout(timeout)
            .user_agent(concat!("ebook-cadeau/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ServerError::Client(e.to_string()))?;
        Ok(Self { client, development })
    }

    /// A request to `url`, which is checked first (a literal address never reaches the
    /// resolver).
    pub(crate) fn request(
        &self,
        method: reqwest::Method,
        url: &str,
    ) -> Result<reqwest::RequestBuilder, UrlError> {
        Ok(self.client.request(method, check_url(url, self.development)?))
    }
}

/// Reads a body of at most `limit` bytes.
pub(crate) async fn read_capped(
    response: &mut reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, OutboundError> {
    if response.content_length().is_some_and(|length| length > limit as u64) {
        return Err(OutboundError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > limit {
            return Err(OutboundError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// `localhost` plays the public name that its owner points at an internal address: it
    /// passes no text check in production, so the resolver is asked directly.
    #[tokio::test]
    async fn a_name_that_resolves_to_a_private_address_is_refused() {
        let resolve = |development| async move {
            let name: Name = "localhost".parse().unwrap();
            GuardedResolver { development }.resolve(name).await.map(|found| found.count())
        };
        assert!(resolve(true).await.unwrap() > 0);
        assert!(resolve(false).await.is_err());
    }

    #[tokio::test]
    async fn the_client_connects_through_the_guarded_resolver() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = Outbound::new(false, Duration::from_secs(2)).unwrap();
        // Past the text check, as a public name would be.
        let request = client.client.get(format!("https://localhost:{port}/"));
        let error = OutboundError::from(request.send().await.unwrap_err()).to_string();
        assert!(!error.contains(&port.to_string()), "no URL in errors: {error}");
        assert!(error.contains("not public"), "{error}");
        let nobody = tokio::time::timeout(Duration::from_millis(50), listener.accept()).await;
        assert!(nobody.is_err(), "nothing connected");
        for literal in ["https://127.0.0.1/", "https://[::1]/", "http://ebk.example/"] {
            assert!(client.request(reqwest::Method::GET, literal).is_err(), "{literal}");
        }
    }
}
