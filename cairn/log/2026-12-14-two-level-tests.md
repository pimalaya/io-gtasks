---
cairn: log
change: two-level-tests
landed: 2026-12-14
---

# Two-level tests

io-gtasks tests on the two levels of GUIDELINES tests-002 (owner rulings of 2026-12-14, io-free cairn/changes/family-two-level-tests). The canned net module (tests/scripted/net.rs), the `blocking` and `futures` catalogues and io-http's layer over canned bytes (`layered`, `split_requests`, the wire byte builders of tests/scripted/mod.rs) are gone. tests/scripted/mod.rs keeps the hand driver; its `exchange` now drives a coroutine by hand and gives the request it asks as io-http's serialiser writes it, so the rows on it kept their assertions. No production code changed beyond the closing test modules and `run_traits!` named through a `use`.

- Unit tests in src/: 21 (1 before): src/v1/rest/tasks/ical/tests.rs holds the 10 of tests/ical.rs beside the RFC 3339 reader's and a message test, src/v1/send.rs 5, src/v1/field.rs 3, src/v1/client.rs 1.
- tests/ drives the coroutines by hand: tests/send.rs 24, tests/tasklists.rs 7, tests/tasks.rs 13, tests/client.rs 3 (`GtasksSession::run` driven over io-net's vocabulary up to its first read, the `Send` check over any `GtasksRunAsync` runner).
- Deleted, with their covers listed in the change's tasks.md: 13 D rows. 10 D rows wait on the owner (Q1), kept on the hand driver.
- The live suite (tests/google.rs) gained, not run locally: a list deleted as a step, a get of it read as not found, a get of an unknown task id refused.

Counts per binary, all features: before lib 1, client 13, google 5 ignored, ical 10, send 32, tasklists 7, tasks 17 (80 run); after lib 21, client 3, google 5 ignored, send 24, tasklists 7, tasks 13 (68 run). Defaults: lib 0 then 9, google 4 ignored, the rest as with all features. Doc tests unchanged (1 run, 4 ignored).

Left for the owner: Q1, Q2, Q4, Q5 (see the change, left active).

Capabilities moved: testing (rewritten), client (scenarios re-pointed).
