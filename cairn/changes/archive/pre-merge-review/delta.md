---
cairn: delta
change: pre-merge-review
---

## ADDED Requirements

### Requirement: An error message says its own level once
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `GtasksSendError::InvalidRequest`) MAY print it. A transparent variant (`GtasksSendError::Api`, both variants of `GtasksClientError`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `GtasksSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Tasks HTTP request failed", then io-http's "HTTP send failed: cannot connect", then the network error, no message repeating another

## MODIFIED Requirements

### Requirement: The std client keeps one connection per origin
`GtasksClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (io-http's `HTTP_READ_TIMEOUT`), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GtasksClientStd::new` SHALL take the header value as a `SecretString` and `GtasksClientStdOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends a request of a safe method (GET) once on a new connection when a reused one fails before any byte of the response, io-http's family policy. A write lost that way (PUT, PATCH, POST, DELETE) SHALL fail with the network error that lost it, written once, which `GtasksClientError::http_send_error` finds: its first attempt may have landed, so the caller reads the resource again before sending it again. Sent again after a landed first attempt, a guarded `tasks.update` or `tasks.delete` would fail with 412 (or 404 for a delete), the caller's own write having moved the etag. The docs of `GtasksClientStd`, `GtasksClient` and `GtasksClientAsync` SHALL say so.
### Requirement: An API error keeps what a caller backs off on
`GtasksSendError::Api` SHALL carry a boxed `GtasksApiError`: the effective status (`error.code`, else the HTTP status), the message, the reasons of `error.errors[]`, the canonical `error.status`, the reasons of `error.details[]`, the retry delay and the method of the request, as sent, which `GtasksApiError::parse`, reading a body alone, SHALL leave empty. It SHALL NOT carry whether the server allows reusing the connection: connections are the host's. The retry delay SHALL be the `Retry-After` header in its seconds form, else the `retryDelay` of the envelope; a `Retry-After` date SHALL read as no delay, since the core has no clock to subtract from. `is_rate_limited` SHALL hold for a 429, for a `RESOURCE_EXHAUSTED` status and for a 403 whose reason is `rateLimitExceeded`, `userRateLimitExceeded`, `quotaExceeded` or `RATE_LIMIT_EXCEEDED`, and SHALL NOT hold for `dailyLimitExceeded`. `is_retryable` SHALL hold for a rate limit whatever the method, Google having taken none of it, and for a 500, 502, 503 or 504 only when the method is safe (GET, HEAD, OPTIONS, TRACE): a write answered by a 5xx may have landed, and sent again could apply twice or read as a 404 or a 412; an empty method SHALL read as a write.

#### Scenario: A throttled listing
- GIVEN a 403 answer whose envelope lists the reason `rateLimitExceeded`, with the header `Retry-After: 120`
- WHEN the listing completes
- THEN the error is retryable, rate limited, and its retry delay is 120 seconds

#### Scenario: A deletion answered 503
- GIVEN `gtasks_task_delete` answered 503
- WHEN the caller asks `is_retryable`
- THEN it is false, while a `tasks.get` answered 503 and a deletion answered 429 are worth sending again

## REMOVED Requirements
