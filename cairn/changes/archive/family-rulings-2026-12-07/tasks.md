---
cairn: tasks
change: family-rulings-2026-12-07
---

- [x] Baseline: 83 passed, 5 ignored (27 unit tests in src/), guard 41 hits
- [x] Ruling 1: scripted host to tests/scripted/, public-API tests to tests/, the private one kept in src/ without `super::`
- [x] Ruling 2: `GtasksClientStdOptions` renamed `GtasksClientOptions` (examples, tests, docs, spec)
- [x] Ruling 3: client.rs split into client/error.rs, client/std.rs, client/connect.rs, `connect` feature
- [x] Ruling 5: module headers, import and item order, guard at zero
- [x] Gate: tests, clippy, feature checks, docs, cairn, guard; spec folded, log written, CHANGELOG
