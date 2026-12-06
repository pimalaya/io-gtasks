//! # Google Tasks client surfaces
//!
//! Two traits and one implementation of them. [`GtasksClient`] and
//! [`GtasksClientAsync`] carry the method surface (`client` feature, no
//! std): implement `run`, which pumps a coroutine over io-http's [`Http`]
//! vocabulary against a transport, and the accessor to the credential,
//! and inherit every method. [`GtasksClientStd`] (`std` feature) is the
//! opinionated blocking implementation: io-http's [`HttpClientStd`], an
//! [`HttpLayer`] keeping one connection per origin over
//! pimalaya-stream's [`NetHost`].
//!
//! The crate picks no TLS provider: the application enables one on
//! pimalaya-stream (`rustls-ring`, `rustls-aws` or `native-tls`), and
//! feature unification hands it to the host. Without one, an `https`
//! request fails at its connection.
//!
//! # Example
//!
//! ```rust,no_run
//! # #[cfg(feature = "std")]
//! # fn main() {
//! use io_gtasks::v1::client::{GtasksClient, GtasksClientStd};
//! use secrecy::SecretString;
//!
//! let http_auth = SecretString::from("Bearer token");
//! let mut client = GtasksClientStd::new(http_auth, Default::default());
//! let lists = client.tasklist_list(&Default::default()).unwrap();
//!
//! for list in &lists.items {
//!     println!("{:?}: {:?}", list.id, list.title);
//! }
//! # }
//! # #[cfg(not(feature = "std"))]
//! # fn main() {}
//! ```
//!
//! [`NetHost`]: pimalaya_stream::net::NetHost
//! [`HttpLayer`]: io_http::layer::HttpLayer
//! [`HttpClientStd`]: io_http::client::HttpClientStd

#[cfg(feature = "std")]
use core::time::Duration;
use core::{fmt, future::Future};

use alloc::boxed::Box;
#[cfg(feature = "std")]
use alloc::{string::String, vec::Vec};

use io_free::io::Io;
#[cfg(feature = "std")]
use io_http::client::{HTTP_READ_TIMEOUT, HttpClient, HttpClientError, HttpClientStd};
use io_http::{
    coroutine::{Http, HttpSendError, http_send_error},
    rfc9110::request::HttpRequest,
};
#[cfg(feature = "std")]
use pimalaya_stream::{net::NetHost, proxy::Proxy, tls::Tls};
use secrecy::SecretString;
use serde::de::DeserializeOwned;

use crate::v1::{
    rest::{
        tasklists::{
            GtasksTaskList, GtasksTaskLists,
            delete::gtasks_tasklist_delete,
            get::gtasks_tasklist_get,
            insert::gtasks_tasklist_insert,
            list::{GtasksTasklistListParams, gtasks_tasklist_list},
            patch::gtasks_tasklist_patch,
            update::gtasks_tasklist_update,
        },
        tasks::{
            GtasksTask, GtasksTasks,
            clear::gtasks_task_clear,
            delete::gtasks_task_delete,
            get::gtasks_task_get,
            insert::gtasks_task_insert,
            list::{GtasksTaskListParams, gtasks_task_list},
            r#move::{GtasksTaskMoveParams, gtasks_task_move},
            patch::gtasks_task_patch,
            update::gtasks_task_update,
        },
    },
    send::{GtasksNoResponse, GtasksSendError, gtasks_send},
};

/// The vocabulary token every client method runs with.
pub const IO: Io<Http> = Io::new();

/// Errors returned by the client surfaces.
#[derive(Debug)]
pub enum GtasksClientError {
    /// A Tasks exchange failed.
    Send(GtasksSendError),
    /// The implementor's own transport failed.
    ///
    /// [`GtasksClientStd`] answers its network failures to the
    /// coroutine, so they come back in its error; this variant is for
    /// failures outside any coroutine, such as a JNI upcall or a
    /// runtime-specific socket error.
    Transport(Box<dyn core::error::Error + Send + Sync>),
}

impl fmt::Display for GtasksClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(err) => fmt::Display::fmt(err, f),
            Self::Transport(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for GtasksClientError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Send(err) => err.source(),
            Self::Transport(err) => err.source(),
        }
    }
}

impl From<GtasksSendError> for GtasksClientError {
    fn from(err: GtasksSendError) -> Self {
        Self::Send(err)
    }
}

impl GtasksClientError {
    /// The HTTP exchange failure this error comes from, if any, whatever
    /// the method: the connection could not be opened
    /// ([`HttpSendError::Connect`], no byte of the request written), was
    /// lost or interrupted once the exchange started
    /// ([`HttpSendError::Net`]), or the response could not be read
    /// ([`HttpSendError::Send`]).
    ///
    /// `None` for a failure of the Tasks API's own: a status, a redirect,
    /// a response that does not parse, an argument refused; and `None`
    /// for a request refused before any byte of it was sent
    /// ([`HttpSendError::is_refused`]), which fails the same way when sent
    /// again.
    ///
    /// It walks the source chain with io-http's [`http_send_error`], so
    /// that a caller tells a network failure from a refusal without
    /// matching every method's error.
    pub fn http_send_error(&self) -> Option<&HttpSendError> {
        match self {
            Self::Transport(err) => http_send_error(err.as_ref()),
            err => http_send_error(err),
        }
    }
}

/// Emits the [`GtasksClient`] and [`GtasksClientAsync`] method surfaces
/// from a single list of delegations.
///
/// Both traits carry the same one-line bodies, differing only in whether
/// they hand back a value or a future. Writing them twice is how two
/// implementations of one thing drift apart, so the list is written once
/// and expanded twice.
///
/// The invocation opens with `|auth|`, the name its coroutine expressions
/// give the credential: each generated body clones it out of the client
/// first, so that the coroutine borrows nothing of the client `run` takes
/// mutably.
macro_rules! gtasks_client_methods {
    (
        |$a:ident|
        $(
            $(#[$meta:meta])*
            fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $out:ty {
                $coroutine:expr
            }
        )*
    ) => {
        /// Blocking Google Tasks method surface: implement [`run`] and the
        /// credential accessor, and inherit every method.
        ///
        /// [`GtasksClientStd`] (`std` feature) implements it over io-http's
        /// `HttpClientStd`; a caller whose transport is its own (an
        /// application host, a platform HTTP stack, a JNI upcall bridge, an
        /// in-memory test double) implements the same two methods,
        /// answering [`HttpSend`], and gets the rest.
        ///
        /// [`run`] takes any future, as io-free pumps them: a coroutine of
        /// another vocabulary, or a future that is no coroutine at all,
        /// compiles and panics at its first resume. The methods below run
        /// over [`Http`].
        ///
        /// The host stamps the network profile: a method asks with the
        /// default [`NetProfile`], and a host serving several backends sets
        /// the profile of the one whose coroutine it runs on each request
        /// before answering it ([`HttpYield::set_profile`]).
        ///
        /// The coroutines read with no deadline of their own: [`run`]
        /// bounds each read, as [`GtasksClientStd`] does with the
        /// `read_timeout` of its `HttpClientStd`, or a server gone silent
        /// blocks the run for ever.
        ///
        /// A host hands a 3xx response back unchanged and never follows it
        /// itself: every request carries the `Authorization` of
        /// [`Self::http_auth`], which following would send to an origin
        /// the coroutine never chose. A platform stack following redirects
        /// by default must have that turned off. No Tasks method follows a
        /// redirect: a 3xx fails it with
        /// [`GtasksSendError::UnexpectedRedirect`]. A coroutine for which a
        /// redirect belongs to the protocol would ask io-http's
        /// [`HttpRedirectDecide`] first, which the host answers to decide;
        /// none here does.
        ///
        /// A host may resend a safe request: io-http's layer, which
        /// [`GtasksClientStd`] runs, sends a GET once more on a new
        /// connection when a reused one fails before any byte of the
        /// response. It never sends a write again: a PUT, a PATCH, a POST
        /// or a DELETE lost that way is written once and fails with the
        /// network error that lost it, which
        /// [`GtasksClientError::http_send_error`] finds. Its first attempt
        /// may have landed, so read the resource again before sending it
        /// again: sent again, a landed [`task_delete`] reads as a 404, a
        /// landed [`task_update`] guarded by an etag as a 412.
        ///
        /// The trait is not dyn-compatible, because [`run`] is generic.
        ///
        /// [`run`]: Self::run
        /// [`task_delete`]: Self::task_delete
        /// [`task_update`]: Self::task_update
        /// [`HttpSend`]: io_http::coroutine::HttpSend
        /// [`HttpRedirectDecide`]: io_http::coroutine::HttpRedirectDecide
        /// [`HttpYield::set_profile`]: io_http::coroutine::HttpYield::set_profile
        /// [`NetProfile`]: io_free::net::NetProfile
        pub trait GtasksClient {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
            where
                F: Future<Output = Result<T, E>>,
                GtasksClientError: From<E>;

            /// The `Authorization` header value every request carries
            /// (`Bearer <token>`).
            fn http_auth(&self) -> &SecretString;

            /// Sends `request` as it is ([`gtasks_send`]) and parses the
            /// 2xx body into `T`: the passthrough, for a request the
            /// methods below do not cover. Build it with
            /// [`gtasks_request`](crate::v1::send::gtasks_request) and
            /// [`Self::http_auth`].
            fn raw<T: DeserializeOwned>(
                &mut self,
                request: HttpRequest,
            ) -> Result<T, GtasksClientError> {
                self.run(gtasks_send(IO, request))
            }

            $(
                $(#[$meta])*
                fn $name(&mut self, $($arg: $ty),*) -> Result<$out, GtasksClientError> {
                    let auth = self.http_auth().clone();
                    self.run(async move {
                        let $a = &auth;
                        $coroutine.await
                    })
                }
            )*
        }

        /// Async Google Tasks method surface, the [`GtasksClient`] twin
        /// for callers whose transport is a future.
        ///
        /// The coroutines know nothing of the runtime: [`run`] answers their
        /// requests with the transport's own futures between two resumes.
        /// The `Send` bounds keep every method spawnable: a plain `async fn`
        /// in a trait cannot promise that the future it returns is `Send`,
        /// so the return types are spelled out as `impl Future<..> + Send`,
        /// with `Send` as a supertrait so `&mut Self` carries through, as
        /// io-http's `HttpClientAsync`. [`GtasksClient`] carries no such
        /// bound: a blocking call returns a value, and requiring `Send`
        /// there would exclude a client built on a thread-affine handle.
        ///
        /// What [`GtasksClient`] says of the profile, of the read
        /// deadline, of redirects and of resends holds here: a host stamps
        /// the profile ([`HttpYield::set_profile`]), bounds each read,
        /// hands a 3xx response back unchanged, never following it, and
        /// may resend a GET once on a new connection, never a write, which
        /// fails with its network error, written once.
        ///
        /// [`run`]: Self::run
        /// [`HttpYield::set_profile`]: io_http::coroutine::HttpYield::set_profile
        pub trait GtasksClientAsync: Send {
            /// Runs a coroutine over [`Http`] to completion, answering its
            /// requests against the transport.
            fn run<F, T, E>(
                &mut self,
                coroutine: F,
            ) -> impl Future<Output = Result<T, GtasksClientError>> + Send
            where
                F: Future<Output = Result<T, E>> + Send,
                T: Send,
                E: Send,
                GtasksClientError: From<E>;

            /// The `Authorization` header value every request carries
            /// (`Bearer <token>`).
            fn http_auth(&self) -> &SecretString;

            /// Sends `request` as it is ([`gtasks_send`]) and parses the
            /// 2xx body into `T`: the passthrough.
            fn raw<T: DeserializeOwned + Send>(
                &mut self,
                request: HttpRequest,
            ) -> impl Future<Output = Result<T, GtasksClientError>> + Send {
                async move { self.run(gtasks_send(IO, request)).await }
            }

            $(
                $(#[$meta])*
                fn $name(
                    &mut self,
                    $($arg: $ty),*
                ) -> impl Future<Output = Result<$out, GtasksClientError>> + Send {
                    let auth = self.http_auth().clone();

                    async move {
                        let coroutine = async move {
                            let $a = &auth;
                            $coroutine.await
                        };

                        self.run(coroutine).await
                    }
                }
            )*
        }
    };
}

gtasks_client_methods! {
    |auth|

    /// Lists the task lists of the user (`tasklists.list`,
    /// [`gtasks_tasklist_list`]).
    fn tasklist_list(params: &GtasksTasklistListParams<'_>) -> GtasksTaskLists {
        gtasks_tasklist_list(IO, auth, params)
    }

    /// Gets a task list by id (`tasklists.get`, [`gtasks_tasklist_get`]).
    fn tasklist_get(tasklist_id: &str) -> GtasksTaskList {
        gtasks_tasklist_get(IO, auth, tasklist_id)
    }

    /// Creates a task list (`tasklists.insert`,
    /// [`gtasks_tasklist_insert`]).
    fn tasklist_insert(tasklist: &GtasksTaskList) -> GtasksTaskList {
        gtasks_tasklist_insert(IO, auth, tasklist)
    }

    /// Replaces a task list (`tasklists.update`,
    /// [`gtasks_tasklist_update`]).
    fn tasklist_update(tasklist_id: &str, tasklist: &GtasksTaskList) -> GtasksTaskList {
        gtasks_tasklist_update(IO, auth, tasklist_id, tasklist)
    }

    /// Patches a task list (`tasklists.patch`,
    /// [`gtasks_tasklist_patch`]).
    fn tasklist_patch(tasklist_id: &str, tasklist: &GtasksTaskList) -> GtasksTaskList {
        gtasks_tasklist_patch(IO, auth, tasklist_id, tasklist)
    }

    /// Deletes a task list (`tasklists.delete`,
    /// [`gtasks_tasklist_delete`]).
    fn tasklist_delete(tasklist_id: &str) -> GtasksNoResponse {
        gtasks_tasklist_delete(IO, auth, tasklist_id)
    }

    /// Lists the tasks of a task list (`tasks.list`,
    /// [`gtasks_task_list`]).
    fn task_list(tasklist_id: &str, params: &GtasksTaskListParams<'_>) -> GtasksTasks {
        gtasks_task_list(IO, auth, tasklist_id, params)
    }

    /// Gets a task by id (`tasks.get`, [`gtasks_task_get`]).
    fn task_get(tasklist_id: &str, task_id: &str) -> GtasksTask {
        gtasks_task_get(IO, auth, tasklist_id, task_id)
    }

    /// Creates a task (`tasks.insert`, [`gtasks_task_insert`]),
    /// optionally under a parent and after a sibling.
    fn task_insert(
        tasklist_id: &str,
        task: &GtasksTask,
        parent: Option<&str>,
        previous: Option<&str>,
    ) -> GtasksTask {
        gtasks_task_insert(IO, auth, tasklist_id, task, parent, previous)
    }

    /// Replaces a task (`tasks.update`, [`gtasks_task_update`]),
    /// optionally guarded by the etag a read returned.
    fn task_update(
        tasklist_id: &str,
        task_id: &str,
        task: &GtasksTask,
        if_match: Option<&str>,
    ) -> GtasksTask {
        gtasks_task_update(IO, auth, tasklist_id, task_id, task, if_match)
    }

    /// Patches a task (`tasks.patch`, [`gtasks_task_patch`]),
    /// optionally guarded by the etag a read returned.
    fn task_patch(
        tasklist_id: &str,
        task_id: &str,
        task: &GtasksTask,
        if_match: Option<&str>,
    ) -> GtasksTask {
        gtasks_task_patch(IO, auth, tasklist_id, task_id, task, if_match)
    }

    /// Deletes a task (`tasks.delete`, [`gtasks_task_delete`]),
    /// optionally guarded by the etag a read returned.
    fn task_delete(
        tasklist_id: &str,
        task_id: &str,
        if_match: Option<&str>,
    ) -> GtasksNoResponse {
        gtasks_task_delete(IO, auth, tasklist_id, task_id, if_match)
    }

    /// Moves a task under another parent, after another sibling or to
    /// another list (`tasks.move`, [`gtasks_task_move`]).
    fn task_move(
        tasklist_id: &str,
        task_id: &str,
        params: &GtasksTaskMoveParams<'_>,
    ) -> GtasksTask {
        gtasks_task_move(IO, auth, tasklist_id, task_id, params)
    }

    /// Hides the completed tasks of a task list (`tasks.clear`,
    /// [`gtasks_task_clear`]).
    fn task_clear(tasklist_id: &str) -> GtasksNoResponse {
        gtasks_task_clear(IO, auth, tasklist_id)
    }
}

/// Optional settings for [`GtasksClientStd`].
///
/// The default uses the TLS backend default, resolves the proxy from the
/// environment and waits io-http's [`HTTP_READ_TIMEOUT`], 60 s, for a
/// read.
#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
#[derive(Clone, Debug)]
pub struct GtasksClientStdOptions {
    /// How `https` connections are secured. A non-empty `tls.rustls.alpn`
    /// replaces the ALPN protocols offered; empty, the default, offers
    /// [`GtasksClientStd::default_alpn`] (`http/1.1`).
    pub tls: Tls,
    /// How the connections reach the API: [`Proxy::System`] resolves it
    /// from the environment, [`Proxy::None`] connects directly.
    pub proxy: Proxy,
    /// How long a read waits for the server, `None` waiting for ever. It
    /// bounds the connect, the TLS handshake and each write too.
    pub read_timeout: Option<Duration>,
}

#[cfg(feature = "std")]
impl Default for GtasksClientStdOptions {
    fn default() -> Self {
        Self {
            tls: Tls::default(),
            proxy: Proxy::default(),
            read_timeout: Some(HTTP_READ_TIMEOUT),
        }
    }
}

/// Std-blocking Google Tasks client: io-http's [`HttpClientStd`],
/// keeping one connection per origin, plus the credential.
///
/// Nothing is sent until the first method runs: the connection opens as
/// the requests need it. Every task list is addressed explicitly by id,
/// `@default` being the alias of the default list of the user.
///
/// The layer resends a request of a safe method (GET) once on a new
/// connection when a reused one fails before any byte of the response. A
/// write lost that way is written once and fails with the network error
/// that lost it ([`GtasksClientError::http_send_error`]): its first attempt
/// may have landed, so read the resource again before sending it again,
/// since a landed delete would then fail with a 404, and a landed
/// update guarded by an etag with a 412.
#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
pub struct GtasksClientStd {
    http: HttpClientStd,
    /// The `Authorization` header value added to every request
    /// (`Bearer <token>`), to replace before the token expires.
    pub http_auth: SecretString,
}

#[cfg(feature = "std")]
impl GtasksClient for GtasksClientStd {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
    where
        F: Future<Output = Result<T, E>>,
        GtasksClientError: From<E>,
    {
        let coroutine = async { Ok::<_, HttpClientError>(coroutine.await) };

        match self.http.run(coroutine) {
            Ok(output) => Ok(output?),
            Err(err) => Err(GtasksClientError::Transport(Box::new(err))),
        }
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

#[cfg(feature = "std")]
impl GtasksClientStd {
    /// Builds a client sending `http_auth`, the whole `Authorization`
    /// header value (`Bearer <token>`), with every request, its
    /// connections opened with the TLS and the proxy of `opts` as the
    /// requests need them.
    pub fn new(http_auth: SecretString, opts: GtasksClientStdOptions) -> Self {
        let GtasksClientStdOptions {
            tls,
            proxy,
            read_timeout,
        } = opts;

        let alpn = tls.rustls.alpn.clone();
        let mut http = HttpClientStd::new(NetHost::new(tls, proxy));
        http.read_timeout = read_timeout;

        if !alpn.is_empty() {
            http.layer().alpn = alpn;
        }

        Self { http, http_auth }
    }

    /// Default ALPN list for Tasks TLS handshakes: `["http/1.1"]`.
    pub fn default_alpn() -> Vec<String> {
        HttpClientStd::default_alpn()
    }

    /// The HTTP client answering the requests: its layer (ALPN, head
    /// limit, probe) and its read timeout are the Tasks client's.
    pub fn http(&mut self) -> &mut HttpClientStd {
        &mut self.http
    }
}

#[cfg(feature = "std")]
impl fmt::Debug for GtasksClientStd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GtasksClientStd")
            .field("http_auth", &self.http_auth)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use core::{future::Future, mem};

    use alloc::{borrow::ToOwned, boxed::Box, string::String, vec, vec::Vec};

    use io_free::net::NetError;
    use io_http::{
        client::HttpClientError,
        coroutine::{HttpOutput, HttpSendError},
        rfc9112::send::Http11SendError,
    };
    use secrecy::SecretString;

    use crate::{
        script::*,
        v1::{
            client::{GtasksClient, GtasksClientAsync, GtasksClientError},
            send::{GtasksSendError, gtasks_api_url, gtasks_request},
        },
    };

    /// A client answering each request with the next canned reply, and
    /// keeping the request lines it was asked.
    struct Scripted {
        replies: Vec<HttpOutput<'static>>,
        lines: Vec<String>,
        http_auth: SecretString,
    }

    impl Scripted {
        fn new(replies: Vec<HttpOutput<'static>>) -> Self {
            Self {
                replies,
                lines: Vec::new(),
                http_auth: SecretString::from("Bearer fake-token"),
            }
        }
    }

    impl GtasksClient for Scripted {
        fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
        where
            F: Future<Output = Result<T, E>>,
            GtasksClientError: From<E>,
        {
            let run = script(coroutine, mem::take(&mut self.replies));

            for request in run.requests() {
                let wire = request.to_http_11_vec().unwrap();
                let wire = String::from_utf8(wire).unwrap();
                self.lines.extend(wire.lines().next().map(str::to_owned));
            }

            Ok(run.output?)
        }

        fn http_auth(&self) -> &SecretString {
            &self.http_auth
        }
    }

    /// A method runs its coroutine over the implementor, with the
    /// credential of the client.
    #[test]
    fn a_method_runs_over_the_implementor() {
        let mut client = Scripted::new(vec![ok(br#"{"id":"task-1"}"#)]);
        let task = client.task_get("list-1", "task-1").unwrap();

        assert_eq!(task.id.as_deref(), Some("task-1"));
        assert_eq!(
            client.lines,
            ["GET /tasks/v1/lists/list-1/tasks/task-1 HTTP/1.1"]
        );
    }

    /// An async client whose transport is never reached.
    struct Detached {
        http_auth: SecretString,
    }

    impl GtasksClientAsync for Detached {
        async fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
        where
            F: Future<Output = Result<T, E>> + Send,
            T: Send,
            E: Send,
            GtasksClientError: From<E>,
        {
            drop(coroutine);
            let err = GtasksSendError::InvalidRequest("detached".into());
            Err(GtasksClientError::Send(err))
        }

        fn http_auth(&self) -> &SecretString {
            &self.http_auth
        }
    }

    fn assert_send<T: Send>(_: T) {}

    /// The futures of the async twin move onto a spawned task.
    #[test]
    fn async_methods_are_send() {
        let mut client = Detached {
            http_auth: SecretString::from("Bearer fake-token"),
        };

        assert_send(client.tasklist_list(&Default::default()));
        assert_send(client.task_list("@default", &Default::default()));
        assert_send(client.task_patch("list-1", "task-1", &Default::default(), Some("\"e\"")));
        assert_send(client.task_move("list-1", "task-1", &Default::default()));
        assert_send(
            client.raw::<serde_json::Value>(
                gtasks_request(
                    &SecretString::from("Bearer t"),
                    "GET",
                    gtasks_api_url(&["users", "@me", "lists"]).unwrap(),
                )
                .unwrap(),
            ),
        );
    }

    /// The same network failure reads the same whatever the method, and a
    /// failure of the Tasks API's own reads as none.
    #[test]
    fn http_send_error_tells_the_network_from_a_refusal() {
        let connect = fail(HttpSendError::Connect(NetError::TimedOut));
        let mut client = Scripted::new(vec![connect]);
        let err = client.tasklist_list(&Default::default()).unwrap_err();
        assert!(
            matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
            "{err:?}"
        );

        let lost = fail(HttpSendError::Net(NetError::Eof));
        let mut client = Scripted::new(vec![lost]);
        let err = client.task_delete("list-1", "task-1", None).unwrap_err();
        assert!(
            matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
            "{err:?}"
        );

        let cut = fail(HttpSendError::Send(Http11SendError::Eof));
        let mut client = Scripted::new(vec![cut]);
        let err = client.task_clear("list-1").unwrap_err();
        assert!(
            matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
            "{err:?}"
        );

        let refused = fail(HttpSendError::UrlMissingHost);
        let mut client = Scripted::new(vec![refused]);
        let err = client.tasklist_get("@default").unwrap_err();
        assert!(err.http_send_error().is_none(), "{err:?}");

        let mut client = Scripted::new(vec![send(403, b"")]);
        let err = client.task_get("list-1", "task-1").unwrap_err();
        assert!(err.http_send_error().is_none(), "{err:?}");
        assert!(
            matches!(&err, GtasksClientError::Send(err) if err.status() == Some(403)),
            "{err:?}"
        );

        let transport = HttpClientError::Send(HttpSendError::Net(NetError::Interrupted));
        let err = GtasksClientError::Transport(Box::new(transport));
        assert!(matches!(
            err.http_send_error(),
            Some(HttpSendError::Net(NetError::Interrupted))
        ));
    }

    /// The passthrough sends the request as it is, its credential the one
    /// the caller put in it.
    #[test]
    fn raw_sends_the_request_as_it_is() {
        let mut client = Scripted::new(vec![ok(br#"{"items":[]}"#)]);
        let url = gtasks_api_url(&["users", "@me", "lists"]).unwrap();
        let request = gtasks_request(client.http_auth(), "GET", url).unwrap();
        let lists: serde_json::Value = client.raw(request).unwrap();

        assert_eq!(lists, serde_json::json!({ "items": [] }));
        assert_eq!(client.lines, ["GET /tasks/v1/users/@me/lists HTTP/1.1"]);
    }

    /// The std client offers `http/1.1` through ALPN unless the options
    /// name protocols of their own, which replace it, and reads at 60 s
    /// by default.
    #[cfg(feature = "std")]
    #[test]
    fn std_client_offers_http11_unless_the_options_name_protocols() {
        use alloc::string::ToString;
        use core::time::Duration;

        use crate::v1::client::{GtasksClientStd, GtasksClientStdOptions};

        let auth = SecretString::from("Bearer t");
        let mut client = GtasksClientStd::new(auth.clone(), Default::default());
        assert_eq!(client.http().layer().alpn, ["http/1.1"]);
        assert_eq!(client.http().read_timeout, Some(Duration::from_secs(60)));

        let mut opts = GtasksClientStdOptions::default();
        opts.tls.rustls.alpn = vec!["h2".to_string()];
        opts.read_timeout = None;
        let mut client = GtasksClientStd::new(auth, opts);
        assert_eq!(client.http().layer().alpn, ["h2"]);
        assert_eq!(client.http().read_timeout, None);
    }

    /// Each message of an error's chain says its own level only: none
    /// repeats the message of a source below it, which a caller prints
    /// by walking `source()`.
    #[test]
    fn no_error_message_repeats_its_source() {
        use alloc::string::ToString;
        use core::error::Error;

        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let lost = || HttpSendError::Connect(NetError::Eof);
        let url = || url::Url::parse("no scheme").unwrap_err();

        #[allow(unused_mut)]
        let mut errors: Vec<Box<dyn Error>> = vec![
            Box::new(GtasksSendError::Send(lost())),
            Box::new(GtasksSendError::SerializeRequest(json())),
            Box::new(GtasksSendError::ParseResponse(json())),
            Box::new(GtasksSendError::ParseUrl(url())),
            Box::new(GtasksClientError::from(GtasksSendError::Send(lost()))),
            Box::new(GtasksClientError::Transport(Box::new(
                HttpClientError::Send(lost()),
            ))),
        ];

        #[cfg(feature = "ical")]
        {
            use crate::v1::rest::tasks::GtasksTask;

            let err = GtasksTask::from_ical(b"BEGIN:VTODO\r\n").unwrap_err();
            errors.push(Box::new(err));
        }

        for err in errors {
            let top = err.to_string();
            let mut cur = err.source();

            while let Some(source) = cur {
                assert!(
                    !top.contains(&source.to_string()),
                    "{top:?} repeats {source}"
                );
                cur = source.source();
            }
        }
    }
}
