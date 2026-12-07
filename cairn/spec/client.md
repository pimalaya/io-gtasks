---
cairn: spec
capability: client
status: current
---

# The client

Behind the `client` feature, the `GtasksClient` and `GtasksClientAsync` trait pair runs the coroutines of the api capability over a host the application implements; behind `std`, `GtasksClientStd` is a ready host over pimalaya-stream, built from the runtime-free `GtasksClientOptions` (`connect`). This file states the contract both keep.

### Requirement: The client trait pair runs coroutines over Http
`GtasksClient` and `GtasksClientAsync`, `GtasksClientError` and `IO` SHALL build under the `client` feature with no std, pulling neither pimalaya-stream nor `rand`. Each trait SHALL require `run`, running a coroutine over io-http's `Http` vocabulary, and `http_auth` (the whole `Authorization` header value, a `SecretString`), and SHALL give every method as a default over them, from one list expanded twice, named Target_Verb with a singular target (`tasklist_list`, `task_list`, `task_clear`), plus `raw`, which sends a request the caller built through `gtasks_send`; the async twin's futures SHALL be `Send`. `GtasksClientError::http_send_error` SHALL give the `HttpSendError` an exchange failed with, walking the source chain with io-http's `http_send_error`, `None` for a failure of the Tasks API's own and for a request refused before any byte of it was sent.

#### Scenario: A connection lost under a method
- GIVEN a client whose host fails the request with `Net(Eof)`
- WHEN `task_delete` runs
- THEN it fails with `Send(Send(Net(Eof)))` and `http_send_error` gives `Net(Eof)`

### Requirement: A host never follows a redirect
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. A coroutine for which a redirect belongs to the protocol asks io-http's `HttpRedirectDecide` first; no Tasks coroutine does. The docs of `GtasksClient` and `GtasksClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The std client keeps one connection per origin
`GtasksClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (`GTASKS_READ_TIMEOUT`, io-http's own), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GtasksClientStd::new` SHALL take the header value as a `SecretString` and `GtasksClientOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends a request of a safe method (GET) once on a new connection when a reused one fails before any byte of the response, io-http's family policy. A write lost that way (PUT, PATCH, POST, DELETE) SHALL fail with the network error that lost it, written once, which `GtasksClientError::http_send_error` finds: its first attempt may have landed, so the caller reads the resource again before sending it again. Sent again after a landed first attempt, a guarded `tasks.update` or `tasks.delete` would fail with 412 (or 404 for a delete), the caller's own write having moved the etag. The docs of `GtasksClientStd`, `GtasksClient` and `GtasksClientAsync` SHALL say so.

### Requirement: The client modules split by concern
`v1::client` SHALL hold the trait pair, the macro expanding them and `IO`; `v1::client::error` SHALL hold `GtasksClientError`; `v1::client::std` (`std` feature) SHALL hold `GtasksClientStd`; `v1::client::connect` (`connect` feature) SHALL hold `GtasksClientOptions` and `GTASKS_READ_TIMEOUT`, which need no runtime, so a future async client (client/tokio.rs beside client/std.rs) takes the same options. `connect` SHALL pull pimalaya-stream with `std` and without `net`, and `std` SHALL imply `connect`. No module SHALL re-export another's items.

#### Scenario: The options without a runtime
- GIVEN io-gtasks built with `--no-default-features --features connect`
- WHEN a caller builds `GtasksClientOptions::default()`
- THEN it compiles, pimalaya-stream's `net` off, and `read_timeout` is 60 s
