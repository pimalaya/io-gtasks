---
cairn: tasks
change: two-level-tests
---

# Tasks

Carried out on 2026-12-14 (log cairn/log/2026-12-14-two-level-tests.md). Ruling 10 settled Q6: the H rows, the U rows that read a request a coroutine builds, and the F rows stay in tests/ on the one hand driver.

- [ ] Owner rulings still open: Q1 (the 10 D rows leaning on the live suite that a hand driver can keep: send.rs `targets_the_versioned_api_base`, `recognises_a_failed_entity_tag_guard`; tasklists.rs `gets_the_default_task_list`, `inserts_a_task_list`, `updates_a_task_list`, `patches_a_task_list`; tasks.rs `inserts_a_top_level_task`, `patches_a_task_clearing_what_is_null`, `deletes_a_task`, `clears_the_completed_tasks_of_a_list`, kept as is on the hand driver), Q2 (the `Send` check is now a compile-time check over any `GtasksRunAsync` runner; io-free's generic test stays the only run-time cover), Q4 (`parse_api_error` kept public), Q5 (`reads_a_refusal_the_same_whatever_the_connection` kept, on the hand driver). Q3 answered by the correction, Q6 by ruling 10.
- [x] delta.md written.
- [x] Counts before: client 13, send 32, tasklists 7, tasks 17, ical 10, google 5 ignored, lib 1 under `ical` (0 with the defaults); doctests 1 run, 4 ignored.
- [x] D: 13 deleted (the 4 Q1 rows of tests/client.rs ran on the fake catalogue and could not stay), each named with its cover below; 10 Q1 rows kept.
- [x] U: the pure rows moved into src/ (src/v1/send.rs 5, src/v1/field.rs 3, src/v1/client.rs 1, src/v1/rest/tasks/ical/tests.rs the 10 of tests/ical.rs and its share of `no_error_message_repeats_its_source`). Kept in tests/ on the hand driver, since they read a request a coroutine builds or parse a reply through a coroutine: `authorizes_every_request`, `encodes_each_path_segment_on_its_own`, `parses_error_bodies`, `keeps_an_encoded_dot_segment_as_an_id`, `flags_a_rate_limit_reason_as_retryable`, `reads_no_delay_out_of_a_date_or_a_malformed_value`, `gets_a_task_with_every_field`, `reads_a_minimal_task_as_unset_fields`, `reads_an_unknown_status_without_failing_the_page`, `leaves_an_unknown_status_out_of_a_write`.
- [x] H: kept in tests/ on tests/scripted/mod.rs, reduced to the hand driver.
- [x] F: the rows of tests/send.rs, tasklists.rs and tasks.rs on the hand driver's `exchange`, unchanged otherwise; `a_command_connects_with_the_session_profile` drives `GtasksSession::run` by hand over `Net` up to its `NetConnect`.
- [x] F `async_commands_are_send`: a compile-time check over any `GtasksRunAsync` runner, no catalogue.
- [x] Live suite (I): gaps 1 and 2 written, not run locally: the other list deleted as a step, a get of it read as not found, a get of a task id the list never held refused with a 4xx (its exact status unverified, so only the class is asserted). Left: gap 3 (paging), gap 4 (no async net host).
- [x] tests/scripted/net.rs, the fake part of tests/scripted/mod.rs and tests/ical.rs (with its `[[test]]` entry) deleted.
- [x] AGENTS.md and CONTRIBUTING.md rewritten; `run_traits!` and `app!` named through a `use` (src, docs, the live suite, the example).
- [x] Gate: fmt, clippy (all features, defaults, none), tests (all features, defaults), deny, cairn/verify.sh.
- [ ] Folded into spec/testing.md and spec/client.md, logged; archive once the owner rows are ruled.

## D covers

| Row | Covering repository and test |
|---|---|
| tests/client.rs `walks_a_task_list_lifecycle` | io-gtasks tests/google.rs `tasks`, tests/tasklists.rs (request lines); io-http tests/layer.rs `reuse_probe_asks_a_zero_timeout` |
| tests/client.rs `walks_a_task_lifecycle` | io-gtasks tests/google.rs `tasks`, tests/tasks.rs `updates_a_task_under_a_guard` |
| tests/client.rs `a_command_writes_the_session_credential` | io-gtasks tests/google.rs `account`, tests/send.rs `authorizes_every_request` |
| tests/client.rs `a_refused_argument_opens_nothing` | io-gtasks tests/send.rs `refuses_an_id_the_path_would_drop`; io-http tests/layer.rs `invalid_request_opens_no_connection` |
| tests/client.rs `surfaces_an_api_error` | io-gtasks tests/send.rs `surfaces_the_error_envelope`, tests/google.rs `tasks` |
| tests/client.rs `surfaces_a_stream_failure` | io-gtasks tests/client.rs `http_send_error_tells_the_network_from_a_refusal`; io-http src/coroutine.rs `is_refused_tells_a_refusal_from_a_failure` |
| tests/client.rs `a_raw_request_runs_through_the_session` | io-gtasks tests/google.rs `account`, tests/send.rs `request_is_asked_as_built` |
| tests/client.rs `a_command_runs_on_an_async_catalogue` | io-random-std tests/random.rs `a_library_command_runs_on_an_async_catalogue`, io-free tests/app_async.rs `an_async_catalogue_runs_a_fronted_connect` |
| tests/send.rs `refuses_to_follow_a_redirect` | io-gtasks tests/send.rs `redirect_returns_unexpected_redirect`; io-http tests/layer.rs `redirect_comes_back_as_its_response` |
| tests/send.rs `surfaces_a_broken_http_reply` | io-gtasks tests/send.rs `host_failure_returns_send_error`; io-http tests/coroutine.rs `parse_error_propagates_as_send_failure` |
| tests/send.rs `refuses_a_token_holding_a_line_break` | io-gtasks src/v1/send.rs `token_holding_a_control_character_is_refused`, tests/send.rs `refuses_an_id_the_path_would_drop` |
| tests/send.rs `refuses_a_method_that_is_not_a_token` | io-gtasks tests/send.rs `head_refused_by_the_host_is_an_invalid_request`; io-http src/rfc9110/request.rs `validate_refuses_a_method_not_token` |
| tests/tasks.rs `moves_a_task_first_at_the_top_level` | io-gtasks tests/tasks.rs `moves_a_task_to_another_list`; io-http src/rfc3986/query.rs `appends_nothing_when_there_is_nothing_to_append` |
