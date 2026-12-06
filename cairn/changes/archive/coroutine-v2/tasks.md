---
cairn: tasks
change: coroutine-v2
---

# Tasks

## A. Read and snapshot

- [x] Read the briefs, io-free's core, io-http's exchange, layer, client and `HttpUrlLog`, io-gmail's port (send.rs, client.rs, script.rs, tests/common.rs, its archived coroutine-v2 and family-alignment changes), io-jmap's script.rs, the family-migration and family-alignment rulings, io-gtasks' cairn/spec and src/
- [x] Snapshot master: 83 tests listed with `--all-features` (82 unit and integration, the 5 live tests of tests/google.rs among them, ignored; 1 doc test, `no_run`), clippy clean, `--no-default-features` and `--no-default-features --features client` building; CI runs pimalaya/nix's tests workflow, coverage, and the live Google job

## B. Core

- [x] `gtasks_send`, the one exchange (status, redirect as a value, `Retry-After`, a head refused by the host read as `InvalidRequest`), the request builders `gtasks_request`, `gtasks_request_json`, `gtasks_request_with` (the `Authorization` value and the etag checked for control characters), `gtasks_api_url` made public for the passthrough
- [x] The 14 method coroutines as `async fn`s, same arguments after `io` and `http_auth`, same logs but the request bodies
- [x] `GtasksSendError::UnexpectedRedirect(Url)` with a hand-written `Debug`, both printing through io-http's `HttpUrlLog`; `GtasksSendOutput` and `GtasksApiError::keep_alive` gone

## C. Client, tests, docs

- [x] `GtasksClient`/`GtasksClientAsync` written once by `gtasks_client_methods!` under `client`, plus `raw`; `GtasksClientError` with `Send`, `Transport` and `http_send_error`; `GtasksClientStd` and `GtasksClientStdOptions` under `std` over io-http's `HttpClientStd`, 60 s reads, `http/1.1` by default, redacting `Debug`
- [x] TLS features, `vendored` and `anyhow` removed; io-free, io-http, io-oauth (dev) and pimalaya-stream by git pins on `coroutine-v2`; the live CI job runs with `--features ical` alone, its TLS provider from the pimalaya-stream dev dependency
- [x] Scripted hosts: src/script.rs (unit tests, the family shape: `script`, `Run` with `requests()`, `wire()`, `decides()`, `send`, `ok`, `send_with`, `fail`, `decide`) and tests/common/mod.rs (`exchange` and `layered` through io-http's real layer over canned bytes, `refused`)
- [x] `[[test]]` entries declaring the feature each suite needs, so `--no-default-features --all-targets` builds
- [x] lib.rs header and example (a host answering `HttpSend` itself, now run), README, AGENTS.md, CHANGELOG, the std example

## Notes on master's tests

- Kept under their names: 78 of 82, one renamed and three removed (below). Every assertion on written bytes is kept through io-http's real layer (`exchange`); a constructor's `Err` reads as the coroutine failing with no request asked (`refused`); `.response` goes from every output.
- `authorizes_every_request` checks `host: tasks.googleapis.com`: master set `Host` by hand, io-http's serialiser now writes it from the URL, lowercase.
- `refuses_to_follow_a_redirect` matches `UnexpectedRedirect(url)` and checks one request only was written.
- `redirect_without_location_returns_api_error` (src/v1/send.rs, new in the port) pins master's behaviour rather than a change: master failed a 3xx without a usable location as `Api(status)` too; the one redirect change is a 300, 304, 305 or 306 carrying a location, `UnexpectedRedirect` on master, `Api(status)` now.
- `surfaces_a_stream_failure` (tests/client.rs): a host failing the read gives `http_send_error() == Some(Net(_))`, where master gave `GtasksClientStdError::Io`.
- The trait-pair tests of tests/client.rs run over `Scripted`, an implementor of `GtasksClient` answering inside io-http's real layer with canned responses, where master's ran `GtasksClientStd` over a scripted stream; `keeps_the_token_out_of_its_debug_output` still builds a `GtasksClientStd`, which sends nothing.
- Renamed: `reports_whether_a_refusal_leaves_the_connection_reusable` is `reads_a_refusal_the_same_whatever_the_connection`: `GtasksApiError` carries no keep-alive flag, so the test checks the error reads the same whichever `Connection` the server sent.
- Removed: `reports_a_reusable_connection` and `reports_a_closed_connection` (outputs carry no `keep_alive`: connections are the host's, delta "An API error keeps what a caller backs off on"); `swaps_its_stream` (the std client holds no stream: its layer opens and replaces connections itself).
- The live tests of tests/google.rs (ignored, never run here) compile against the trait pair and io-oauth's `coroutine-v2` client; their `// NOTE:` comments moved into the doc comment of `tasks_writes` and `mint_token`.
- Added: `request_is_asked_as_built`, `empty_success_body_reads_as_an_empty_object`, `redirect_returns_unexpected_redirect`, `host_failure_returns_send_error`, `token_holding_a_control_character_is_refused`, `head_refused_by_the_host_is_an_invalid_request` (src/v1/send.rs); `a_method_runs_over_the_implementor`, `async_methods_are_send`, `http_send_error_tells_the_network_from_a_refusal`, `raw_sends_the_request_as_it_is`, `std_client_offers_http11_unless_the_options_name_protocols` (src/v1/client.rs); `refuses_a_method_that_is_not_a_token` (tests/send.rs, through the real layer); `std_client_runs_raw_over_loopback` and `std_client_connect_failure_is_a_send_error` (tests/client.rs, `std`: `GtasksClientStd::run` over a loopback server, through `raw`); the send.rs and client.rs doc examples.

## Left for the controller and the owner

- [x] Fresh review of the port (the controller's, before landing; its findings are not itemised here)
- [ ] The naming of the task list target (`tasklist`, one word, in `gtasks_tasklist_*`, `GtasksTasklistListParams` and the trait methods) beside the resource types kept as the reference names them (`GtasksTaskList`); and `gtasks_task_clear` for `tasks.clear`, a collection-level method under the singular target
- [x] `GtasksClientStd::run` against a loopback server: `raw` takes any URL, so `std_client_runs_raw_over_loopback` and `std_client_connect_failure_is_a_send_error` (tests/client.rs) reach a plain `http` server on 127.0.0.1 with no base URL option; the fixed `GTASKS_API_BASE` binds the methods only
- [ ] The no_std check of `--no-default-features --features client` built for the host target only; no bare-metal target was built
- [ ] Master's `//` comments left in files the port did not rewrite: src/v1/field.rs (one), src/v1/rest/tasks/ical.rs (four), tests/query.rs (three)
- [ ] The Android app, the crate's only consumer, moves in wave 4 (see the report of this change)
- [x] Fold the delta into the spec, log, archive
