//! # Commands
//!
//! The commands of `GtasksRun` and `GtasksRunAsync` on test catalogues
//! over a canned net module: what they write, the session lent from
//! command to command, and how their errors read.

mod scripted;

use core::{
    error::Error,
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

use io_free::{
    net::{NetError, connect::NetProfile},
    run::Run,
};
use io_gtasks::v1::{
    client::{GtasksRun, GtasksRunAsync, GtasksSession},
    field::GtasksField,
    rest::{
        tasklists::{GtasksTaskList, get::gtasks_tasklist_get, list::gtasks_tasklist_list},
        tasks::{
            GtasksTask, clear::gtasks_task_clear, delete::gtasks_task_delete, get::gtasks_task_get,
            r#move::GtasksTaskMoveParams,
        },
    },
    send::{GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send},
};
use io_http::{coroutine::HttpSendError, rfc9112::send::Http11SendError};

use crate::scripted::*;

fn session() -> GtasksSession {
    let mut session = GtasksSession::new(auth());
    session.layer.probe = false;
    session
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());

    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn assert_send<T: Send>(_: T) {}

#[test]
fn walks_a_task_list_lifecycle() {
    let list = r#"{"id":"list-1","title":"Groceries"}"#;
    let mut app = blocking::App::new(&());
    app.modules.net.responses.extend([
        json_response("200 OK", &format!(r#"{{"items":[{list}]}}"#)),
        json_response("200 OK", list),
        json_response("200 OK", list),
        json_response("200 OK", list),
        json_response("200 OK", list),
        empty_response("204 No Content"),
    ]);
    let mut session = session();
    let tasklist = GtasksTaskList {
        title: GtasksField::Set(String::from("Groceries")),
        ..Default::default()
    };

    let listed = app
        .gtasks_tasklist_list(&mut session, &Default::default())
        .unwrap();
    assert_eq!(listed.items.len(), 1);

    app.gtasks_tasklist_get(&mut session, "list-1").unwrap();
    app.gtasks_tasklist_insert(&mut session, &tasklist).unwrap();
    app.gtasks_tasklist_update(&mut session, "list-1", &tasklist)
        .unwrap();
    app.gtasks_tasklist_patch(&mut session, "list-1", &tasklist)
        .unwrap();
    app.gtasks_tasklist_delete(&mut session, "list-1").unwrap();

    let requests = split_requests(&app.modules.net.written);
    let lines: Vec<_> = requests.iter().map(|r| request_line(r)).collect();

    assert_eq!(
        lines,
        [
            "GET /tasks/v1/users/@me/lists",
            "GET /tasks/v1/users/@me/lists/list-1",
            "POST /tasks/v1/users/@me/lists",
            "PUT /tasks/v1/users/@me/lists/list-1",
            "PATCH /tasks/v1/users/@me/lists/list-1",
            "DELETE /tasks/v1/users/@me/lists/list-1",
        ]
    );
    assert_eq!(app.modules.net.connects.len(), 1);
}

#[test]
fn walks_a_task_lifecycle() {
    let task = r#"{"id":"task-1","title":"Buy milk"}"#;
    let mut app = blocking::App::new(&());
    app.modules.net.responses.extend([
        json_response("200 OK", &format!(r#"{{"items":[{task}]}}"#)),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        json_response("200 OK", task),
        empty_response("204 No Content"),
        empty_response("204 No Content"),
    ]);
    let mut session = session();
    let body = GtasksTask {
        title: GtasksField::Set(String::from("Buy milk")),
        ..Default::default()
    };
    let to_other_list = GtasksTaskMoveParams {
        destination_tasklist: Some("list-2"),
        ..Default::default()
    };

    let listed = app
        .gtasks_task_list(&mut session, "list-1", &Default::default())
        .unwrap();
    assert_eq!(listed.items.len(), 1);

    app.gtasks_task_get(&mut session, "list-1", "task-1")
        .unwrap();
    app.gtasks_task_insert(&mut session, "list-1", &body, Some("task-0"), None)
        .unwrap();
    app.gtasks_task_update(&mut session, "list-1", "task-1", &body, Some("\"tag-1\""))
        .unwrap();
    app.gtasks_task_patch(&mut session, "list-1", "task-1", &body, None)
        .unwrap();
    app.gtasks_task_move(&mut session, "list-1", "task-1", &to_other_list)
        .unwrap();
    app.gtasks_task_delete(&mut session, "list-1", "task-1", None)
        .unwrap();
    app.gtasks_task_clear(&mut session, "list-1").unwrap();

    let requests = split_requests(&app.modules.net.written);
    let lines: Vec<_> = requests.iter().map(|r| request_line(r)).collect();

    assert_eq!(
        lines,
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

    let guarded: Vec<_> = requests
        .iter()
        .filter(|request| request.contains("If-Match: \"tag-1\""))
        .collect();
    assert_eq!(guarded.len(), 1);
    assert!(guarded[0].starts_with("PUT "), "got: {guarded:?}");
}

/// A command writes the session's credential.
#[test]
fn a_command_writes_the_session_credential() {
    let mut app = blocking::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("200 OK", r#"{"id":"task-1"}"#));
    let mut session = session();

    let task = app.gtasks_task_get(&mut session, "list-1", "task-1");
    assert_eq!(task.unwrap().id.as_deref(), Some("task-1"));

    let written = String::from_utf8(app.modules.net.written).unwrap();
    let head = "GET /tasks/v1/lists/list-1/tasks/task-1 HTTP/1.1\r\n";
    assert!(written.starts_with(head), "{written}");
    assert!(
        written.contains("Authorization: Bearer fake-token\r\n"),
        "{written}"
    );
}

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut app = blocking::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("200 OK", r#"{"items":[]}"#));
    let mut session = session();
    session.profile = NetProfile(3);

    app.gtasks_tasklist_list(&mut session, &Default::default())
        .unwrap();

    let [connect] = app.modules.net.connects.try_into().unwrap();
    assert_eq!(connect.profile, NetProfile(3));
}

#[test]
fn a_refused_argument_opens_nothing() {
    let mut app = blocking::App::new(&());
    let mut session = session();

    let err = app.gtasks_tasklist_get(&mut session, "..").unwrap_err();

    assert!(matches!(err, GtasksSendError::InvalidRequest(_)), "{err:?}");
    assert!(app.modules.net.connects.is_empty());
}

#[test]
fn surfaces_an_api_error() {
    let body = r#"{"error":{"code":404,"message":"Not Found"}}"#;
    let mut app = blocking::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("404 Not Found", body));
    let mut session = session();

    let err = app
        .gtasks_tasklist_get(&mut session, "missing")
        .unwrap_err();

    assert_eq!(err.status(), Some(404), "got: {err}");
    assert!(err.http_send_error().is_none(), "got: {err:?}");
}

/// A network failing under a command reads as an exchange failure, which
/// a caller tells from a refusal of the API.
#[test]
fn surfaces_a_stream_failure() {
    let mut app = blocking::App::new(&());
    app.modules.net.failing = true;
    let mut session = session();

    let err = app
        .gtasks_tasklist_get(&mut session, "@default")
        .unwrap_err();

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "got: {err:?}"
    );
}

/// A request no command covers runs through the session, its
/// credential the one the caller put in it.
#[test]
fn a_raw_request_runs_through_the_session() {
    let mut app = blocking::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("200 OK", r#"{"items":[]}"#));
    let mut session = session();
    let url = gtasks_api_url(&["users", "@me", "lists"]).unwrap();

    let lists = app.run(|io| {
        session.run(io, async move |http, auth| {
            let request = gtasks_request(auth, "GET", url)?;
            gtasks_send::<_, serde_json::Value>(http, request).await
        })
    });

    assert_eq!(lists.unwrap(), serde_json::json!({ "items": [] }));

    let written = String::from_utf8(app.modules.net.written).unwrap();
    let head = "GET /tasks/v1/users/@me/lists HTTP/1.1\r\n";
    assert!(written.starts_with(head), "{written}");
}

#[test]
fn a_command_runs_on_an_async_catalogue() {
    let mut app = futures::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("200 OK", r#"{"id":"task-1"}"#));
    let mut session = session();

    let task = block_on(app.gtasks_task_get(&mut session, "list-1", "task-1")).unwrap();

    assert_eq!(task.id.as_deref(), Some("task-1"));
}

/// The futures of the async commands move onto a spawned task.
#[test]
fn async_commands_are_send() {
    let mut app = futures::App::new(&());
    let mut session = session();

    assert_send(app.gtasks_tasklist_list(&mut session, &Default::default()));
    assert_send(app.gtasks_task_list(&mut session, "@default", &Default::default()));
    assert_send(app.gtasks_task_patch(
        &mut session,
        "list-1",
        "task-1",
        &Default::default(),
        Some("\"e\""),
    ));
    assert_send(app.gtasks_task_move(&mut session, "list-1", "task-1", &Default::default()));
}

/// The `Debug` of a session shows no credential.
#[test]
fn session_debug_hides_its_credential() {
    let debug = format!("{:?}", session());

    assert!(debug.contains("GtasksSession"), "got: {debug}");
    assert!(!debug.contains("fake-token"), "got: {debug}");
}

/// The same network failure reads the same whatever the coroutine, and a
/// failure of the Tasks API's own reads as none.
#[test]
fn http_send_error_tells_the_network_from_a_refusal() {
    let auth = auth();

    let connect = fail(HttpSendError::Connect(NetError::TimedOut));
    let run = script(
        gtasks_tasklist_list(IO, &auth, &Default::default()),
        vec![connect],
    );
    let err = run.output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "{err:?}"
    );

    let lost = fail(HttpSendError::Net(NetError::Eof));
    let run = script(
        gtasks_task_delete(IO, &auth, "list-1", "task-1", None),
        vec![lost],
    );
    let err = run.output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "{err:?}"
    );

    let cut = fail(HttpSendError::Send(Http11SendError::Eof));
    let run = script(gtasks_task_clear(IO, &auth, "list-1"), vec![cut]);
    let err = run.output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
        "{err:?}"
    );

    let refused = fail(HttpSendError::UrlMissingHost);
    let run = script(gtasks_tasklist_get(IO, &auth, "@default"), vec![refused]);
    let err = run.output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");

    let run = script(
        gtasks_task_get(IO, &auth, "list-1", "task-1"),
        vec![send(403, b"")],
    );
    let err = run.output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");
    assert_eq!(err.status(), Some(403), "{err:?}");
}

/// Each message of an error's chain says its own level only: none
/// repeats the message of a source below it, which a caller prints
/// by walking `source()`.
#[test]
fn no_error_message_repeats_its_source() {
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let lost = || HttpSendError::Connect(NetError::Eof);
    let url = || url::Url::parse("no scheme").unwrap_err();

    #[allow(unused_mut)]
    let mut errors: Vec<Box<dyn Error>> = vec![
        Box::new(GtasksSendError::Send(lost())),
        Box::new(GtasksSendError::SerializeRequest(json())),
        Box::new(GtasksSendError::ParseResponse(json())),
        Box::new(GtasksSendError::ParseUrl(url())),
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
