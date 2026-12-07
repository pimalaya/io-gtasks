---
cairn: change
id: shared-query-serializer
status: landed
created: 2026-12-07
---

# The query serializer is io-http's

## Why

The coroutine-v2 audit of 2026-12-06 found five copies of one serde serializer flattening a parameter struct into URL query pairs, src/v1/query.rs being one of them. io-http now holds the family's single copy, `io_http::rfc3986::query`, behind its `serde` feature (io-http `coroutine-v2` 08724f7, its cairn/changes/archive/query-serializer). The copy of this crate also swallowed a failure: `to_query_pairs` ended in `unwrap_or_default()`, so parameters the serializer refused sent their request with no query at all and no error.

## What

- src/v1/query.rs and tests/query.rs removed; io-http's own tests/query.rs holds the merged tests of the five copies.
- `client` turns on io-http's `serde` feature.
- The three call sites (`gtasks_tasklist_list`, `gtasks_task_list`, `gtasks_task_move`) build their URL with `http_query_append(&mut url, params)?`, and the three `skip_serializing_if` attributes of `GtasksTaskListParams` name `http_query_is_false`.
- A refused parameter fails the call with `GtasksSendError::InvalidRequest`, through `From<HttpQuerySerializeError> for GtasksSendError`, shaped as io-gmail's conversion of its own query error: the reason holds the serializer's message and nothing returns it as a source.
- No URL changes: `http_query_append` keeps the rule of `append_query_pairs`, no bare `?` when nothing is serialized.
- The pumps over `Http`, a vocabulary that never reads, take io-free's `ReadBufferNone` in place of `ReadBuffer::new(1, 1)`: the example of src/lib.rs, src/script.rs and tests/common/mod.rs.
- The lock moves io-http from 8e83850 to 08724f7 and io-free from 45a7cce to 840cad1.

## Limits

No parameter struct of the crate holds a value the serializer refuses: every field is a string, a number, a flag or an option of one. The failure cannot be provoked through a coroutine today, so the test runs the two lines every call site builds its URL with over a struct of its own. The conversion guards a field of another shape added later.

Capabilities: api.
