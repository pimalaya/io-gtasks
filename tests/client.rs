//! # Commands
//!
//! The session the commands are lent, driven by hand over io-net's
//! vocabulary: each yield answered in process, up to the first read, so
//! that what it connects with is read back without a network. Also the
//! bounds of the async commands and the failures of the coroutines as a
//! host reports them.

mod scripted;

use core::{future::Future, pin::pin};

use io_free::{
    buffer::{Handle, ReadBuffers},
    io::Io,
    pump::{Pump, PumpState},
    vocab::Yields,
};
use io_gtasks::v1::{
    client::{GtasksRunAsync, GtasksSession},
    rest::{
        tasklists::{get::gtasks_tasklist_get, list::gtasks_tasklist_list},
        tasks::{clear::gtasks_task_clear, delete::gtasks_task_delete, get::gtasks_task_get},
    },
};
use io_http::{coroutine::HttpSendError, rfc9112::send::Http11SendError};
use io_net::{
    Net, NetClose, NetError, NetWrite, NetYield,
    connect::{NetConnect, NetProfile},
    tls::NetTlsUpgrade,
};

use crate::scripted::*;

/// Drives `coroutine` over io-net's vocabulary by hand, each connection
/// opening and each TLS upgrade and write succeeding, up to its first
/// read; gives the profile of each connection opened.
fn connects<F: Future>(coroutine: F) -> Vec<NetProfile> {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Net, _, _>::new(coroutine, ReadBuffers::new(64, 64 * 1024));
    let mut profiles = Vec::new();

    loop {
        match pump.resume() {
            PumpState::Yielded { request, answer } => match request {
                NetYield::Connect(to) => {
                    let handle = Handle(profiles.len() as u32);
                    profiles.push(to.profile);
                    answer.reply(<Net as Yields<NetConnect>>::reply(Ok(handle)));
                }
                NetYield::TlsUpgrade(_) => {
                    answer.reply(<Net as Yields<NetTlsUpgrade>>::reply(Ok(())));
                }
                NetYield::Write(_) => {
                    answer.reply(<Net as Yields<NetWrite>>::reply(Ok(())));
                }
                NetYield::Close(_) => {
                    answer.reply(<Net as Yields<NetClose>>::reply(Ok(())));
                }
                NetYield::Read(_) => break profiles,
                _ => panic!("unexpected network request"),
            },
            PumpState::Complete(_) => break profiles,
        }
    }
}

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut session = GtasksSession::new(auth());
    session.profile = NetProfile(3);
    let params = Default::default();
    let run = session.run(Io::<Net>::new(), async |http, auth| {
        gtasks_tasklist_list(http, auth, &params).await
    });

    assert_eq!(connects(run), [NetProfile(3)]);
}

/// The futures of the async commands move onto a spawned task, whatever
/// the catalogue they run on: checked when the test compiles, over any
/// runner, each future coerced to `dyn Send`.
#[test]
fn async_commands_are_send() {
    fn _check<R: GtasksRunAsync>(app: &mut R, session: &mut GtasksSession) {
        let send = |_: &dyn Send| {};
        let task = Default::default();

        send(&app.gtasks_tasklist_list(session, &Default::default()));
        send(&app.gtasks_task_list(session, "@default", &Default::default()));
        send(&app.gtasks_task_patch(session, "list-1", "task-1", &task, Some("\"e\"")));
        send(&app.gtasks_task_move(session, "list-1", "task-1", &Default::default()));
    }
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
