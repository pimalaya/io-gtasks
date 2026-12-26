---
cairn: delta
change: coroutine-v2
---

# Delta

Every requirement of cairn/spec/api.md naming a coroutine struct names its function after this change (`GtasksTaskGet` gives `gtasks_task_get`, `GtasksTasksList` gives `gtasks_task_list`, `GtasksTaskListsList` gives `gtasks_tasklist_list`, `GtasksTasksClear` gives `gtasks_task_clear`), and "when the request is built" reads "before any request is asked", its behaviour unchanged unless a block below says otherwise. cairn/spec/ical.md and cairn/spec/sync.md do not change.

## ADDED Requirements

### Requirement: Every method is an async fn asking HttpSend (api)
Every coroutine SHALL be a plain `async fn` on io-free taking `Io<V>`, the `Authorization` header value as a `&SecretString`, then the arguments of master's `new`, and SHALL bound its vocabulary by `Yields<HttpSend>` only, so that a host answers it with io-http's layer or with an HTTP stack of its own. Every call SHALL go through one exchange, `gtasks_send`, asking one `HttpSend` with the default `NetProfile` and body bound; a coroutine failing before its request (an id refused, an etag refused, a body that does not serialise, a credential refused) SHALL ask nothing. No output SHALL carry `keep_alive`: connections are the host's.

#### Scenario: A platform HTTP stack
- GIVEN a host answering `HttpSend` with its own stack
- WHEN `gtasks_task_list` runs on `@default`
- THEN the host receives one `GET /tasks/v1/lists/@default/tasks`, with the default profile, and the coroutine completes with the tasks it answered, no network request asked

### Requirement: Names take a singular target (api)
Coroutines SHALL be named `gtasks_<target>_<verb>` with a singular target, a collection-level method included (`gtasks_task_list`, `gtasks_task_clear`), and the task list target SHALL be the one word `tasklist` (`gtasks_tasklist_get`). The list parameters SHALL be `GtasksTasklistListParams` and `GtasksTaskListParams`. The resource types keep the names the reference gives them (`GtasksTask`, `GtasksTasks`, `GtasksTaskList`, `GtasksTaskLists`).

### Requirement: The client trait pair runs coroutines over Http (client)
`GtasksClient` and `GtasksClientAsync`, `GtasksClientError` and `IO` SHALL build under the `client` feature with no std, pulling neither pimalaya-stream nor `rand`. Each trait SHALL require `run`, running a coroutine over io-http's `Http` vocabulary, and `http_auth` (the whole `Authorization` header value, a `SecretString`), and SHALL give every method as a default over them, from one list expanded twice, named Target_Verb with a singular target (`tasklist_list`, `task_list`, `task_clear`), plus `raw`, which sends a request the caller built through `gtasks_send`; the async twin's futures SHALL be `Send`. `GtasksClientError::http_send_error` SHALL give the `HttpSendError` an exchange failed with, walking the source chain with io-http's `http_send_error`, `None` for a failure of the Tasks API's own and for a request refused before any byte of it was sent.

#### Scenario: A connection lost under a method
- GIVEN a client whose host fails the request with `Net(Eof)`
- WHEN `task_delete` runs
- THEN it fails with `Send(Send(Net(Eof)))` and `http_send_error` gives `Net(Eof)`

### Requirement: A host never follows a redirect (client)
A host answering the requests of `Http` SHALL hand a 3xx response back unchanged and SHALL NOT follow it itself: every request carries the `Authorization` of `http_auth`, which following would send to an origin the coroutine never chose. A coroutine for which a redirect belongs to the protocol asks io-http's `HttpRedirectDecide` first; no Tasks coroutine does. The docs of `GtasksClient` and `GtasksClientAsync` SHALL say so, with the profile the host stamps (`HttpYield::set_profile`) and the read deadline `run` owes the coroutines, which read with none of their own.

### Requirement: The std client keeps one connection per origin (client)
`GtasksClientStd` (`std` feature) SHALL answer the requests of `Http` with io-http's `HttpClientStd`, its `HttpLayer` keeping one connection per origin over pimalaya-stream's `NetHost`, a read waiting `read_timeout`, 60 s by default (`GTASKS_READ_TIMEOUT`), which bounds the connect, the TLS handshake and each write too. It SHALL offer `http/1.1` through ALPN unless `tls.rustls.alpn` names protocols, which then replace it. `GtasksClientStd::new` SHALL take the header value as a `SecretString` and `GtasksClientStdOptions`, and SHALL send nothing. Its `Debug` SHALL NOT show the credential. The crate SHALL pick no TLS provider. The layer resends an idempotent request (GET, PUT, DELETE) once on a new connection when a reused one fails before any byte of the response, io-http's family policy; master never resent. A guarded `tasks.update` or `tasks.delete` whose first attempt landed then fails with 412 (or 404 for a delete), the caller's own write having moved the etag: a caller seeing either after a lost connection reads the resource again before deciding it lost a race.

### Requirement: Request bodies are never logged (api)
No coroutine SHALL log the task or the task list it sends, at any level.

### Requirement: The trace log redacts the URL (api)
The exchange SHALL log the request URL through io-http's `HttpUrlLog`: its userinfo marked `[REDACTED]@`, each query value redacted behind its key, no fragment. Master logged the scheme, host and path only; the keys now show, never the values. The list and move coroutines SHALL still trace their params at start, page tokens and `updatedMin` included, as master did: the URL redaction does not cover them.

## MODIFIED Requirements

### Requirement: One method, one exchange (api)
Each method SHALL be one coroutine asking one `HttpSend` to `https://tasks.googleapis.com/tasks/v1/`, authorized by the `Authorization` value it is given, and completing with the parsed 2xx JSON body, the error envelope as `GtasksSendError::Api`, or `UnexpectedRedirect` carrying the URL a 301, 302, 303, 307 or 308 names, which is never followed. Any other 3xx SHALL fail as its status, `Api`, none of them redirecting (io-http's `HttpRedirect`). A 3xx without a usable location already failed as `Api(status)` on master; the one change is a 300, 304, 305 or 306 carrying a location, which master failed with `UnexpectedRedirect`. An empty 2xx body SHALL parse into `GtasksNoResponse`.

#### Scenario: A redirect carrying a token
- GIVEN a server answering 302 to `https://alice:hunter2@other.example.com/tasks/?token=s3cr3t`
- WHEN `gtasks_send` reads it
- THEN it fails with `UnexpectedRedirect` holding that URL, asks the host no decision, and its message and its `Debug` show `https://[REDACTED]@other.example.com/tasks/?token=[REDACTED]`

### Requirement: A request that would split is refused (api)
An `Authorization` value holding a control character (CR, LF, NUL, tab and DEL included) or an etag holding an ASCII control character SHALL be refused with `GtasksSendError::InvalidRequest` where the request is built, before anything is asked; the error SHALL name the header and never its value. A method or a header name that is not a token, refused by the host's serialiser (io-http's `Http11SendError::InvalidRequest`), SHALL fail with `GtasksSendError::InvalidRequest` too, io-http's layer writing no byte of it. Master refused only CR, LF and NUL in a header value, through `Http11Send`.

#### Scenario: A token holding a line break
- GIVEN an `Authorization` value ending in a line break followed by `X-Injected: 1`
- WHEN the coroutine is first resumed
- THEN it completes with an invalid request error and asks nothing


### Requirement: An API error keeps what a caller backs off on (api)
`GtasksSendError::Api` SHALL carry a `GtasksApiError`: the effective status (`error.code`, else the HTTP status), the message, the reasons of `error.errors[]`, the canonical `error.status`, the reasons of `error.details[]` and the retry delay. It SHALL NOT carry whether the server allows reusing the connection: connections are the host's (master's `keep_alive` field goes). The rest of the requirement is unchanged.

## REMOVED Requirements

### Requirement: The trace log leaves the query out (api)
Replaced by "The trace log redacts the URL": the URL now logs its query keys and a redacted userinfo, so the old title no longer says what it does.
