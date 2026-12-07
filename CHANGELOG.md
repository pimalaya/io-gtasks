# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- **BREAKING**: Ported the crate onto [io-free](https://github.com/pimalaya/io-free) and io-http's exchange request. Every coroutine is now an `async fn(io, http_auth, ..)` asking io-http's `HttpSend` of its host, bound by `Yields<HttpSend>` only, in place of `GtasksCoroutine::resume` with the `WantsRead` and `WantsWrite` yields; its other arguments are those of the 0.3.0 `new`. The `coroutine` module, `GtasksCoroutine`, `GtasksCoroutineState`, `GtasksYield` and `gtasks_try!` are gone. A host answers the requests with io-http's layer, or with an HTTP stack of its own; every request carries the default `NetProfile`, which a host serving several backends stamps (`HttpYield::set_profile`).
- **BREAKING**: Renamed the coroutines with a singular target, a task list being the one-word target `tasklist`: `GtasksTaskListsList` is `gtasks_tasklist_list`, `GtasksTaskListGet` `gtasks_tasklist_get`, `GtasksTaskListInsert` `gtasks_tasklist_insert`, `GtasksTaskListUpdate` `gtasks_tasklist_update`, `GtasksTaskListPatch` `gtasks_tasklist_patch`, `GtasksTaskListDelete` `gtasks_tasklist_delete`, `GtasksTasksList` `gtasks_task_list`, `GtasksTaskGet` `gtasks_task_get`, `GtasksTaskInsert` `gtasks_task_insert`, `GtasksTaskUpdate` `gtasks_task_update`, `GtasksTaskPatch` `gtasks_task_patch`, `GtasksTaskDelete` `gtasks_task_delete`, `GtasksTaskMove` `gtasks_task_move` and `GtasksTasksClear` `gtasks_task_clear`. `GtasksTaskListsListParams` is `GtasksTasklistListParams` and `GtasksTasksListParams` is `GtasksTaskListParams`; the resource types keep their names.
- **BREAKING**: Dropped `keep_alive` from the outputs: connections are the host's. Every coroutine returns its parsed response, `GtasksSendOutput` is gone, and so is `GtasksApiError::keep_alive`.
- **BREAKING**: Changed the credential to the whole `Authorization` header value, held as a `SecretString`, as across the family: every coroutine takes `http_auth: &SecretString` in place of `auth: &HttpAuthBearer`. Write `&SecretString::from(format!("Bearer {token}"))`. A value holding a control character (CR, LF, NUL, tab, DEL) is refused with `InvalidRequest` before anything is asked, where 0.3.0 refused CR, LF and NUL only.
- **BREAKING**: Replaced `GtasksSend` with one exchange, `gtasks_send(io, request)`, and the request builders `gtasks_request(http_auth, method, url)`, `gtasks_request_json(http_auth, method, url, body, if_match)` and `gtasks_request_with(http_auth, method, url, content_type, body, if_match)`, in place of `GtasksSend::get`, `delete`, `delete_if_match`, `post_empty`, `post_json`, `put_json`, `put_json_if_match`, `patch_json`, `patch_json_if_match`, `with_method` and `with_guard`. No request sets `Host` by hand any more: the host's serialiser writes it from the URL.
- **BREAKING**: Changed `GtasksSendError::Send` to embed io-http's `HttpSendError` (`Connect` before any byte was written, `Net` once the exchange started, `Send` for what the exchange read, or a request refused before it was sent, which `HttpSendError::is_refused` tells) in place of `Http11SendError`; a method or a header name the host's serialiser refuses still fails with `InvalidRequest`. `UnexpectedRedirect` carries the URL the redirect names.
- **BREAKING**: Stopped reading a 300, 304, 305 or 306 carrying a location as a redirect: it fails as its status, `Api(status)`, in place of `UnexpectedRedirect`. Only a 301, 302, 303, 307 or 308 carrying a location redirects (io-http's `HttpRedirect::from_response`); a 3xx without a usable location fails as `Api(status)`, as before.
- **BREAKING**: Replaced the blocking client with the `GtasksClient` and `GtasksClientAsync` trait pair, every method a default over `run` and `http_auth` (`GtasksClientAsync` requiring `Send` only, its futures `Send`), and `GtasksClientStd` implements it over io-http's `HttpClientStd` on pimalaya-stream's `NetHost`, one connection kept per origin. The methods are named Target_Verb with a singular target: `tasklists_list` is `tasklist_list`, `tasks_list` is `task_list`, `tasks_clear` is `task_clear`, the others keep their names. Methods return the parsed response. `GtasksClientStd::new(http_auth: SecretString, opts)` takes no stream; `connect`, `set_stream`, `run` on the struct, the `stream` and `auth` fields and the `GtasksStream` trait are gone, the `http_auth` field holding the credential. `GtasksClientStdError` is renamed `GtasksClientError`, with `Send` and `Transport` (a failure of an implementor's own transport).
- **BREAKING**: Renamed `GtasksClientStdConnectOptions` to `GtasksClientStdOptions`, the client having no `connect`, adding `proxy` and `read_timeout`, 60 s by default (io-http's `HTTP_READ_TIMEOUT`, the family's deadline; `connect` set 30 s on its stream before), bounding the connect, the TLS handshake and each write too.
- **BREAKING**: Renamed `GtasksClientStdOptions` to `GtasksClientOptions`: it holds pimalaya-stream's `Tls` and `Proxy`, no blocking runtime, so a future async client takes it too. Split `v1::client` by concern, with no re-export: the trait pair and `IO` stay in `v1::client`, `GtasksClientError` moves to `v1::client::error`, `GtasksClientStd` to `v1::client::std`, and `GtasksClientOptions` to `v1::client::connect`, beside the new `GTASKS_READ_TIMEOUT` (60 s, io-http's own), behind a new `connect` feature (pimalaya-stream with `std`, without `net`), which `std` implies.
- Changed `GtasksClientStd` to resend a request of a safe method (GET) once on a new connection when a reused one fails before any byte of the response, io-http's layer policy; before, nothing was resent. A write (PUT, PATCH, POST, DELETE) lost that way is written once and fails with the network error that lost it, which `GtasksClientError::http_send_error` finds. Its first attempt may have landed: read the task again before sending it again, since a guarded `task_update` or `task_delete` would then fail with 412 (or 404 for a delete), the caller's own write having moved the etag.
- **BREAKING**: Removed the `rustls-ring`, `rustls-aws`, `native-tls` and `vendored` features, and the `anyhow` dependency: an application picks its TLS provider on pimalaya-stream. `default` is now `["client", "std"]`; `client` pulls io-free and secrecy and builds the trait pair with no std, `std` pulls io-http's `std` and pimalaya-stream with `net`.
- Redacted the URLs the crate logs, and the target of `GtasksSendError::UnexpectedRedirect` in its message and its `Debug`: they show through io-http's `HttpUrlLog`: the userinfo marked `[REDACTED]@`, the query values redacted behind their keys, no fragment. 0.3.0 logged the scheme, host and path only.
- Stopped logging the task or the task list the coroutines send.
- **BREAKING**: Wrote every error by hand: the crate no longer depends on thiserror, and no error message repeats the message of the error it wraps, which `source()` alone returns, so a caller prints the whole cause by walking the source chain. `GtasksSendError::Send`, `SerializeRequest`, `ParseResponse` and `ParseUrl`, and `GtasksTaskIcalError::Parse` (now "Parse iCalendar"), no longer print their cause; `GtasksSendError::Api` and both `GtasksClientError` variants stay transparent.
- **BREAKING**: Changed `GtasksApiError::is_retryable`, and `GtasksSendError::is_retryable` with it, to key a 5xx on the request's method, which the new `GtasksApiError::method` holds: a 5xx (500, 502, 503, 504) is worth sending again only to a safe method (GET, HEAD, OPTIONS, TRACE), since a write answered by one may have landed, while a rate limit stays worth it whatever the method. An error built by `GtasksApiError::parse` carries no method and reads as a write.
- Raised the minimum supported Rust version from 1.89 to 1.92, the family's single MSRV, the threshold io-imap's and io-smtp's async clients need.
- **BREAKING**: Removed the `v1::query` module (`append_query_pairs`, `to_query_pairs`, `is_false`, `GtasksQueryError`): the parameter structs serialize through io-http's `rfc3986::query` (`http_query_append`, `http_query_serialize`, `http_query_is_false`, `HttpQuerySerializeError`), which `client` turns on with io-http's `serde` feature. No URL changed.
- Changed `gtasks_tasklist_list`, `gtasks_task_list` and `gtasks_task_move` to fail with `GtasksSendError::InvalidRequest` on parameters the query serializer refuses, where the request went out with no query. No parameter struct of the crate holds such a value today.

### Added

- Added `GtasksClient::raw` and `GtasksClientAsync::raw`, the passthrough: it sends a request built with `gtasks_request` as it is and parses the 2xx body into the type asked.
- Added `gtasks_api_url`, building a Tasks API URL from path segments, each percent-encoded on its own.
- Added `GtasksClientStd::http`, the HTTP client underneath, and `GtasksClientStd::default_alpn`, the ALPN list a Tasks TLS handshake offers (`["http/1.1"]`).
- Added `v1::client::IO`, the vocabulary token every client method runs with.
- Added `GtasksClientError::http_send_error`, the `HttpSendError` an exchange failed with, found through the source chain, `None` for a request refused before any byte of it was sent.
- Added `From<HttpQuerySerializeError> for GtasksSendError`, giving `InvalidRequest`.

## [0.3.0] - 2026-11-21

### Changed

- Moved to io-http 0.9; `client` enables `io-http/client`.
- **BREAKING**: Renamed the `client` feature, which gated the blocking client, to `std`.

  A consumer naming it moves to the new name:

  ```toml
  # before
  io-gtasks = { version = "0.2", default-features = false, features = ["client"] }
  # after
  io-gtasks = { version = "0.3", default-features = false, features = ["std"] }
  ```

- **BREAKING**: Changed the `client` feature to gate the coroutines (`coroutine`, `v1::send`, `v1::query` and every method submodule of `v1::rest`) and the io-http, log, serde_json, thiserror and url dependencies.

  It is on by default and implied by `std` and the TLS features. A consumer turning default features off to drive the coroutines itself adds it:

  ```toml
  # before
  io-gtasks = { version = "0.2", default-features = false }
  # after
  io-gtasks = { version = "0.3", default-features = false, features = ["client"] }
  ```

  The resource types of `v1::rest` and the `v1::field` tri-state stay compiled without it, and so does the `ical` projection.

## [0.2.1] - 2026-11-16

### Changed

- Changed the jiff dependency to 1 and ical-rs to 0.7.1, behind the `ical` feature.

## [0.2.0] - 2026-11-16

### Changed

- **BREAKING**: Changed the pimalaya-stream dependency to 0.4.

  Its `tls::Tls`, the `tls` field of `GtasksClientStdConnectOptions`, moved the trusted certificate from `cert` to `server`, and gained `client`, the certificate presented when the server asks for one (mutual TLS).

- **BREAKING**: Changed the io-http dependency to 0.8.

  Its `HttpAuthBearer` is the credential every coroutine and `GtasksClientStd` take.

## [0.1.0] - 2026-11-13

### Added

- Added the I/O-free coroutines for the whole Google Tasks API v1: task lists and tasks.

  They build on io-http 0.7, whose `HttpAuthBearer` carries the access token.
- Added `GtasksField`, the tri-state of the writable task and task list fields.

  An unset field stays out of a write, a null one clears the stored value.
- Added an optional `If-Match` guard to task update, patch and delete.

  `GtasksSendError::is_precondition_failed` recognises the 412 a stale tag returns.
- Added `GtasksApiError`, the error envelope of a non-2xx answer.

  It keeps the reasons, the canonical status, the delay the server asked to wait and whether the connection can be reused.
- Added `GtasksSendError::InvalidRequest`, the refusal of a request before it is sent.

  It covers an id the path would drop (empty, `.`, `..`, or holding a tab or a line break), an etag holding a control character, and a method or a header that would add a line to the request, such as a token holding a line break.
- Added `GtasksTaskStatus::Unknown`, the fallback of a status the crate does not know.

  It reads without failing the response and stays out of every write.
- Added `GtasksTask::to_ical` and `GtasksTask::from_ical` behind the `ical` feature.

  The VTODO read back is a patch of the fields the projection maps, clearing what the document dropped.
- Added `GtasksClientStd`, a std blocking client behind the `client` feature.

[unreleased]: https://github.com/pimalaya/io-gtasks/compare/v0.3.0..HEAD
[0.3.0]: https://github.com/pimalaya/io-gtasks/compare/v0.2.1..v0.3.0
[0.2.1]: https://github.com/pimalaya/io-gtasks/compare/v0.2.0..v0.2.1
[0.2.0]: https://github.com/pimalaya/io-gtasks/compare/v0.1.0..v0.2.0
[0.1.0]: https://github.com/pimalaya/io-gtasks/compare/root..v0.1.0
