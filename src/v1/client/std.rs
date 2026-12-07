//! # Google Tasks std client
//!
//! [`GtasksClientStd`], the blocking implementation of [`GtasksClient`]:
//! io-http's [`HttpClientStd`], an [`HttpLayer`] keeping one connection
//! per origin over pimalaya-stream's [`NetHost`].
//!
//! [`HttpLayer`]: io_http::layer::HttpLayer

use core::{fmt, future::Future};

use alloc::{boxed::Box, string::String, vec::Vec};

use io_http::client::{HttpClient, HttpClientError, HttpClientStd};
use pimalaya_stream::net::NetHost;
use secrecy::SecretString;

use crate::v1::client::{GtasksClient, connect::GtasksClientOptions, error::GtasksClientError};

/// Std-blocking Google Tasks client: io-http's [`HttpClientStd`],
/// keeping one connection per origin, plus the credential.
///
/// Nothing is sent until the first method runs: the connection opens as
/// the requests need it. Every task list is addressed explicitly by id,
/// `@default` being the alias of the default list of the user.
///
/// The layer resends a request of a safe method (GET) once on a new
/// connection when a reused one fails before any byte of the response. A
/// write lost that way is written once and fails with the network error
/// that lost it ([`GtasksClientError::http_send_error`]): its first attempt
/// may have landed, so read the resource again before sending it again,
/// since a landed delete would then fail with a 404, and a landed
/// update guarded by an etag with a 412.
pub struct GtasksClientStd {
    http: HttpClientStd,
    /// The `Authorization` header value added to every request
    /// (`Bearer <token>`), to replace before the token expires.
    pub http_auth: SecretString,
}

impl GtasksClientStd {
    /// Builds a client sending `http_auth`, the whole `Authorization`
    /// header value (`Bearer <token>`), with every request, its
    /// connections opened with the TLS and the proxy of `opts` as the
    /// requests need them.
    pub fn new(http_auth: SecretString, opts: GtasksClientOptions) -> Self {
        let GtasksClientOptions {
            tls,
            proxy,
            read_timeout,
        } = opts;

        let alpn = tls.rustls.alpn.clone();
        let mut http = HttpClientStd::new(NetHost::new(tls, proxy));
        http.read_timeout = read_timeout;

        if !alpn.is_empty() {
            http.layer().alpn = alpn;
        }

        Self { http, http_auth }
    }

    /// Default ALPN list for Tasks TLS handshakes: `["http/1.1"]`.
    pub fn default_alpn() -> Vec<String> {
        HttpClientStd::default_alpn()
    }

    /// The HTTP client answering the requests: its layer (ALPN, head
    /// limit, probe) and its read timeout are the Tasks client's.
    pub fn http(&mut self) -> &mut HttpClientStd {
        &mut self.http
    }
}

impl GtasksClient for GtasksClientStd {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
    where
        F: Future<Output = Result<T, E>>,
        GtasksClientError: From<E>,
    {
        let coroutine = async { Ok::<_, HttpClientError>(coroutine.await) };

        match self.http.run(coroutine) {
            Ok(output) => Ok(output?),
            Err(err) => Err(GtasksClientError::Transport(Box::new(err))),
        }
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

impl fmt::Debug for GtasksClientStd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GtasksClientStd")
            .field("http_auth", &self.http_auth)
            .finish_non_exhaustive()
    }
}
