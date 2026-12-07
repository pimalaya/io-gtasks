#![no_std]
#![deny(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

//! # io-gtasks
//!
//! I/O-free coroutines for the [Google Tasks REST API] on
//! [io-free](io_free): every method is a plain `async fn` asking
//! [io-http]'s `HttpSend` of its host instead of performing I/O itself
//! (the request and the network profile it connects with go up, an owned
//! response comes back). Who answers it is the application's choice:
//! io-http's layer over io-free's network requests, one connection per
//! origin, or an HTTP stack of its own. The `std` feature ships a
//! ready-made blocking client for callers who just want a working one.
//!
//! [Google Tasks REST API]: https://developers.google.com/workspace/tasks/reference/rest
//! [io-http]: https://docs.rs/io-http
//!
//! io-gtasks is the tasks sibling of [io-gmail] (mail), [io-gpeople]
//! (contacts) and [io-gcal] (calendar): same shape, same vendor, a
//! fourth Google API. The crate name carries the vendor because "tasks"
//! alone says nothing about who serves them.
//!
//! [io-gmail]: https://docs.rs/io-gmail
//! [io-gpeople]: https://docs.rs/io-gpeople
//! [io-gcal]: https://docs.rs/io-gcal
//!
//! ## Layers and features
//!
//! 1. **I/O-free coroutines** (`client` feature, on by default,
//!    `no_std`): the whole Tasks REST logic, bound by `Yields<HttpSend>`
//!    only. Without it the crate keeps the `no_std` resource types and
//!    the `ical` projection.
//! 2. **Client surfaces** ([`v1::client`], `client` feature): the
//!    [`GtasksClient`](v1::client::GtasksClient) and
//!    [`GtasksClientAsync`](v1::client::GtasksClientAsync) trait pair,
//!    every method a default over `run`, with no std; and, under the
//!    `std` feature (implying `connect`, which implies `client`),
//!    [`GtasksClientStd`](v1::client::std::GtasksClientStd), io-http's
//!    blocking client over pimalaya-stream's `NetHost`. The crate picks
//!    no TLS provider: the application enables one on pimalaya-stream.
//!    Its options,
//!    [`GtasksClientOptions`](v1::client::connect::GtasksClientOptions),
//!    need no runtime: the `connect` feature gives them alone.
//!
//! The `ical` feature adds the iCalendar projection of a task onto a
//! VTODO and back, in [`v1::rest::tasks::ical`].
//!
//! ## Everything lives under v1
//!
//! The Tasks REST API is versioned (`/tasks/v1/`), so the crate is
//! too: everything lives under [`v1`].
//!
//! ## The exchange
//!
//! A Tasks call is a single HTTP request/response, so every REST
//! coroutine is a thin wrapper around one shared exchange,
//! [`v1::send::gtasks_send`]: it sends the authorized request built by
//! [`v1::send::gtasks_request`], [`v1::send::gtasks_request_json`] or
//! [`v1::send::gtasks_request_with`] (the `Authorization` header value,
//! JSON in and out, an optional entity tag guard) and parses either the
//! 2xx body or the Tasks error envelope into
//! [`v1::send::GtasksSendError`], whose [`v1::send::GtasksApiError`]
//! keeps the reasons and the delay the server asked for, since the core
//! cannot wait by itself. Redirects are never followed: a 3xx fails with
//! [`v1::send::GtasksSendError::UnexpectedRedirect`]. Connections are the
//! host's: no output carries a keep-alive flag. Empty 2xx bodies (delete,
//! clear) deserialize into the [`v1::send::GtasksNoResponse`] unit
//! marker.
//!
//! Every request carries the default `NetProfile` and body bound: a host
//! serving several backends sets the profile of the backend whose
//! coroutine it runs.
//!
//! ## Naming
//!
//! Public items follow `<Domain><Target><Verb><Ext>`: the domain is
//! `Gtasks`, the target-verb pair mirrors the REST method
//! (`gtasks_task_get` for `tasks.get`, `gtasks_tasklist_list` for
//! `tasklists.list`) and the extension distinguishes companions
//! (`Params`, `Error`). The target is singular, a collection-level method
//! included (`gtasks_task_list` lists the tasks of a list,
//! `gtasks_task_clear` clears its completed ones), and a task list is the
//! one-word target `tasklist`, as the REST resource names it. Pure data
//! resources omit the verb and keep the name the reference gives them:
//! [`v1::rest::tasks::GtasksTask`], [`v1::rest::tasks::GtasksTasks`],
//! [`v1::rest::tasklists::GtasksTaskList`] and
//! [`v1::rest::tasklists::GtasksTaskLists`].
//!
//! ## Module layout
//!
//! [`v1::rest`] mirrors the Tasks REST reference one-to-one: each
//! resource is a directory and each method a file named after the API
//! method. Path parameters are percent-encoded segment by segment, so
//! an identifier never reads as a separator.
//!
//! Request bodies take the whole resource by reference
//! (`&GtasksTask`), and its writable fields are
//! [`v1::field::GtasksField`]s: unset fields stay out of the body, null
//! ones are sent as an explicit `null`, which is how a patch clears a
//! field rather than leaving it alone. List and move methods take
//! borrowed `*Params` structs flattened into query pairs by io-http's
//! `http_query_append`, a refused one failing the call; the insert
//! method, carrying two scalar parameters, takes them positionally
//! instead.
//!
//! ## Incremental sync
//!
//! The Tasks API has neither a sync token nor a push channel. A
//! consumer keeping a local copy lists each task list with
//! `updatedMin` set to the greatest `updated` it last saw, plus
//! `showDeleted` and `showHidden`, so that deletions and the tasks
//! completed in another client come back as well. A deleted task stays
//! listable, flagged `deleted`; a task moved to another list keeps its
//! id and leaves nothing behind, so tasks are keyed by id across lists.
//!
//! ## Authentication
//!
//! io-gtasks does no OAuth itself: the API only accepts OAuth 2.0
//! bearer tokens, so the credential is the `Authorization` header value
//! `Bearer <token>`, held as a `SecretString`, and minting or refreshing
//! the token is the caller's responsibility.
//!
//! ## Logging
//!
//! Coroutines pair a `debug!` lifecycle line with one `trace!` per input
//! variable when they start, request bodies apart (the task or the task
//! list a write sends is never logged), and a `debug!` plus
//! `trace!("out: ...")` when they complete, the parsed response included
//! (the task or the task list the server returns); the crate never logs
//! above `debug!`. A URL is logged through io-http's `HttpUrlLog`: its
//! userinfo marked `[REDACTED]@`, its query values redacted behind their
//! keys.
//!
//! ## Example
//!
//! A host answering `HttpSend` itself, with an HTTP stack of its own,
//! matches it in its own loop:
//!
//! ```rust
//! # #[cfg(feature = "client")]
//! # fn main() {
//! use std::pin::pin;
//!
//! use io_free::{
//!     buffer::ReadBufferNone,
//!     io::Io,
//!     pump::{Pump, PumpState},
//! };
//! use io_gtasks::v1::rest::tasks::list::{
//!     GtasksTaskListParams, gtasks_task_list,
//! };
//! use io_http::{
//!     coroutine::{Http, HttpOutput, HttpSendError, HttpSendParams, HttpYield},
//!     rfc9110::{response::HttpResponse, status::HttpStatusCode},
//! };
//! use secrecy::SecretString;
//!
//! /// The platform's own HTTP stack.
//! fn platform_send(
//!     params: HttpSendParams,
//! ) -> Result<HttpResponse, HttpSendError> {
//!     assert_eq!(params.request.url.path(), "/tasks/v1/lists/@default/tasks");
//!
//!     Ok(HttpResponse {
//!         status: HttpStatusCode(200),
//!         version: "HTTP/1.1".into(),
//!         headers: Vec::new(),
//!         body: br#"{"items":[{"id":"task-1","title":"Buy milk"}]}"#.to_vec(),
//!     })
//! }
//!
//! let auth = SecretString::from("Bearer token");
//! let params = GtasksTaskListParams {
//!     max_results: Some(100),
//!     ..Default::default()
//! };
//! let io = Io::<Http>::new();
//! let coroutine = pin!(gtasks_task_list(io, &auth, "@default", &params));
//! let buffers = ReadBufferNone::default();
//! let mut pump = Pump::<Http, _, _>::new(coroutine, buffers);
//!
//! let tasks = loop {
//!     match pump.resume() {
//!         PumpState::Yielded {
//!             request: HttpYield::Send(params),
//!             answer,
//!         } => answer.reply(HttpOutput::Send(platform_send(params))),
//!         PumpState::Yielded { .. } => unreachable!("no stream asked"),
//!         PumpState::Complete(tasks) => break tasks.unwrap(),
//!     }
//! };
//!
//! assert_eq!(tasks.items[0].title.as_deref(), Some("Buy milk"));
//! # }
//! # #[cfg(not(feature = "client"))]
//! # fn main() {}
//! ```

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod v1;
