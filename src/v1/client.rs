//! # Google Tasks client surfaces
//!
//! Two traits and one implementation of them. [`GtasksClient`] and
//! [`GtasksClientAsync`] carry the method surface (`client` feature, no
//! std): implement `run`, which pumps a coroutine over io-http's [`Http`]
//! vocabulary against a transport, and the accessor to the credential,
//! and inherit every method. [`GtasksClientStd`] (`std` feature) is the
//! opinionated blocking implementation: io-http's [`HttpClientStd`], an
//! [`HttpLayer`] keeping one connection per origin over
//! pimalaya-stream's [`NetHost`]. Its [`GtasksClientOptions`] (`connect`
//! feature) need no runtime, so a future async client takes them too.
//!
//! The crate picks no TLS provider: the application enables one on
//! pimalaya-stream (`rustls-ring`, `rustls-aws` or `native-tls`), and
//! feature unification hands it to the host. Without one, an `https`
//! request fails at its connection.
//!
//! ## Example
//!
//! ```rust,no_run
//! # #[cfg(feature = "std")]
//! # fn main() {
//! use io_gtasks::v1::client::{GtasksClient, std::GtasksClientStd};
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

//! [`GtasksClientStd`]: crate::v1::client::std::GtasksClientStd
//! [`GtasksClientOptions`]: crate::v1::client::connect::GtasksClientOptions

#[cfg(feature = "connect")]
#[cfg_attr(docsrs, doc(cfg(feature = "connect")))]
pub mod connect;
pub mod error;
#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
pub mod std;

use core::future::Future;

use io_free::io::Io;
use io_http::{coroutine::Http, rfc9110::request::HttpRequest};
use secrecy::SecretString;
use serde::de::DeserializeOwned;

use crate::v1::{
    client::error::GtasksClientError,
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
    send::{GtasksNoResponse, gtasks_send},
};

/// The vocabulary token every client method runs with.
pub const IO: Io<Http> = Io::new();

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
        /// [`GtasksClientStd`]: crate::v1::client::std::GtasksClientStd
        /// [`GtasksSendError::UnexpectedRedirect`]: crate::v1::send::GtasksSendError::UnexpectedRedirect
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
