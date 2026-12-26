---
cairn: delta
change: shared-query-serializer
---

## ADDED Requirements

### Requirement: Query parameters are serialized by io-http
A parameter struct SHALL reach the URL through io-http's `rfc3986::query` (`http_query_append`), which the `client` feature turns on with io-http's `serde` feature; the crate SHALL hold no query serializer of its own. Parameters the serializer refuses SHALL fail the call with `GtasksSendError::InvalidRequest` before any request is asked, its reason holding the serializer's message, which nothing returns as a source; the request SHALL NOT go out without its query.

#### Scenario: A parameter of a shape the query cannot carry
- GIVEN parameters holding a tuple, which the serializer refuses
- WHEN a URL is built as the list and move coroutines build theirs
- THEN the call fails with `InvalidRequest`, "Invalid Tasks request: HTTP serialize query failed: parameters must be a flat struct of scalars and sequences", and has no source

## MODIFIED Requirements

## REMOVED Requirements
