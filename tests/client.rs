//! # Client surfaces
//!
//! The client trait pair: its methods run over a scripted implementor
//! answering each request inside io-http's real layer with canned HTTP
//! responses, or with canned replies of the scripted host, plus the error
//! paths a real network can take, and the std client's redacting `Debug`.

mod scripted;

use core::{future::Future, mem, pin::pin};

use std::collections::VecDeque;

use io_free::{
    buffer::{HostBuffers, ReadBuffers},
    io::Io,
    net::{Handle, Net, NetError, NetOutput, NetRead, NetYield},
    pump::{Pump, PumpState},
};
use io_gtasks::v1::{
    client::{GtasksClient, GtasksClientAsync, error::GtasksClientError},
    field::GtasksField,
    rest::{
        tasklists::GtasksTaskList,
        tasks::{GtasksTask, r#move::GtasksTaskMoveParams},
    },
    send::{GtasksSendError, gtasks_api_url, gtasks_request},
};
use io_http::{
    client::HttpClientError,
    coroutine::{HttpOutput, HttpSendError},
    layer::{HttpLayer, http_layer},
    rfc9112::send::Http11SendError,
};
use secrecy::SecretString;

use crate::scripted::*;

/// Client whose network replays canned HTTP responses: each read serves
/// the next response whole, each run records the bytes it wrote as one
/// request, so a test asserts on the requests the methods produced.
struct Scripted {
    responses: VecDeque<Vec<u8>>,
    requests: Vec<String>,
    failing: bool,
    http_auth: SecretString,
}

impl Scripted {
    fn new(responses: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self {
            responses: responses.into_iter().collect(),
            requests: Vec::new(),
            failing: false,
            http_auth: auth(),
        }
    }

    /// A client whose network fails every read.
    fn failing() -> Self {
        Self {
            failing: true,
            ..Self::new([])
        }
    }

    /// The request line of each request the client wrote.
    fn request_lines(&self) -> Vec<String> {
        self.requests
            .iter()
            .map(|request| String::from(request_line(request)))
            .collect()
    }
}

impl GtasksClient for Scripted {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GtasksClientError>
    where
        F: Future<Output = Result<T, E>>,
        GtasksClientError: From<E>,
    {
        let inner = pin!(coroutine);
        let mut layer = HttpLayer::default();
        layer.probe = false;
        let outer = pin!(http_layer(Io::<Net>::new(), inner, &mut layer));
        let mut buffers = ReadBuffers::new(64, 64 * 1024);
        let mut pump = Pump::<Net, _, _>::new(outer, &mut buffers);
        let mut written = Vec::new();

        let output = loop {
            let (request, mut answer) = match pump.resume() {
                PumpState::Yielded { request, answer } => (request, answer),
                PumpState::Complete(output) => break output,
            };

            match request {
                NetYield::Connect(_) => answer.reply(NetOutput::Connect(Ok(Handle(0)))),
                NetYield::TlsUpgrade(_) => answer.reply(NetOutput::TlsUpgrade(Ok(()))),
                NetYield::Write((_, bytes)) => {
                    written.extend_from_slice(&bytes);
                    answer.reply(NetOutput::Write(Ok(())));
                }
                NetYield::Close(handle) => {
                    answer.buffers().remove(handle);
                    answer.reply(NetOutput::Close(Ok(())));
                }
                NetYield::Read(_) if self.failing => {
                    answer.fail::<NetRead>(NetError::Eof);
                }
                NetYield::Read((handle, _)) => {
                    let response = self.responses.pop_front().unwrap_or_default();
                    let mut rest = response.as_slice();

                    loop {
                        let spare = answer.spare(handle).expect("read buffer full");
                        let n = spare.len().min(rest.len());
                        spare[..n].copy_from_slice(&rest[..n]);
                        rest = &rest[n..];

                        if rest.is_empty() {
                            answer.filled(handle, n);
                            break;
                        }

                        answer.buffers().filled(handle, n);
                    }
                }
            }
        };

        self.requests
            .push(String::from_utf8_lossy(&written).into_owned());

        Ok(output?)
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

#[test]
fn walks_a_task_list_lifecycle() {
    let list = r#"{"id":"list-1","title":"Groceries"}"#;
    let mut client = Scripted::new([
        json_response("200 OK", &format!(r#"{{"items":[{list}]}}"#)),
        json_response("200 OK", list),
        json_response("200 OK", list),
        json_response("200 OK", list),
        json_response("200 OK", list),
        empty_response("204 No Content"),
    ]);
    let tasklist = GtasksTaskList {
        title: GtasksField::Set(String::from("Groceries")),
        ..Default::default()
    };

    let listed = client.tasklist_list(&Default::default()).unwrap();
    assert_eq!(listed.items.len(), 1);

    client.tasklist_get("list-1").unwrap();
    client.tasklist_insert(&tasklist).unwrap();
    client.tasklist_update("list-1", &tasklist).unwrap();
    client.tasklist_patch("list-1", &tasklist).unwrap();
    client.tasklist_delete("list-1").unwrap();

    assert_eq!(
        client.request_lines(),
        [
            "GET /tasks/v1/users/@me/lists",
            "GET /tasks/v1/users/@me/lists/list-1",
            "POST /tasks/v1/users/@me/lists",
            "PUT /tasks/v1/users/@me/lists/list-1",
            "PATCH /tasks/v1/users/@me/lists/list-1",
            "DELETE /tasks/v1/users/@me/lists/list-1",
        ]
    );
}

#[test]
fn walks_a_task_lifecycle() {
    let task = r#"{"id":"task-1","title":"Buy milk"}"#;
    let mut client = Scripted::new([
        json_response("200 OK", &format!(r#"{{"items":[{task}]}}"#)),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        empty_response("204 No Content"),
        empty_response("204 No Content"),
    ]);
    let body = GtasksTask {
        title: GtasksField::Set(String::from("Buy milk")),
        ..Default::default()
    };
    let to_other_list = GtasksTaskMoveParams {
        destination_tasklist: Some("list-2"),
        ..Default::default()
    };

    let listed = client.task_list("list-1", &Default::default()).unwrap();
    assert_eq!(listed.items.len(), 1);

    client.task_get("list-1", "task-1").unwrap();
    client
        .task_insert("list-1", &body, Some("task-0"), None)
        .unwrap();
    client
        .task_update("list-1", "task-1", &body, Some("\"tag-1\""))
        .unwrap();
    client.task_patch("list-1", "task-1", &body, None).unwrap();
    client
        .task_move("list-1", "task-1", &to_other_list)
        .unwrap();
    client.task_delete("list-1", "task-1", None).unwrap();
    client.task_clear("list-1").unwrap();

    assert_eq!(
        client.request_lines(),
        [
            "GET /tasks/v1/lists/list-1/tasks",
            "GET /tasks/v1/lists/list-1/tasks/task-1",
            "POST /tasks/v1/lists/list-1/tasks?parent=task-0",
            "PUT /tasks/v1/lists/list-1/tasks/task-1",
            "PATCH /tasks/v1/lists/list-1/tasks/task-1",
            "POST /tasks/v1/lists/list-1/tasks/task-1/move?destinationTasklist=list-2",
            "DELETE /tasks/v1/lists/list-1/tasks/task-1",
            "POST /tasks/v1/lists/list-1/clear",
        ]
    );

    let guarded: Vec<_> = client
        .requests
        .iter()
        .filter(|request| request.contains("If-Match: \"tag-1\""))
        .collect();
    assert_eq!(guarded.len(), 1);
    assert!(guarded[0].starts_with("PUT "), "got: {guarded:?}");
}

#[test]
fn surfaces_an_api_error() {
    let body = r#"{"error":{"code":404,"message":"Not Found"}}"#;
    let mut client = Scripted::new([json_response("404 Not Found", body)]);

    let Err(err) = client.tasklist_get("missing") else {
        panic!("expected an API error");
    };

    assert!(
        matches!(&err, GtasksClientError::Send(send) if send.status() == Some(404)),
        "got: {err}"
    );
    assert!(err.http_send_error().is_none(), "got: {err:?}");
}

/// A network failing under a method reads as an exchange failure, which
/// a caller tells from a refusal of the API.
#[test]
fn surfaces_a_stream_failure() {
    let mut client = Scripted::failing();

    let Err(err) = client.tasklist_get("@default") else {
        panic!("expected a network error");
    };

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "got: {err:?}"
    );
}

#[cfg(feature = "std")]
#[test]
fn keeps_the_token_out_of_its_debug_output() {
    use io_gtasks::v1::client::std::GtasksClientStd;

    let client = GtasksClientStd::new(auth(), Default::default());
    let debug = format!("{client:?}");

    assert!(debug.contains("GtasksClientStd"), "got: {debug}");
    assert!(!debug.contains("fake-token"), "got: {debug}");
}

/// Client of the std tests: no proxy, so the environment cannot divert
/// a loopback connection.
#[cfg(feature = "std")]
fn std_client() -> io_gtasks::v1::client::std::GtasksClientStd {
    use io_gtasks::v1::client::{connect::GtasksClientOptions, std::GtasksClientStd};
    use pimalaya_stream::proxy::Proxy;

    let opts = GtasksClientOptions {
        proxy: Proxy::None,
        ..Default::default()
    };

    GtasksClientStd::new(auth(), opts)
}

/// The std client runs a coroutine over a real connection: `raw` takes
/// any URL, so a loopback server sees the request line and the
/// credential, and its answer comes back parsed.
#[cfg(feature = "std")]
#[test]
fn std_client_runs_raw_over_loopback() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use io_gtasks::v1::send::gtasks_request;
    use url::Url;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 4096];

        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = sock.read(&mut buf).unwrap();
            assert!(n > 0, "connection closed mid-request");
            req.extend_from_slice(&buf[..n]);
        }

        let body = r#"{"items":[]}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(reply.as_bytes()).unwrap();
        String::from_utf8_lossy(&req).into_owned()
    });

    let mut client = std_client();
    let url = format!("http://127.0.0.1:{port}/tasks/v1/users/@me/lists");
    let url = Url::parse(&url).unwrap();
    let request = gtasks_request(client.http_auth(), "GET", url).unwrap();
    let out: serde_json::Value = client.raw(request).unwrap();

    assert_eq!(out, serde_json::json!({"items": []}));

    let req = server.join().unwrap();

    assert!(
        req.starts_with("GET /tasks/v1/users/@me/lists HTTP/1.1\r\n"),
        "got: {req}"
    );
    assert!(
        req.contains("Authorization: Bearer fake-token\r\n"),
        "got: {req}"
    );
}

/// A port nobody listens on fails the std client before any byte of the
/// request is written: a connect error, never a network one.
#[cfg(feature = "std")]
#[test]
fn std_client_connect_failure_is_a_send_error() {
    use std::net::TcpListener;

    use io_gtasks::v1::send::gtasks_request;
    use url::Url;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut client = std_client();
    let url = Url::parse(&format!("http://127.0.0.1:{port}/x")).unwrap();
    let request = gtasks_request(client.http_auth(), "GET", url).unwrap();
    let err = client.raw::<serde_json::Value>(request).unwrap_err();

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "got: {err:?}"
    );
}

/// A client answering each request with the next canned reply, and
/// keeping the request lines it was asked.
struct Canned {
    replies: Vec<HttpOutput<'static>>,
    lines: Vec<String>,
    http_auth: SecretString,
}

impl Canned {
    fn new(replies: Vec<HttpOutput<'static>>) -> Self {
        Self {
            replies,
            lines: Vec::new(),
            http_auth: SecretString::from("Bearer fake-token"),
        }
    }
}

impl GtasksClient for Canned {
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
    let mut client = Canned::new(vec![ok(br#"{"id":"task-1"}"#)]);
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
    let mut client = Canned::new(vec![connect]);
    let err = client.tasklist_list(&Default::default()).unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "{err:?}"
    );

    let lost = fail(HttpSendError::Net(NetError::Eof));
    let mut client = Canned::new(vec![lost]);
    let err = client.task_delete("list-1", "task-1", None).unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "{err:?}"
    );

    let cut = fail(HttpSendError::Send(Http11SendError::Eof));
    let mut client = Canned::new(vec![cut]);
    let err = client.task_clear("list-1").unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
        "{err:?}"
    );

    let refused = fail(HttpSendError::UrlMissingHost);
    let mut client = Canned::new(vec![refused]);
    let err = client.tasklist_get("@default").unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");

    let mut client = Canned::new(vec![send(403, b"")]);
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
    let mut client = Canned::new(vec![ok(br#"{"items":[]}"#)]);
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
    use core::time::Duration;

    use io_gtasks::v1::client::{connect::GtasksClientOptions, std::GtasksClientStd};

    let auth = SecretString::from("Bearer t");
    let mut client = GtasksClientStd::new(auth.clone(), Default::default());
    assert_eq!(client.http().layer().alpn, ["http/1.1"]);
    assert_eq!(client.http().read_timeout, Some(Duration::from_secs(60)));

    let mut opts = GtasksClientOptions::default();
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
