//! # The exchange every Google Tasks coroutine runs
//!
//! [`gtasks_request`], [`gtasks_request_json`] and [`gtasks_request_with`]
//! build the authorized request (the `Authorization` header value, JSON in
//! and out, an optional entity tag guard); [`gtasks_send`] asks it with one
//! [`HttpSend`] and parses either the 2xx body or the Tasks error envelope
//! into [`GtasksSendError`]. A 3xx fails with
//! [`GtasksSendError::UnexpectedRedirect`]: Tasks calls follow no redirect.
//!
//! Tasks API reference: <https://developers.google.com/workspace/tasks/reference/rest>.
//!
//! # Example
//!
//! A raw call, for a request no command covers, run through the session
//! of the commands on the application's catalogue:
//!
//! ```rust,ignore
//! use io_free::run::Run;
//! use io_gtasks::v1::{
//!     client::GtasksSession,
//!     send::{gtasks_api_url, gtasks_request, gtasks_send},
//! };
//! use secrecy::SecretString;
//! use serde_json::Value;
//!
//! let mut session = GtasksSession::new(SecretString::from("Bearer token"));
//! let url = gtasks_api_url(&["users", "@me", "lists"])?;
//!
//! let lists = app.run(|io| {
//!     session.run(io, async move |http, auth| {
//!         let request = gtasks_request(auth, "GET", url)?;
//!         gtasks_send::<_, Value>(http, request).await
//!     })
//! })?;
//! ```

use core::{fmt, time::Duration};

use alloc::{
    boxed::Box,
    string::{String, ToString},
    vec::Vec,
};

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::{HttpSend, HttpSendError, HttpSendParams, http_send, http_send_error},
    rfc3986::{
        path::{HttpUrlBuildError, http_url_build},
        query::HttpQuerySerializeError,
        redact::HttpUrlLog,
    },
    rfc9110::{request::HttpRequest, response::HttpResponse, send::HttpRedirect},
    rfc9112::send::Http11SendError,
};
use log::{debug, trace};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::Value;
use url::Url;

/// Base URL of the Google Tasks REST API v1.
pub const GTASKS_API_BASE: &str = "https://tasks.googleapis.com/tasks/v1/";

/// Errors that can occur during a Google Tasks exchange.
pub enum GtasksSendError {
    /// The HTTP exchange failed: the connection could not open
    /// ([`HttpSendError::Connect`]), was lost ([`HttpSendError::Net`]),
    /// or the response could not be read; or the request was refused
    /// before any byte of it was sent ([`HttpSendError::is_refused`]),
    /// its head apart, which fails with [`Self::InvalidRequest`].
    Send(HttpSendError),
    /// The request body could not be serialized to JSON.
    SerializeRequest(serde_json::Error),
    /// The 2xx response body could not be parsed as JSON.
    ParseResponse(serde_json::Error),
    /// The request URL could not be built.
    ParseUrl(url::ParseError),
    /// The request was refused before being sent.
    InvalidRequest(String),
    /// Tasks returned a non-2xx status with its error envelope.
    Api(Box<GtasksApiError>),
    /// The server answered with a redirect, to this URL, which is never
    /// followed.
    UnexpectedRedirect(Url),
}

impl GtasksSendError {
    /// Returns the API error when Tasks answered with a non-2xx status.
    pub fn api(&self) -> Option<&GtasksApiError> {
        match self {
            Self::Api(err) => Some(err.as_ref()),
            _ => None,
        }
    }

    /// The HTTP exchange failure: the connection could not be opened
    /// ([`HttpSendError::Connect`]), failed once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for every other variant, and for a request refused before
    /// any byte of it was sent ([`HttpSendError::is_refused`]), which
    /// fails the same way when sent again: io-http's
    /// [`http_send_error`] over the source chain.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        http_send_error(self)
    }

    /// Returns the HTTP status code when the error is an API error.
    pub fn status(&self) -> Option<u16> {
        self.api().map(|err| err.status)
    }

    /// Returns how long the server asked to wait before a retry
    /// ([`GtasksApiError::retry_after`]).
    pub fn retry_after(&self) -> Option<Duration> {
        self.api().and_then(|err| err.retry_after)
    }

    /// Whether the error is an API error worth retrying later
    /// ([`GtasksApiError::is_retryable`]).
    pub fn is_retryable(&self) -> bool {
        self.api().is_some_and(GtasksApiError::is_retryable)
    }

    /// Whether the error is a rate limit answer
    /// ([`GtasksApiError::is_rate_limited`]).
    pub fn is_rate_limited(&self) -> bool {
        self.api().is_some_and(GtasksApiError::is_rate_limited)
    }

    /// Whether the target of the request does not exist (404).
    pub fn is_not_found(&self) -> bool {
        self.status() == Some(404)
    }

    /// Whether the error is a failed entity tag guard (412), meaning
    /// the task moved since the etag the write carried was read.
    ///
    /// A PUT or a DELETE lost with a reused connection is never sent again
    /// by io-http's layer: it fails with the network error that lost it,
    /// written once, since its first attempt may have landed. A caller
    /// sending it again after such a loss reads a 412 from its own landed
    /// write, which moved the etag the second carries: read the task again
    /// before sending the write again.
    pub fn is_precondition_failed(&self) -> bool {
        matches!(self.status(), Some(412))
    }
}

impl fmt::Display for GtasksSendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(_) => write!(f, "Tasks HTTP request failed"),
            Self::SerializeRequest(_) => write!(f, "Tasks request serialization failed"),
            Self::ParseResponse(_) => write!(f, "Tasks response parsing failed"),
            Self::ParseUrl(_) => write!(f, "Tasks URL parsing failed"),
            Self::InvalidRequest(reason) => write!(f, "Invalid Tasks request: {reason}"),
            Self::Api(err) => fmt::Display::fmt(err, f),
            Self::UnexpectedRedirect(url) => {
                let url = HttpUrlLog(url.as_str());
                write!(f, "Tasks server returned an unexpected redirect to {url}")
            }
        }
    }
}

impl core::error::Error for GtasksSendError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Send(err) => Some(err),
            Self::SerializeRequest(err) | Self::ParseResponse(err) => Some(err),
            Self::ParseUrl(err) => Some(err),
            Self::Api(err) => err.source(),
            Self::InvalidRequest(_) | Self::UnexpectedRedirect(_) => None,
        }
    }
}

impl From<HttpSendError> for GtasksSendError {
    fn from(err: HttpSendError) -> Self {
        Self::Send(err)
    }
}

impl From<url::ParseError> for GtasksSendError {
    fn from(err: url::ParseError) -> Self {
        Self::ParseUrl(err)
    }
}

impl From<HttpQuerySerializeError> for GtasksSendError {
    fn from(err: HttpQuerySerializeError) -> Self {
        Self::InvalidRequest(err.to_string())
    }
}

impl fmt::Debug for GtasksSendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => f.debug_tuple("Send").field(err).finish(),
            Self::SerializeRequest(err) => f.debug_tuple("SerializeRequest").field(err).finish(),
            Self::ParseResponse(err) => f.debug_tuple("ParseResponse").field(err).finish(),
            Self::ParseUrl(err) => f.debug_tuple("ParseUrl").field(err).finish(),
            Self::InvalidRequest(reason) => f.debug_tuple("InvalidRequest").field(reason).finish(),
            Self::Api(err) => f.debug_tuple("Api").field(err).finish(),
            Self::UnexpectedRedirect(url) => {
                let url = HttpUrlLog(url.as_str());
                f.debug_tuple("UnexpectedRedirect").field(&url).finish()
            }
        }
    }
}

/// The Tasks error envelope, read from a non-2xx answer.
///
/// Beside its code and message, the envelope lists reasons in
/// `errors[]` and `details[]` and a canonical `status`: they are kept
/// so callers match on codes rather than on the message text.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct GtasksApiError {
    /// The effective status code: `error.code` when present, the HTTP
    /// status otherwise.
    pub status: u16,
    /// The error message, from the envelope or the raw body.
    pub message: String,
    /// The reasons of `error.errors[]`, in order, such as `notFound`,
    /// `rateLimitExceeded`, `quotaExceeded` or `conditionNotMet`.
    pub reasons: Vec<String>,
    /// The canonical status of `error.status`, such as `NOT_FOUND`,
    /// `PERMISSION_DENIED` or `RESOURCE_EXHAUSTED`.
    pub google_status: Option<String>,
    /// The reasons of `error.details[]` (`google.rpc.ErrorInfo`), such
    /// as `RATE_LIMIT_EXCEEDED`.
    pub detail_reasons: Vec<String>,
    /// How long the server asked to wait before a retry: the
    /// `Retry-After` header in its seconds form, else the delay of
    /// `error.details[]` (`google.rpc.RetryInfo`).
    pub retry_after: Option<Duration>,
    /// The method of the refused request, as sent: [`gtasks_send`] fills
    /// it in, [`Self::parse`] leaves it empty.
    pub method: String,
}

impl GtasksApiError {
    /// Reads the Tasks error envelope out of a non-2xx body, falling
    /// back to the raw body as message.
    ///
    /// The body does not tell the `Retry-After` header nor the method of
    /// the request: the exchange fills them in.
    pub fn parse(http_status: u16, body: &[u8]) -> Self {
        let (status, message) = parse_api_error(http_status, body);
        let mut err = Self {
            status,
            message,
            ..Default::default()
        };

        if let Ok(envelope) = serde_json::from_slice::<ErrorEnvelope>(body) {
            let error = envelope.error;
            err.reasons = error.errors.into_iter().filter_map(|e| e.reason).collect();
            err.google_status = error.status;
            err.retry_after = error
                .details
                .iter()
                .find_map(|d| d.retry_delay.as_ref()?.as_str().and_then(parse_delay));
            err.detail_reasons = error.details.into_iter().filter_map(|d| d.reason).collect();
        }

        err
    }

    /// Whether `reason` is one of [`Self::reasons`] or
    /// [`Self::detail_reasons`].
    pub fn has_reason(&self, reason: &str) -> bool {
        self.reasons
            .iter()
            .chain(&self.detail_reasons)
            .any(|r| r == reason)
    }

    /// Whether Google throttled the request: a 429, a
    /// `RESOURCE_EXHAUSTED` status, or a 403 whose reason is
    /// `rateLimitExceeded`, `userRateLimitExceeded`, `quotaExceeded` or
    /// `RATE_LIMIT_EXCEEDED`.
    ///
    /// The daily quota (`dailyLimitExceeded`) is not a rate limit:
    /// waiting a minute does not lift it.
    pub fn is_rate_limited(&self) -> bool {
        if self.status == 429 || self.google_status.as_deref() == Some("RESOURCE_EXHAUSTED") {
            return true;
        }

        self.status == 403
            && [
                "rateLimitExceeded",
                "userRateLimitExceeded",
                "quotaExceeded",
                "RATE_LIMIT_EXCEEDED",
            ]
            .iter()
            .any(|reason| self.has_reason(reason))
    }

    /// Whether the request is worth sending again later: rate limited
    /// ([`Self::is_rate_limited`]), whatever its method, since Google
    /// took none of it; or a transient 5xx (500, 502, 503, 504) to a safe
    /// method (GET, HEAD, OPTIONS, TRACE).
    ///
    /// A write answered by a 5xx may have landed, so it is not worth
    /// sending again as it is: read the resource again first. An error
    /// whose [`Self::method`] is empty, built by [`Self::parse`], reads
    /// as a write.
    pub fn is_retryable(&self) -> bool {
        let transient = matches!(self.status, 500 | 502 | 503 | 504);
        let safe = matches!(self.method.as_str(), "GET" | "HEAD" | "OPTIONS" | "TRACE");

        self.is_rate_limited() || (transient && safe)
    }

    /// Whether the target of the request does not exist (404).
    pub fn is_not_found(&self) -> bool {
        self.status == 404
    }
}

impl fmt::Display for GtasksApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            status, message, ..
        } = self;

        write!(f, "Tasks API returned HTTP {status}: {message}")
    }
}

impl core::error::Error for GtasksApiError {}

/// The Tasks API URL of `segments` under [`GTASKS_API_BASE`], each one
/// percent-encoded as a single path segment, so that an identifier can
/// never read as a path separator, a query or a fragment.
///
/// A segment the URL would drop or resolve names no resource and is
/// refused: an empty one, `.`, `..`, or one holding a tab or a line
/// break.
pub fn gtasks_api_url(segments: &[&str]) -> Result<Url, GtasksSendError> {
    http_url_build(GTASKS_API_BASE, segments).map_err(|err| match err {
        HttpUrlBuildError::InvalidBaseUrl(err, _) => GtasksSendError::ParseUrl(err),
        HttpUrlBuildError::InvalidSegment(segment) => {
            let reason = alloc::format!("path segment {segment:?} would not reach the server");
            GtasksSendError::InvalidRequest(reason)
        }
    })
}

/// Unit marker deserialized from empty 2xx bodies (delete, clear).
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct GtasksNoResponse;

impl<'de> Deserialize<'de> for GtasksNoResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let _ = serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self)
    }
}

/// Builds an authorized, bodiless Tasks request: `method` on `url`,
/// accepting JSON.
///
/// An `Authorization` value holding a control character is refused.
pub fn gtasks_request(
    http_auth: &SecretString,
    method: &str,
    url: Url,
) -> Result<HttpRequest, GtasksSendError> {
    gtasks_request_with(http_auth, method, url, None, Vec::new(), None)
}

/// Builds an authorized Tasks request: `method` on `url` with `body` as
/// JSON, guarded by `if_match` when given.
///
/// The body is serialized first, then the header values checked as
/// [`gtasks_request_with`] does.
pub fn gtasks_request_json<B: Serialize + ?Sized>(
    http_auth: &SecretString,
    method: &str,
    url: Url,
    body: &B,
    if_match: Option<&str>,
) -> Result<HttpRequest, GtasksSendError> {
    let body = serde_json::to_vec(body).map_err(GtasksSendError::SerializeRequest)?;
    let content_type = Some("application/json");
    gtasks_request_with(http_auth, method, url, content_type, body, if_match)
}

/// Builds an authorized Tasks request: `method` on `url`, accepting JSON,
/// carrying `body` under `content_type` when given, and guarded by an
/// entity tag when `if_match` is given.
///
/// The guard rides as an `If-Match` header carrying the etag a read
/// returned, so the write only lands while the resource has not moved
/// underneath it; a stale tag comes back as HTTP 412. An absent guard
/// overwrites unconditionally. Task writes honour it, task list writes
/// ignore it.
///
/// An `Authorization` value or a guard holding a control character is
/// refused: it would end the header line it rides on. The error names
/// the header, never its value. `method` and `content_type` are not
/// checked here: only the host's serialiser (io-http's) refuses a method
/// that is not a token or a content type holding a CR, a LF or a NUL, so
/// a host with an HTTP stack of its own checks them itself.
pub fn gtasks_request_with(
    http_auth: &SecretString,
    method: &str,
    url: Url,
    content_type: Option<&str>,
    body: Vec<u8>,
    if_match: Option<&str>,
) -> Result<HttpRequest, GtasksSendError> {
    let authorization = gtasks_authorization(http_auth)?;

    if if_match.is_some_and(|tag| tag.contains(|c: char| c.is_ascii_control())) {
        let reason = "entity tag holds a control character";
        return Err(GtasksSendError::InvalidRequest(reason.into()));
    }

    debug!("prepare request to send");
    trace!("method: {method}");
    trace!("url: {}", HttpUrlLog(url.as_str()));
    trace!("if_match: {if_match:?}");

    let mut request = HttpRequest::get(url)
        .header("Accept", "application/json")
        .header("Authorization", authorization)
        .body(body);

    if let Some(content_type) = content_type {
        request = request.header("Content-Type", content_type);
    }

    if let Some(if_match) = if_match {
        request = request.header("If-Match", if_match);
    }

    request.method = method.into();

    Ok(request)
}

/// Sends `request` with one [`HttpSend`] and parses its 2xx JSON body
/// into `T`.
///
/// An empty 2xx body (a delete, a clear) reads as `{}`:
/// [`GtasksNoResponse`] ignores it and struct responses fall back to
/// their `#[serde(default)]` fields, where `null` would fail every struct
/// response with "invalid type: null".
///
/// A redirect fails with [`GtasksSendError::UnexpectedRedirect`], any
/// other non-2xx status with [`GtasksSendError::Api`], its delay taken
/// from the `Retry-After` header first. A head the host refuses to
/// serialise fails with [`GtasksSendError::InvalidRequest`], as one
/// refused before it is asked.
pub async fn gtasks_send<V, T>(io: Io<V>, request: HttpRequest) -> Result<T, GtasksSendError>
where
    V: Yields<HttpSend>,
    T: DeserializeOwned,
{
    let HttpResponse { body, .. } = gtasks_exchange(io, request).await?;

    let body = if body.is_empty() {
        b"{}".as_slice()
    } else {
        body.as_slice()
    };

    serde_json::from_slice(body).map_err(GtasksSendError::ParseResponse)
}

/// Sends `request` with one [`HttpSend`] and gives its 2xx response.
async fn gtasks_exchange<V: Yields<HttpSend>>(
    io: Io<V>,
    request: HttpRequest,
) -> Result<HttpResponse, GtasksSendError> {
    let url = request.url.clone();
    let method = request.method.clone();

    debug!("send tasks request");
    trace!("url: {}", HttpUrlLog(url.as_str()));

    let response = match http_send(io, HttpSendParams::new(request)).await {
        Ok(response) => response,
        Err(HttpSendError::Send(Http11SendError::InvalidRequest(err))) => {
            return Err(GtasksSendError::InvalidRequest(err.to_string()));
        }
        Err(err) => return Err(err.into()),
    };

    if let Some(redirect) = HttpRedirect::from_response(&url, &response) {
        return Err(GtasksSendError::UnexpectedRedirect(redirect.url));
    }

    if !response.status.is_success() {
        let mut err = GtasksApiError::parse(*response.status, &response.body);
        let delay = response.header("retry-after").and_then(parse_delay);

        err.retry_after = delay.or(err.retry_after);
        err.method = method;

        return Err(GtasksSendError::Api(Box::new(err)));
    }

    Ok(response)
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: Option<u16>,
    message: Option<String>,
    #[serde(default)]
    errors: Vec<ErrorItem>,
    status: Option<String>,
    #[serde(default)]
    details: Vec<ErrorItem>,
}

/// An item of `error.errors[]` or `error.details[]`, of which only the
/// reason and the retry delay are kept.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorItem {
    reason: Option<String>,
    /// Read loosely, so that an unexpected shape cannot fail the
    /// envelope.
    retry_delay: Option<Value>,
}

/// Parses the Tasks JSON error envelope, falling back to the raw body;
/// returns the effective status code and message.
pub fn parse_api_error(http_status: u16, body: &[u8]) -> (u16, String) {
    if let Ok(envelope) = serde_json::from_slice::<ErrorEnvelope>(body) {
        let status = envelope.error.code.unwrap_or(http_status);
        let message = envelope
            .error
            .message
            .filter(|message| !message.trim().is_empty())
            .unwrap_or_else(|| String::from("unknown Tasks API error"));
        return (status, message);
    }

    let message = String::from_utf8_lossy(body).trim().to_string();

    if message.is_empty() {
        (http_status, String::from("unknown Tasks API error"))
    } else {
        (http_status, message)
    }
}

/// Reads a delay in seconds: the `Retry-After` header (`120`) or the
/// `retryDelay` of the envelope (`1.5s`). A date reads as none.
fn parse_delay(value: &str) -> Option<Duration> {
    let value = value.trim();
    let value = value.strip_suffix('s').unwrap_or(value);
    let (secs, frac) = value.split_once('.').unwrap_or((value, ""));

    if secs.is_empty() || !secs.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }

    let secs = secs.parse().ok()?;
    let nanos = frac.bytes().chain([b'0'; 9]).take(9);
    let nanos = nanos.fold(0, |nanos, digit| nanos * 10 + u32::from(digit - b'0'));

    Some(Duration::new(secs, nanos))
}

/// The `Authorization` header value `http_auth` exposes, refused when it
/// holds a control character.
fn gtasks_authorization(http_auth: &SecretString) -> Result<String, GtasksSendError> {
    let authorization = http_auth.expose_secret().to_string();

    if authorization.chars().any(char::is_control) {
        let message = "Authorization header value holds a control character";
        return Err(GtasksSendError::InvalidRequest(message.to_string()));
    }

    Ok(authorization)
}
