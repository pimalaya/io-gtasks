---
cairn: log
change: coroutine-v2
landed: 2026-12-06
---

# io-gtasks on io-free

The crate left its own state machines (`GtasksCoroutine::resume`, `GtasksYield::WantsRead/WantsWrite`, `gtasks_try!`) over io-http 0.9's `Http11Send` for io-free, per the owner's rulings of 2026-12-05 evening (io-free cairn/changes/family-migration) and born aligned with those of 2026-12-06 (io-free cairn/changes/family-alignment).

**The coroutines.** The 14 methods are plain `async fn`s taking `Io<V>`, the `Authorization` header value as a `&SecretString`, then the arguments of master's `new`, bounded by `Yields<HttpSend>` only, named Domain-Target-Verb with a singular target: `gtasks_tasklist_*` for task lists, `gtasks_task_*` for tasks, `gtasks_task_list` and `gtasks_task_clear` for the collection-level methods; the list parameters are `GtasksTasklistListParams` and `GtasksTaskListParams`. One exchange, `gtasks_send`, sends what `gtasks_request`, `gtasks_request_json` or `gtasks_request_with` built (`gtasks_api_url` made public for the passthrough) and parses the 2xx body or the Tasks error envelope. `GtasksSendOutput` and every `keep_alive`, `GtasksApiError`'s included, are gone: connections are the host's.

**Redirects.** A redirect comes back as a value (`HttpRedirect::from_response`) and fails with `UnexpectedRedirect(url)`, the URL printed redacted through `HttpUrlLog` by the message and a hand-written `Debug`. A 3xx without a usable location fails as `Api(status)`, as it did on master; the one change is a 300, 304, 305 or 306 carrying a location, which master failed with `UnexpectedRedirect`.

**Requests refused before anything is asked.** The `Authorization` value is checked for every control character (CR, LF, NUL, tab and DEL included) where the request is built, the etag for an ASCII control character; a method or a header name that is not a token, refused by io-http's serialiser, reads as `InvalidRequest`, no byte written. Master refused CR, LF and NUL only, through `Http11Send`.

**Logs.** Request bodies (a task, a task list) are no longer logged. The URL logs through `HttpUrlLog`, its query keys showing and its values redacted, where master logged the scheme, host and path only; the list and move coroutines still trace their params at start, page tokens and `updatedMin` included.

**The client.** `GtasksClient`/`GtasksClientAsync`, written once by `gtasks_client_methods!` under `client` (no std, no pimalaya-stream), every method a Target_Verb default over `run` and `http_auth`, plus `raw`; `GtasksClientError` with `Send`, `Transport` and `http_send_error`. `GtasksClientStd` and `GtasksClientStdOptions` under `std` wrap io-http's `HttpClientStd`: one connection per origin, 60 s reads, `http/1.1` offered by default, a redacting `Debug`. Its layer resends an idempotent request once when a reused connection fails before any byte of the response, where master never resent; the client spec says what a resent write that had landed reads as.

**Packaging.** The TLS features (`rustls-ring`, `rustls-aws`, `native-tls`, `vendored`) and `anyhow` go: the application enables a provider on pimalaya-stream; `default` is `client` and `std`. io-free, io-http, io-oauth (dev) and pimalaya-stream come by `[patch.crates-io]` git pins on their `coroutine-v2` branches; the live CI job runs with `--features ical` alone.

**Capabilities moved.** api: ADDED "Every method is an async fn asking HttpSend", "Names take a singular target", "Request bodies are never logged", "The trace log redacts the URL"; MODIFIED "One method, one exchange", "A request that would split is refused", "An API error keeps what a caller backs off on", plus the coroutine names and "before any request is asked" in "Path segments are encoded one by one" and "Task writes take an etag guard"; REMOVED "The trace log leaves the query out". client, a new capability (cairn/spec/client.md): "The client trait pair runs coroutines over Http", "A host never follows a redirect", "The std client keeps one connection per origin". ical and sync did not move.

**Review.** The controller's fresh review of the port ran before landing; tasks.md does not itemise its findings, so none are listed here.

**Verified.** Master's 82 unit and integration tests snapshotted with `--all-features`: 78 kept under their names, every assertion on written bytes kept through io-http's real layer; `reports_whether_a_refusal_leaves_the_connection_reusable` renamed `reads_a_refusal_the_same_whatever_the_connection`; `reports_a_reusable_connection`, `reports_a_closed_connection` and `swaps_its_stream` removed, outputs carrying no `keep_alive` and the std client holding no stream. Added: the exchange tests of src/v1/send.rs (`request_is_asked_as_built`, `redirect_returns_unexpected_redirect`, `redirect_without_location_returns_api_error`, `token_holding_a_control_character_is_refused`, `head_refused_by_the_host_is_an_invalid_request` among them), the trait-pair tests of src/v1/client.rs, `refuses_a_method_that_is_not_a_token` through the real layer, and `std_client_runs_raw_over_loopback` and `std_client_connect_failure_is_a_send_error`, which run `GtasksClientStd::run` against a loopback server. The live tests of tests/google.rs compile against the trait pair and were not run. `[[test]]` entries declare the feature each suite needs, so `--no-default-features --all-targets` builds.

**Left open.**
- Owner: the naming of the task list target (`tasklist`, one word, beside the resource type `GtasksTaskList`) and `gtasks_task_clear` for `tasks.clear`, a collection-level method under the singular target.
- The no_std check of `--no-default-features --features client` was built for the host target only, no bare-metal target.
- Master's `//` comments in files the port did not rewrite: src/v1/field.rs (one), src/v1/rest/tasks/ical.rs (four), tests/query.rs (three).
- The Android app, the crate's only consumer, moves in wave 4.
