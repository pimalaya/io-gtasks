---
cairn: change
id: two-level-tests
status: active
created: 2026-12-14
---

# Two-level tests

## Why

GUIDELINES tests-002 and the owner's rulings of 2026-12-14 (io-free cairn/changes/family-two-level-tests, rulings 1 to 9 and its correction) leave a crate two levels of tests: unit tests in src/, in the `#[cfg(test)] mod tests` closing a file or its sibling tests.rs, with no network, a coroutine driven by hand; and integration tests in tests/ that run production code through the public API against real implementations, here the Google test account (pimalaya.org Workspace), run by CI. A module standing in for the network inside an `app!` catalogue is a fake and goes. This change is the inventory: every test of tests/ classified, with no code change yet.

This revision replaces the inventory written earlier on 2026-12-14, before rulings 2, 5, 6, 8 and 9 and before the correction. tests/scripted/ (the same module as io-gpeople's, line for line) holds two different things, read from the code rather than its name:

- a hand driver: tests/scripted/mod.rs `script`, `refused`, `Run`, the `HttpOutput` and `HttpResponse` builders (`send`, `ok`, `send_with`, `fail`, `response`), `wire`, `name`, `kind` and `IO` (lines 33-34, 50-87, 187-197, 227-336; 161 lines): a `Pump` over `Http` resumed by the test, each yield answered in process with a canned reply, no socket and no host module. A test using only it is H.
- a fake: tests/scripted/mod.rs `blocking` (`app!`) and `futures` (`app_async!`) catalogues over `NetCanned` (lines 36-48), the wire byte builders `http_response`, `json_response`, `empty_response` and `exchange`, `layered`, `split_requests` running io-http's real layer on them (lines 95-185); tests/scripted/net.rs `NetCanned` (98 lines, identical to io-gmail's). A test going through it, or through tests/send.rs `api_error` (line 426, an `exchange` wrapper), is F, or U or D when what it pins is pure or covered elsewhere.
- shared by both: `auth` (89-93) and the wire string helpers `request_line`, `request_body`, `assert_query`, `assert_no_query` (199-225).

The earlier inventory's 25 C rows split by the helper they actually use: 17 went through `exchange` or the fake catalogue (now F, rewritten by hand), 8 through `script` or `refused` (now H). Its U row driven through `refused` is H; its U row naming the fake async catalogue (`async_commands_are_send`) is F. Its L rows are I. Its question 3 (is `GtasksSession::run` driven over `Net` in the test a fake?) is answered by the correction: a pump resumed by the test and answered in process is a hand driver.

## What

### Counts

| Category | client.rs | send.rs | tasklists.rs | tasks.rs | ical.rs | google.rs | Total |
|---|---|---|---|---|---|---|---|
| D, duplicate (delete) | 8 | 6 | 4 | 5 | 0 | 0 | 23 |
| U, unit (pure test of a function in src/) | 2 | 10 | 0 | 7 | 10 | 0 | 29 |
| H, hand driver in tests/ | 1 | 8 | 0 | 0 | 0 | 0 | 9 |
| F, fake module | 2 | 8 | 3 | 5 | 0 | 0 | 18 |
| C, O, P, G, K | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| I, integration (Google account) | 0 | 0 | 0 | 0 | 0 | 5 | 5 |
| Total | 13 | 32 | 7 | 17 | 10 | 5 | 84 |

- D (23): delete, the covering test named on each line (question 1 on those leaning on the live suite).
- U (29): pure tests; 10 read their value through the fake `exchange` only to get it parsed, the rest touch no host. They move to the test module of the file holding the item.
- H (9): already driven by hand through `script` or `refused` (161 lines of helper); their place is the family question Q6 (question 6).
- F (18): through the fake. 17 rewritten by hand on the coroutine named in the row (assert the `HttpRequest` asked: method, URL with its query, headers, body; answer an `HttpResponse` or an `HttpSendError`); `a_command_connects_with_the_session_profile` drives `GtasksSession::run` by hand over io-net's `Net` (connect, write, read answered in the test). `async_commands_are_send` becomes a compile-time check without a catalogue or goes (question 2).
- C, O, P, G, K (0): no orchestration (library); the only failure policies a session runs (the layer's resend of a safe method, its reopening) are io-http's, and io-gtasks's own retry decision, `GtasksApiError::is_retryable`, is already pure (U rows); no test installs a global logger or allocator.
- I (5): the live suite stays, extended per the gaps.

Pure unit tests already in src/: 1 (`rfc3339_utc_refuses_a_floating_or_malformed_value`, in the `#[cfg(test)] mod tests` closing src/v1/rest/tasks/ical.rs, lines 384 to 393, a conformant test module), plus 1 runnable doctest (the Example of src/lib.rs, a host answering `HttpSend` by hand, no network) and 4 `ignore` doctests.

### Test-only code

Production code (src/) holds none: no seam, no scripted module, no fake, no `#[cfg(test)]` item outside a test module, no test-only constant or constructor. Two public items are reached from tests/ only, though production uses them too: `parse_api_error` (src/v1/send.rs, line 548, called by `GtasksApiError::parse`) and the pub `GtasksSession::layer` (src/v1/client.rs, line 72, set to `probe = false` by the tests, but also the ALPN and head-limit knob the spec names). Neither is a seam (question 4).

In tests/, fakes:

| Where | Lines | What |
|---|---|---|
| tests/scripted/net.rs | 1-98 (98) | `NetCanned`, the canned net module served inside an `app!` catalogue |
| tests/scripted/mod.rs | 36-48 (13) | `blocking` and `futures` catalogues over `NetCanned` |
| tests/scripted/mod.rs | 95-185 (91) | wire byte builders, `exchange`, `layered`, `split_requests`: io-http's layer over the canned bytes |
| tests/send.rs | 424-434 (11) | `api_error`, an `exchange` wrapper |
| Cargo.toml | 29-57 | the `[[test]]` entries of client, ical, send, tasklists and tasks, to drop with the files once emptied; `google` stays |

In tests/, hand driver (not a fake, place per Q6): tests/scripted/mod.rs 33-34, 50-87, 187-197, 227-336 (161 lines), with `auth` and the string helpers (89-93, 199-225, 32 lines) shared today with the fake.

### The live suite

tests/google.rs, ignored by default, run in CI (job google-tests, pimalaya/io-gtasks only) with a service account key, each flow as the service account and as the pimalaya.org test user through domain-wide delegation, the token minted by io-oauth's JWT bearer grant:

- `account`, `delegated_account`: `tasklists.list` (kind, a non-empty list), `tasklists.get` of `@default` (its id among the listed).
- `tasks`, `delegated_tasks`: on two throwaway lists, `tasklists.insert`, `get`, `patch`, `update`, `list`; `tasks.insert` top level, with `parent` and with `previous`; `patch` clearing null fields, ignoring the read-only `parent`; `update`; a stale etag refused with 412 on `patch` and `delete` (`is_precondition_failed`), a current one accepted; completion cascading to a subtask and moving its `updated`; `get`; `delete` read back as a flag through `list` with `updatedMin`, `showDeleted`, `showHidden`, hidden from a default listing; `move` with `destinationTasklist`; `clear` hiding the completed task; a parent's deletion cascading. `tasklists.delete` runs in the cleanup only, its failure reported, never asserted.
- `ical` (feature `ical`): a VTODO read by `from_ical` inserted under a parent, the result checked field by field and through `to_ical`, then patched from an edited VTODO (dropped notes cleared, status completed).

### Tables

The Helper column says what the test runs through today: fake `exchange` (or `layered`, or tests/send.rs `api_error`), the fake catalogue (tests/client.rs), the hand driver (`script`, `refused`), or none. For F rows rewritten by hand the target names the coroutine and the scenario.

#### tests/client.rs (13)

| Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|
| `walks_a_task_list_lifecycle` | D | fake catalogue | The six task list commands each run once, which the live suite asserts, their request lines pinned by the tasklists F rows once rewritten by hand, connection reuse being io-http's layer | delete; covered by tests/google.rs `tasks`, io-http tests/layer.rs `send_reuses_the_connection_of_its_origin` |
| `walks_a_task_lifecycle` | D | fake catalogue | The eight task commands, all run and asserted live; If-Match on update pinned by `updates_a_task_under_a_guard` | delete; covered by tests/google.rs `tasks` |
| `a_command_writes_the_session_credential` | D | fake catalogue | Every live command authenticates with the session's credential (401 otherwise); the header is the builder's | delete; covered by tests/google.rs `account`, send.rs `authorizes_every_request` (U) |
| `a_command_connects_with_the_session_profile` | F | fake catalogue | The session stamps its profile on every request, io-gtasks's own line in `GtasksSession::run`; live runs the default profile only | by hand: `GtasksSession::run` in src/v1/client.rs, driven over `Net` by hand: the `Connect` asked carries `NetProfile(3)` |
| `a_refused_argument_opens_nothing` | D | fake catalogue | A coroutine completing at its first resume leaves `GtasksSession::run` nothing to answer | delete; covered by send.rs `refuses_an_id_the_path_would_drop` (H) |
| `surfaces_an_api_error` | D | fake catalogue | The non-2xx mapping is `gtasks_send`'s, asserted there and live | delete; covered by send.rs `surfaces_the_error_envelope` (F), tests/google.rs `tasks` (412) |
| `surfaces_a_stream_failure` | D | fake catalogue | A read failing under the layer is io-http's; the mapping is pinned by the H row below | delete; covered by client.rs `http_send_error_tells_the_network_from_a_refusal` (H), io-http tests/layer.rs `a_refusal_is_told_from_a_failure_of_the_exchange` |
| `a_raw_request_runs_through_the_session` | D | fake catalogue | Every command runs through `GtasksSession::run`, live; the raw request is `gtasks_send`'s | delete; covered by tests/google.rs `account`, send.rs `request_is_asked_as_built` (H) |
| `a_command_runs_on_an_async_catalogue` | D | fake catalogue | The async command is `run_traits!`'s generation over the same `GtasksSession::run` body | delete; covered by io-free tests/run_traits.rs `a_library_command_runs_on_an_async_catalogue` |
| `async_commands_are_send` | F | fake catalogue | A compile-time property; needs no catalogue if asserted on the futures of `GtasksSession::run` generic over `V: NetIo + Send` | src/v1/client.rs tests: `Send` assertion on `GtasksSession::run` and each coroutine |
| `session_debug_hides_its_credential` | U | none | The `Debug` of the session | `GtasksSession`'s `Debug`, src/v1/client.rs |
| `http_send_error_tells_the_network_from_a_refusal` | H | hand driver | Already hand-driven (`script`) at the `Http` level | `gtasks_send` in src/v1/send.rs answered `Connect`, `Net`, `Send` errors, `UrlMissingHost`, a 403 |
| `no_error_message_repeats_its_source` | U | none | The `Display` and `source` chain of the errors | `GtasksSendError` in src/v1/send.rs; `GtasksTaskIcalError` in src/v1/rest/tasks/ical.rs |

#### tests/send.rs (32)

| Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|
| `targets_the_versioned_api_base` | D | none | Asserts a constant against itself; a wrong base fails every live call | delete; covered by tests/google.rs `account` |
| `authorizes_every_request` | U | fake `exchange` | The headers come from the pure request builder | `gtasks_request_with` (Authorization, Accept, no If-Match) |
| `encodes_each_path_segment_on_its_own` | U | fake `exchange` | Pure URL building | `gtasks_api_url` |
| `guards_a_write_with_the_given_entity_tag` | F | fake `exchange` | The coroutine passes its etag to the builder | by hand: `gtasks_task_delete` in src/v1/rest/tasks/delete.rs: the request asked carries `If-Match` |
| `recognises_a_failed_entity_tag_guard` | D | fake `exchange` | Asserted live on patch and delete; 412 not retryable pinned by the U line | delete; covered by tests/google.rs `tasks`, send.rs `flags_the_transient_statuses_as_retryable` |
| `surfaces_the_error_envelope` | F | fake `exchange` | The exchange turns a non-2xx into `Api` | by hand: `gtasks_send` answered 403 with an envelope |
| `falls_back_to_the_raw_error_body` | F | fake `exchange` | Same, raw body, method GET so retryable | by hand: `gtasks_send` answered 502 |
| `refuses_to_follow_a_redirect` | D | fake `exchange` | Same assertion as the hand-driven redirect line; one request only is io-http's layer | delete; covered by send.rs `redirect_returns_unexpected_redirect` (H), io-http tests/layer.rs `redirect_comes_back_as_its_response` |
| `surfaces_a_broken_http_reply` | D | fake `exchange` | The parse failure is io-http's, its mapping to `Send` pinned below | delete; covered by io-http tests/coroutine.rs `parse_error_propagates_as_send_failure`, send.rs `host_failure_returns_send_error` (H) |
| `reports_an_unparsable_success_body` | F | fake `exchange` | The exchange parses the 2xx body | by hand: `gtasks_send` answered 200 `{not json` |
| `flags_the_transient_statuses_as_retryable` | U | none | Pure decision | `GtasksApiError::is_retryable` |
| `a_5xx_is_worth_sending_again_only_to_a_safe_method` | F | fake `exchange` | The exchange fills the method the decision reads | by hand: `gtasks_send` through `gtasks_task_get` and `gtasks_task_delete` answered 503 and 429 |
| `parses_error_bodies` | U | fake `exchange` | Pure parsing | `parse_api_error` |
| `refuses_an_id_the_path_would_drop` | H | hand driver | Already hand-driven (`refused`): the coroutine completes before any request | `gtasks_task_get` in src/v1/rest/tasks/get.rs, completing at its first resume |
| `keeps_an_encoded_dot_segment_as_an_id` | U | fake `exchange` | Pure URL building | `gtasks_api_url` |
| `refuses_an_entity_tag_holding_a_control_character` | H | hand driver | The refusal is the builder's | `gtasks_request_with` |
| `refuses_a_token_holding_a_line_break` | D | hand driver | Same refusal as the U line on `gtasks_request`; propagation before a request pinned by the H row on ids | delete; covered by send.rs `token_holding_a_control_character_is_refused`, `refuses_an_id_the_path_would_drop` |
| `flags_a_rate_limit_reason_as_retryable` | U | fake `exchange` | Pure parsing of the envelope | `GtasksApiError::parse`, `is_rate_limited`, `is_retryable` |
| `tells_a_rate_limit_from_another_refusal` | U | none | Pure decision, already no network | `GtasksApiError::is_rate_limited` |
| `carries_the_delay_of_the_retry_after_header` | F | fake `exchange` | The exchange reads the header | by hand: `gtasks_send` answered 429 with `Retry-After: 120` |
| `carries_the_delay_of_the_envelope` | F | fake `exchange` | The exchange lets the header win over the envelope | by hand: `gtasks_send` answered 429 with and without the header |
| `reads_no_delay_out_of_a_date_or_a_malformed_value` | U | fake `exchange` | Pure parsing | `parse_delay` (private) and `GtasksApiError::parse` |
| `reads_a_refusal_the_same_whatever_the_connection` | F | fake `exchange` | Pins that the error carries no keep-alive flag | by hand: `gtasks_send` answered 404 with `Connection: close` and `keep-alive` |
| `refuses_a_method_that_is_not_a_token` | D | fake `exchange` | Nothing written is io-http's serialiser; the mapping is pinned by the last line | delete; covered by send.rs `head_refused_by_the_host_is_an_invalid_request` (H), io-http tests/rfc9112.rs `err_on_method_not_token` |
| `refuses_a_parameter_the_query_cannot_carry` | U | none | Pure conversion | `From<HttpQuerySerializeError> for GtasksSendError` |
| `request_is_asked_as_built` | H | hand driver | Already hand-driven | `gtasks_send`: the yielded request is the built one, default profile |
| `empty_success_body_reads_as_an_empty_object` | H | hand driver | Already hand-driven | `gtasks_send` answered 204 and empty 200 |
| `redirect_returns_unexpected_redirect` | H | hand driver | Already hand-driven, with the redaction | `gtasks_send` answered 302 with a location holding userinfo and a query |
| `redirect_without_location_returns_api_error` | H | hand driver | Already hand-driven | `gtasks_send` answered 302 without location |
| `host_failure_returns_send_error` | H | hand driver | Already hand-driven | `gtasks_send` answered `Send(Eof)` |
| `token_holding_a_control_character_is_refused` | U | none | Pure builder, already no network | `gtasks_request` |
| `head_refused_by_the_host_is_an_invalid_request` | H | hand driver | Already hand-driven | `gtasks_send` answered `Send(InvalidRequest)` |

#### tests/tasklists.rs (7)

| Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|
| `lists_task_lists_page_by_page` | F | fake `exchange` | `maxResults` and `pageToken` never run live | by hand: `gtasks_tasklist_list` in src/v1/rest/tasklists/list.rs: URL query, parsed page |
| `lists_task_lists_without_a_query` | F | fake `exchange` | No query at the defaults (spec api) | by hand: `gtasks_tasklist_list`: URL without a query |
| `gets_the_default_task_list` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `account` |
| `inserts_a_task_list` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `updates_a_task_list` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `patches_a_task_list` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `deletes_a_task_list` | F | fake `exchange` | Live runs it in the cleanup only, never asserted | by hand: `gtasks_tasklist_delete` in src/v1/rest/tasklists/delete.rs: DELETE, no body, 204 read |

#### tests/tasks.rs (17)

| Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|
| `lists_tasks_with_every_filter` | F | fake `exchange` | Seven of the eleven parameters never run live | by hand: `gtasks_task_list` in src/v1/rest/tasks/list.rs: every camelCase pair in the URL |
| `lists_tasks_without_a_query` | F | fake `exchange` | False flags and unset `showCompleted` off the wire (spec api) | by hand: `gtasks_task_list`: URL without a query |
| `gets_a_task_with_every_field` | U | fake `exchange` | The parse of the representation; the request is run live | `GtasksTask` `Deserialize`, src/v1/rest/tasks.rs (unknown surface as unspecified) |
| `reads_a_minimal_task_as_unset_fields` | U | fake `exchange` | Same | `GtasksTask` `Deserialize` |
| `inserts_a_subtask_after_a_sibling` | F | fake `exchange` | Both positions in one request and a null in an insert body never run live | by hand: `gtasks_task_insert` in src/v1/rest/tasks/insert.rs |
| `inserts_a_top_level_task` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `updates_a_task_under_a_guard` | F | fake `exchange` | Live updates without an etag | by hand: `gtasks_task_update` in src/v1/rest/tasks/update.rs: If-Match and body |
| `patches_a_task_clearing_what_is_null` | D | fake `exchange` | Null clearing asserted live; the body is the serializer's (U lines) | delete; covered by tests/google.rs `tasks`, tasks.rs `null_fields_serialize_as_explicit_null` |
| `deletes_a_task` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `moves_a_task_to_another_list` | F | fake `exchange` | `parent` and `previous` on a move never run live | by hand: `gtasks_task_move` in src/v1/rest/tasks/move.rs |
| `moves_a_task_first_at_the_top_level` | D | fake `exchange` | No query at the defaults is io-http's serializer; the path is pinned by the line above | delete; covered by tasks.rs `moves_a_task_to_another_list`, io-http tests/query.rs `appends_nothing_when_there_is_nothing_to_append` |
| `clears_the_completed_tasks_of_a_list` | D | fake `exchange` | Run and asserted live | delete; covered by tests/google.rs `tasks` |
| `reads_an_unknown_status_without_failing_the_page` | U | fake `exchange` | The parse of a page | `GtasksTasks` and `GtasksTaskStatus` `Deserialize` |
| `leaves_an_unknown_status_out_of_a_write` | U | fake `exchange` | The serialisation of a task | `GtasksTask` `Serialize` |
| `unset_fields_are_omitted` | U | none | Already pure | `GtasksField` `Serialize`, src/v1/field.rs |
| `null_fields_serialize_as_explicit_null` | U | none | Already pure | `GtasksField` `Serialize` |
| `deserialization_distinguishes_missing_from_null` | U | none | Already pure | `GtasksField` `Deserialize` |

#### tests/ical.rs (10)

All U, already pure (no network, no scripted host): they move into the `mod tests` closing src/v1/rest/tasks/ical.rs, beside `rfc3339_utc_refuses_a_floating_or_malformed_value`, targeting `GtasksTask::to_ical` and `GtasksTask::from_ical`: `to_ical_projects_every_mapped_field`, `to_ical_leaves_out_what_the_task_lacks`, `from_ical_reads_back_what_to_ical_writes`, `from_ical_clears_what_the_vtodo_dropped_and_leaves_the_rest_alone`, `from_ical_keeps_the_date_a_due_date_time_is_written_with`, `from_ical_leaves_the_due_date_alone_when_it_cannot_read_it`, `from_ical_reads_the_status_from_completed_alone`, `from_ical_reads_only_a_parent_relation`, `from_ical_reads_a_missing_summary_as_an_empty_title`, `from_ical_refuses_a_document_without_a_vtodo`.

#### tests/google.rs (5)

| Test | Cat | Helper | Reason | Target |
|---|---|---|---|---|
| `account` | I | Google account | Existing live test | kept |
| `delegated_account` | I | Google account | Existing live test | kept |
| `tasks` | I | Google account | Existing live test | kept |
| `delegated_tasks` | I | Google account | Existing live test | kept |
| `ical` | I | Google account | Existing live test (feature `ical`) | kept |


## Integration gaps (ruling 8)

All on the Google pimalaya.org Workspace account the live suite already uses (service account and the delegated test user).

1. `tasklists.delete` runs in the cleanup only, its failure reported, never asserted: assert it as a step (a list deleted, then a get refused with 404).
2. Error answers beyond the 412 the suite already meets: a get of a task id that does not exist (404, `is_not_found`), a list id that does not exist.
3. Paging: no live listing follows a `nextPageToken`; a `tasks.list` with `maxResults=1` over the tasks the suite creates would walk one, and the same for `tasklists.list`.
4. `GtasksRunAsync` at run time: blocked, io-net-std serves no `ServeAsync`; io-free tests/run_traits.rs stays the only cover (question 2).
5. If question 1 keeps the D rows leaning on the live suite, the request lines of `tasklists.get`, `insert`, `update`, `patch`, `tasks.insert` (top level), `patch`, `delete` and `clear` are pinned only live: the suite already runs each of them, so this is a cover kept, not a gap, as long as CI runs it.

## Questions for the owner

1. 14 of the 23 D rows lean on the live suite: offline, nothing pins the request lines of `tasklists.get`, `insert`, `update`, `patch` and `tasks.insert` (top level), `patch`, `delete`, `clear` any more, and the live suite runs only in this repository's CI with the secret. Accept, or rewrite them by hand (each a few lines)?
2. `async_commands_are_send`: assert `Send` on `GtasksSession::run` and the coroutines generic over `V: NetIo + Send`, with no catalogue, or keep a catalogue to reach the generated `GtasksRunAsync` futures, which needs a net module (a fake)? Or delete it. No live test can run `GtasksRunAsync` until io-net-std serves `ServeAsync`; `a_command_runs_on_an_async_catalogue` is D on io-free's own test.
3. (Answered by the correction: `GtasksSession::run` driven over `Net` by the test is a hand driver, not a fake network.)
4. `parse_api_error` is public, its only caller outside src/ is `parses_error_bodies`: once the test is in src/v1/send.rs, make it private (a breaking change) or keep it?
5. `reads_a_refusal_the_same_whatever_the_connection` (F) pins a field removed earlier: rewrite by hand or delete as trivial?
6. Q6 (family): the 9 H rows already drive their coroutine by hand through tests/scripted/mod.rs `script` and `refused`. Move them to src/ (the pump inline in each test module, about six lines for a one-`HttpSend` coroutine, or one helper per file), or leave them in tests/ with the hand driver as their only helper? The 17 F rows rewritten by hand need the same pump, so this ruling also says where they land.
