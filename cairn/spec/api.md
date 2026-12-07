---
cairn: spec
capability: api
status: current
---

# The Tasks API surface

The crate mirrors version 1 of the Tasks REST API: two resources, task lists and tasks, fourteen methods. src/lib.rs describes the code layout; this file states the contract each coroutine keeps.

### Requirement: One method, one exchange
Each method SHALL be one coroutine asking one `HttpSend` to `https://tasks.googleapis.com/tasks/v1/`, authorized by the `Authorization` value it is given, and completing with the parsed 2xx JSON body, the error envelope as `GtasksSendError::Api`, or `UnexpectedRedirect` carrying the URL a 301, 302, 303, 307 or 308 names, which is never followed. Any other 3xx, one without a usable location included, SHALL fail as its status, `Api`, none of them redirecting (io-http's `HttpRedirect`). The message and the `Debug` of `UnexpectedRedirect` SHALL print the URL through io-http's `HttpUrlLog`. An empty 2xx body SHALL parse into `GtasksNoResponse`.

#### Scenario: A redirect carrying a token
- GIVEN a server answering 302 to `https://alice:hunter2@other.example.com/tasks/?token=s3cr3t`
- WHEN `gtasks_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, asks the host no decision, and its message and its `Debug` show `https://[REDACTED]@other.example.com/tasks/?token=[REDACTED]`

### Requirement: Path segments are encoded one by one
A task list or task id SHALL be percent-encoded as one path segment, so an id holding `/`, `?`, `#` or a space never reads as a separator, a query or a fragment. `@default` and `@me` SHALL reach the wire unchanged. An id the URL would not carry as written SHALL be refused with `GtasksSendError::InvalidRequest` before any request is asked: the empty id, `.`, `..`, and an id holding a tab, a line feed or a carriage return.

#### Scenario: An id with reserved characters
- GIVEN the task list id `a/b?c#d` and the task id `x:y z`
- WHEN the task is fetched
- THEN the request line is `GET /tasks/v1/lists/a%2Fb%3Fc%23d/tasks/x:y%20z`

#### Scenario: A dot id
- GIVEN the task id `..`
- WHEN the task is fetched
- THEN it is refused as an invalid request before any request is asked

### Requirement: A request that would split is refused
An `Authorization` value holding a control character (CR, LF, NUL, tab and DEL included) or an etag holding an ASCII control character SHALL be refused with `GtasksSendError::InvalidRequest` where the request is built, before anything is asked; the error SHALL name the header and never its value. A method or a header name that is not a token, refused by the host's serialiser (io-http's `Http11SendError::InvalidRequest`), SHALL fail with `GtasksSendError::InvalidRequest` too, io-http's layer writing no byte of it.

#### Scenario: A token holding a line break
- GIVEN an `Authorization` value ending in a line break followed by `X-Injected: 1`
- WHEN the coroutine is first resumed
- THEN it completes with an invalid request error and asks nothing

### Requirement: An API error keeps what a caller backs off on
`GtasksSendError::Api` SHALL carry a boxed `GtasksApiError`: the effective status (`error.code`, else the HTTP status), the message, the reasons of `error.errors[]`, the canonical `error.status`, the reasons of `error.details[]`, the retry delay and the method of the request, as sent, which `GtasksApiError::parse`, reading a body alone, SHALL leave empty. It SHALL NOT carry whether the server allows reusing the connection: connections are the host's. The retry delay SHALL be the `Retry-After` header in its seconds form, else the `retryDelay` of the envelope; a `Retry-After` date SHALL read as no delay, since the core has no clock to subtract from. `is_rate_limited` SHALL hold for a 429, for a `RESOURCE_EXHAUSTED` status and for a 403 whose reason is `rateLimitExceeded`, `userRateLimitExceeded`, `quotaExceeded` or `RATE_LIMIT_EXCEEDED`, and SHALL NOT hold for `dailyLimitExceeded`. `is_retryable` SHALL hold for a rate limit whatever the method, Google having taken none of it, and for a 500, 502, 503 or 504 only when the method is safe (GET, HEAD, OPTIONS, TRACE): a write answered by a 5xx may have landed, and sent again could apply twice or read as a 404 or a 412; an empty method SHALL read as a write.

#### Scenario: A throttled listing
- GIVEN a 403 answer whose envelope lists the reason `rateLimitExceeded`, with the header `Retry-After: 120`
- WHEN the listing completes
- THEN the error is retryable, rate limited, and its retry delay is 120 seconds

#### Scenario: A deletion answered 503
- GIVEN `gtasks_task_delete` answered 503
- WHEN the caller asks `is_retryable`
- THEN it is false, while a `tasks.get` answered 503 and a deletion answered 429 are worth sending again

### Requirement: Writable fields are tri-state
The writable fields of a task (`title`, `notes`, `status`, `due`, `completed`, `deleted`) and of a task list (`title`) SHALL be `GtasksField`s: an unset field SHALL stay out of the body, a null one SHALL be sent as JSON `null`, which clears the stored value, and a set one as its value. A read SHALL map a missing field to unset and a JSON `null` to null. Read-only fields SHALL be options, sent when set; the server ignores them in a write.

#### Scenario: A patch clearing the notes and the due date
- GIVEN a task whose `notes` and `due` are null and every other field unset
- WHEN it is sent as a patch
- THEN the body is `{"notes":null,"due":null}` and the server drops both while keeping the title

### Requirement: Task writes take an etag guard
`tasks.update`, `tasks.patch` and `tasks.delete` SHALL take an optional etag sent as `If-Match`. A stale etag comes back as HTTP 412, which `GtasksSendError::is_precondition_failed` SHALL recognise. An etag holding an ASCII control character SHALL be refused with `GtasksSendError::InvalidRequest` before any request is asked, since it would end the header line it rides on. Task list writes SHALL take no guard: the server ignores `If-Match` on them.

### Requirement: List flags stay off the wire at their default
`showDeleted`, `showHidden` and `showAssigned` SHALL only be sent when true. `showCompleted`, true by default on the server, SHALL only be sent when the caller sets it, so `Some(false)` is the only way to drop completed tasks. A listing with no parameter SHALL carry no query at all.

### Requirement: An unknown assignment surface reads as unspecified
A `surfaceType` value the crate does not know SHALL read as `GtasksSurfaceType::ContextTypeUnspecified` rather than fail the whole response.

### Requirement: An unknown task status reads as unknown
A `status` value the crate does not know SHALL read as `GtasksTaskStatus::Unknown` rather than fail the whole response. A task holding it SHALL leave `status` out of every body it is written in, so a write never states a status the server did not give.

### Requirement: Inserting and moving take the position
`tasks.insert` SHALL take the parent and the previous sibling positionally and `tasks.move` SHALL take them, plus the destination list, in `GtasksTaskMoveParams`; each one left unset SHALL stay off the query. The `parent` field of a task body SHALL NOT be relied on to nest it: the server ignores it on every write.

### Requirement: Every method is an async fn asking HttpSend
Every coroutine SHALL be a plain `async fn` on io-free taking `Io<V>`, the `Authorization` header value as a `&SecretString`, then the method's own arguments, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every call SHALL go through one exchange, `gtasks_send`, asking one `HttpSend` with the default `NetProfile` and body bound; a coroutine failing before its request (an id refused, an etag refused, a body that does not serialise, a credential refused) SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `gtasks_task_list` runs on `@default`
- THEN the host receives one `GET /tasks/v1/lists/@default/tasks`, with the default profile, and the coroutine completes with the tasks it answered, no network request asked

### Requirement: Names take a singular target
Coroutines SHALL be named `gtasks_<target>_<verb>` with a singular target, a collection-level method included (`gtasks_task_list`, `gtasks_task_clear`), and the task list target SHALL be the one word `tasklist` (`gtasks_tasklist_get`). The list parameters SHALL be `GtasksTasklistListParams` and `GtasksTaskListParams`. The resource types keep the names the reference gives them (`GtasksTask`, `GtasksTasks`, `GtasksTaskList`, `GtasksTaskLists`).

### Requirement: Request bodies are never logged
No coroutine SHALL log the task or the task list it sends, at any level.

### Requirement: The trace log redacts the URL
The exchange SHALL log the request URL through io-http's `HttpUrlLog`: its userinfo marked `[REDACTED]@`, each query value redacted behind its key, no fragment. The list and move coroutines SHALL trace their params at start, page tokens and `updatedMin` included: the URL redaction does not cover them.

### Requirement: An error message says its own level once
Every error SHALL be written by hand, with its own `Display` and `Error`, and no derive crate. A `Display` SHALL never print the error it wraps, which `source()` alone returns, so that a chain walked through `source()` says each level once; a variant holding only a cause opaque to the caller (the reason of `GtasksSendError::InvalidRequest`) MAY print it. A transparent variant (`GtasksSendError::Api`, both variants of `GtasksClientError`) SHALL show its inner error's message and hand on its inner error's source.

#### Scenario: A connection that could not open
- GIVEN `GtasksSendError::Send` holding io-http's `HttpSendError::Connect`
- WHEN its chain is walked through `source()`
- THEN it reads "Tasks HTTP request failed", then io-http's "HTTP send failed: cannot connect", then the network error, no message repeating another

### Requirement: Query parameters are serialized by io-http
A parameter struct SHALL reach the URL through io-http's `rfc3986::query` (`http_query_append`), which the `client` feature turns on with io-http's `serde` feature; the crate SHALL hold no query serializer of its own. Parameters the serializer refuses SHALL fail the call with `GtasksSendError::InvalidRequest` before any request is asked, its reason holding the serializer's message, which nothing returns as a source; the request SHALL NOT go out without its query.

#### Scenario: A parameter of a shape the query cannot carry
- GIVEN parameters holding a tuple, which the serializer refuses
- WHEN a URL is built as the list and move coroutines build theirs
- THEN the call fails with `InvalidRequest`, "Invalid Tasks request: HTTP serialize query failed: parameters must be a flat struct of scalars and sequences", and has no source
