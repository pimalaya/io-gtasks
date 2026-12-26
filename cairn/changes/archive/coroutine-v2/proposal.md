---
cairn: change
id: coroutine-v2
status: landed
created: 2026-12-06
---

# io-gtasks on io-free, over io-http's exchange request

## Why

The owner ruled on 2026-12-05 (io-free cairn/changes/family-migration, "Owner rulings, 2026-12-05 evening") that every Pimalaya protocol crate moves to io-free, one coroutine model per crate, applications being io-free hosts. io-http defines `HttpSend` (a request and its `NetProfile` up, an owned response back) and `HttpLayer`, which answers it over io-free's network requests with one connection per origin. io-jmap, io-gmail and io-msgraph moved first; the owner's alignment rulings of 2026-12-06 (io-free cairn/changes/family-alignment, "Owner rulings, 2026-12-06") fix the shape every HTTP crate takes, so io-gtasks is born aligned.

Master io-gtasks drives its own state machines (`GtasksCoroutine::resume`, `GtasksYield::WantsRead/WantsWrite`, `gtasks_try!`) over io-http 0.9's `Http11Send`; its 14 method coroutines wrap one `GtasksSend`. Its std client wraps one boxed stream to `tasks.googleapis.com` opened by `connect` behind a TLS feature.

## What

- Every method coroutine becomes a plain `async fn` taking `Io<V>`, the credential and the arguments of master's `new`, bounded by `Yields<HttpSend>` only, named Domain-Target-Verb with a singular target: `gtasks_tasklist_list`, `gtasks_tasklist_get`, `gtasks_tasklist_insert`, `gtasks_tasklist_update`, `gtasks_tasklist_patch`, `gtasks_tasklist_delete`, `gtasks_task_list`, `gtasks_task_get`, `gtasks_task_insert`, `gtasks_task_update`, `gtasks_task_patch`, `gtasks_task_delete`, `gtasks_task_move`, `gtasks_task_clear`. A task list is the one-word target `tasklist`, as the REST resource names it, so that `gtasks_task_list` (the tasks of a list) never reads as a prefix of a task list method. The list parameters follow: `GtasksTasklistListParams`, `GtasksTaskListParams`.
- One exchange, `gtasks_send`, sends a request built by `gtasks_request`, `gtasks_request_json` or `gtasks_request_with` (the `Authorization` header value, JSON, an optional `If-Match` guard) and parses its 2xx body or the Tasks error envelope. Outputs lose `keep_alive` and `GtasksSendOutput`, `GtasksApiError` its `keep_alive` field: connections are the host's.
- The credential is the whole `Authorization` header value as a `SecretString` (ruling 5), checked for control characters where the request is built.
- A redirect comes back as a value (`HttpRedirect::from_response`) and fails with `UnexpectedRedirect(url)`, the URL printed through io-http's `HttpUrlLog` (ruling 8), as master never followed one.
- `GtasksClient`/`GtasksClientAsync`, a trait pair written once by a macro under the `client` feature (no std, no pimalaya-stream), every method a Target_Verb default over `run` and `http_auth`, plus the `raw` passthrough; `GtasksClientError` with `http_send_error` (ruling 6). `GtasksClientStd` and `GtasksClientStdOptions` under `std` wrap io-http's `HttpClientStd`, 60 s reads, `http/1.1` offered by default.
- The TLS features go (`rustls-ring`, `rustls-aws`, `native-tls`, `vendored`) and `anyhow` with them: the application enables a provider on pimalaya-stream. `default` is `client` and `std`.
- Request bodies (a task, a task list) are no longer logged at trace.
- io-free, io-http, io-oauth (a dev dependency, for the live test) and pimalaya-stream come by `[patch.crates-io]` git pins on their `coroutine-v2` branches; deny.toml already allows the pimalaya organisation.

Out of scope: an io-pim backend (tasks are not an io-pim capability yet, family-migration P7), the Android app (the crate's only consumer, which moves in wave 4).
