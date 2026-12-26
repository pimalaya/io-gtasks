//! # Google Tasks live suite
//!
//! Live tests against the Google Tasks API.
//!
//! Google only accepts an OAuth2 Bearer token (no app passwords), and
//! there are two ways to hand one to these tests.
//!
//! A token from the authorization-code flow, minted by hand, acts as
//! you and dies within the hour:
//!
//! ```sh
//! GTASKS_ACCESS_TOKEN="ya29...." \
//! cargo test --features ical --test google -- --ignored
//! ```
//!
//! A service account instead signs its own assertion and trades it for
//! a token whenever one is needed, which is what makes an unattended
//! run possible. Point the tests at its JSON key and they mint the
//! token themselves through io-oauth, so no token is ever handled by a
//! shell, written to a file or passed between CI steps:
//!
//! ```sh
//! GTASKS_SERVICE_ACCOUNT_KEY_FILE=key.json \
//! cargo test --features ical --test google -- --ignored
//! ```
//!
//! CI passes the key itself rather than a path, as
//! `GTASKS_SERVICE_ACCOUNT_KEY`, since it comes straight out of a
//! secret.
//!
//! Each flow runs twice: as the service account itself, on the task
//! lists it owns, and as a Workspace user the service account acts for
//! through domain-wide delegation, `GTASKS_SERVICE_ACCOUNT_SUBJECT`
//! (`google@pimalaya.org` by default, the Pimalaya test user). A token
//! minted by hand serves both passes. No task list the run did not
//! create is ever read or written, whichever token is used.
//!
//! [`account`] only reads the task lists and the default one.
//! [`tasks`] walks the whole surface on two throwaway task lists, and
//! [`with_cleanup`] deletes them however the run ends, so a failure
//! leaves the account with stray lists at worst. With the `ical`
//! feature, [`ical`] writes a task from a VTODO and patches it from an
//! edited one.

use core::fmt::Debug;

use std::{
    borrow::Cow,
    env, fs,
    panic::{self, AssertUnwindSafe},
    sync::Arc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use io_free::app;
use io_gtasks::v1::{
    client::{GtasksRun, GtasksSession},
    field::GtasksField,
    rest::{
        tasklists::GtasksTaskList,
        tasks::{
            GtasksTask, GtasksTaskStatus, list::GtasksTaskListParams, r#move::GtasksTaskMoveParams,
        },
    },
    send::GtasksSendError,
};
use io_net_std::view::NetView;
use io_oauth::{
    client::{Oauth20Run, Oauth20Session},
    rfc7523::{
        assertion::{Oauth20JwtBearerClaims, Oauth20JwtBearerKey},
        auth_grant::Oauth20JwtBearerGrantRequestParams,
    },
};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use url::Url;

app! {
    net: io_net_std;
    env: io_env_std;
    time: io_time_std;
}

/// The application's configuration: the net view alone, shared with the
/// net module.
struct Config(Arc<NetView>);

impl AsRef<Arc<NetView>> for Config {
    fn as_ref(&self) -> &Arc<NetView> {
        &self.0
    }
}

/// The scope the live tests need: read and write on the task lists.
const TASKS_SCOPE: &str = "https://www.googleapis.com/auth/tasks";

/// The Pimalaya Workspace user the service account acts as when
/// `GTASKS_SERVICE_ACCOUNT_SUBJECT` names none.
const DEFAULT_SUBJECT: &str = "google@pimalaya.org";

/// How long a socket operation waits for Google: a server gone silent
/// fails the request rather than blocking the run.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A catalogue over the std net module, and the session its commands
/// are lent.
struct Live {
    app: App<'static>,
    session: GtasksSession,
}

/// Read-only pass as the service account.
#[test]
#[ignore = "requires GTASKS_ACCESS_TOKEN env var and --ignored"]
fn account() {
    account_flow(&mut connect(Principal::ServiceAccount));
}

/// Read-only pass as the delegated user.
#[test]
#[ignore = "requires GTASKS_ACCESS_TOKEN env var and --ignored"]
fn delegated_account() {
    account_flow(&mut connect(Principal::Delegated));
}

/// Full pass as the service account.
#[test]
#[ignore = "requires GTASKS_ACCESS_TOKEN env var and --ignored"]
fn tasks() {
    tasks_flow(&mut connect(Principal::ServiceAccount));
}

/// Full pass as the delegated user.
#[test]
#[ignore = "requires GTASKS_ACCESS_TOKEN env var and --ignored"]
fn delegated_tasks() {
    tasks_flow(&mut connect(Principal::Delegated));
}

/// A task written from a VTODO reads back as the same VTODO, and a
/// patch from an edited one clears what the edit dropped without
/// touching what the projection does not manage.
#[cfg(feature = "ical")]
#[test]
#[ignore = "requires GTASKS_ACCESS_TOKEN env var and --ignored"]
fn ical() {
    let mut client = connect(Principal::ServiceAccount);
    let list_id = tasklist_create(&mut client, &format!("io-gtasks-test-{}", unix_millis()));

    with_cleanup(
        &mut client,
        |client| {
            let parent = retry("task insert", || {
                client.app.gtasks_task_insert(
                    &mut client.session,
                    &list_id,
                    &titled("Groceries"),
                    None,
                    None,
                )
            });
            let parent_id = parent.id.clone().expect("the inserted task carries an id");

            let vtodo = concat!(
                "BEGIN:VCALENDAR\r\n",
                "VERSION:2.0\r\n",
                "PRODID:-//Example//EN\r\n",
                "BEGIN:VTODO\r\n",
                "UID:local-1@example.org\r\n",
                "DTSTAMP:20261105T093000Z\r\n",
                "SUMMARY:Buy milk\\, eggs\r\n",
                "DESCRIPTION:Two litres\\nand a dozen\r\n",
                "DUE;TZID=America/New_York:20261110T233000\r\n",
                "STATUS:NEEDS-ACTION\r\n",
                "CATEGORIES:@errands\r\n",
                "PRIORITY:1\r\n",
                "END:VTODO\r\n",
                "END:VCALENDAR\r\n",
            );
            let task = GtasksTask::from_ical(vtodo.as_bytes()).expect("parse the VTODO");
            let inserted = retry("task insert", || {
                client.app.gtasks_task_insert(
                    &mut client.session,
                    &list_id,
                    &task,
                    Some(&parent_id),
                    None,
                )
            });
            let task_id = inserted
                .id
                .clone()
                .expect("the inserted task carries an id");

            assert_eq!(inserted.title.as_deref(), Some("Buy milk, eggs"));
            assert_eq!(inserted.notes.as_deref(), Some("Two litres\nand a dozen"));
            assert_eq!(inserted.due.as_deref(), Some("2026-11-10T00:00:00.000Z"));
            assert_eq!(inserted.parent.as_deref(), Some(parent_id.as_str()));

            let ical = inserted.to_ical().replace("\r\n ", "");
            assert!(ical.contains(&format!("UID:{task_id}\r\n")), "{ical}");
            assert!(ical.contains("DUE;VALUE=DATE:20261110\r\n"), "{ical}");
            assert!(
                ical.contains(&format!("RELATED-TO;RELTYPE=PARENT:{parent_id}\r\n")),
                "{ical}"
            );

            let edited = ical
                .replace("DESCRIPTION:Two litres\\nand a dozen\r\n", "")
                .replace("STATUS:NEEDS-ACTION\r\n", "STATUS:COMPLETED\r\n");
            let patch = GtasksTask::from_ical(edited.as_bytes()).expect("parse the edit");
            let etag = inserted.etag.as_deref();
            let patched = retry("task patch", || {
                client
                    .app
                    .gtasks_task_patch(&mut client.session, &list_id, &task_id, &patch, etag)
            });

            assert_eq!(
                patched.notes,
                GtasksField::Unset,
                "the dropped notes are cleared"
            );
            assert_eq!(
                patched.status.as_option(),
                Some(&GtasksTaskStatus::Completed)
            );
            assert!(
                patched.completed.as_option().is_some(),
                "Google stamps the completion"
            );
            assert_eq!(patched.due, inserted.due);
            assert_eq!(patched.parent.as_deref(), Some(parent_id.as_str()));
        },
        |client| tasklist_delete(client, &list_id),
    );
}

fn account_flow(client: &mut Live) {
    let lists = retry("tasklists list", || {
        client
            .app
            .gtasks_tasklist_list(&mut client.session, &Default::default())
    });

    assert_eq!(lists.kind.as_deref(), Some("tasks#taskLists"));
    assert!(
        !lists.items.is_empty(),
        "every principal has a default list"
    );

    let default = retry("default tasklist get", || {
        client
            .app
            .gtasks_tasklist_get(&mut client.session, "@default")
    });
    let ids: Vec<_> = lists.items.iter().filter_map(|l| l.id.as_deref()).collect();
    assert!(ids.contains(&default.id.as_deref().expect("the default list has an id")));
}

fn tasks_flow(client: &mut Live) {
    let title = format!("io-gtasks-test-{}", unix_millis());
    let list_id = tasklist_create(client, &title);
    let other_id = tasklist_create(client, &format!("{title}-other"));

    with_cleanup(
        client,
        |client| {
            tasklist_metadata(client, &list_id, &title);
            tasks_writes(client, &list_id, &other_id);
            missing(client, &list_id, &other_id);
        },
        |client| {
            tasklist_delete(client, &list_id);
            tasklist_delete(client, &other_id);
        },
    );
}

fn tasklist_create(client: &mut Live, title: &str) -> String {
    let list = GtasksTaskList {
        title: GtasksField::Set(String::from(title)),
        ..Default::default()
    };

    retry("tasklist insert", || {
        client
            .app
            .gtasks_tasklist_insert(&mut client.session, &list)
    })
    .id
    .expect("the inserted task list carries an id")
}

/// Deletes the other list as a step, then reads what is gone: the
/// deleted list and a task id the list never held are refused, the list
/// as not found, neither worth sending again.
fn missing(client: &mut Live, list_id: &str, other_id: &str) {
    retry("tasklist delete", || {
        client
            .app
            .gtasks_tasklist_delete(&mut client.session, other_id)
    });

    let err = client
        .app
        .gtasks_tasklist_get(&mut client.session, other_id)
        .expect_err("a deleted list should not be found");
    assert!(err.is_not_found(), "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");

    let err = client
        .app
        .gtasks_task_get(&mut client.session, list_id, "io-gtasks-missing")
        .expect_err("a task id the list never held should be refused");
    let status = err.status().expect("a refusal carries its status");
    assert!((400..500).contains(&status), "{err:?}");
    assert!(!err.is_retryable(), "{err:?}");
}
fn tasklist_delete(client: &mut Live, id: &str) {
    if let Err(err) = client.app.gtasks_tasklist_delete(&mut client.session, id)
        && !err.is_not_found()
    {
        report_leftover("task list", id, &err);
    }
}

fn tasklist_metadata(client: &mut Live, id: &str, title: &str) {
    let fetched = retry("tasklist get", || {
        client.app.gtasks_tasklist_get(&mut client.session, id)
    });
    assert_eq!(fetched.title.as_deref(), Some(title));

    let renamed = format!("{title}-patched");
    let patch = GtasksTaskList {
        title: GtasksField::Set(renamed.clone()),
        ..Default::default()
    };
    let patched = retry("tasklist patch", || {
        client
            .app
            .gtasks_tasklist_patch(&mut client.session, id, &patch)
    });
    assert_eq!(patched.title.as_deref(), Some(renamed.as_str()));

    let update = GtasksTaskList {
        id: Some(String::from(id)),
        title: GtasksField::Set(String::from(title)),
        ..Default::default()
    };
    let updated = retry("tasklist update", || {
        client
            .app
            .gtasks_tasklist_update(&mut client.session, id, &update)
    });
    assert_eq!(updated.title.as_deref(), Some(title));

    let lists = retry("tasklists list", || {
        client
            .app
            .gtasks_tasklist_list(&mut client.session, &Default::default())
    });
    assert!(lists.items.iter().any(|l| l.id.as_deref() == Some(id)));
}

/// Walks the task writes on `list_id`, moving one task to `other_id`:
///
/// - a null field clears, an unset one is left alone, and the read-only
///   parent rides along without effect;
/// - a stale etag is refused, a current one lets the write land;
/// - completing the parent completes its subtask, whose update time moves
///   so an incremental listing returns it;
/// - a deletion is a flag an incremental listing returns;
/// - moving to another list keeps the id and leaves no tombstone behind;
/// - clearing hides the completed tasks rather than deleting them;
/// - deleting the parent deletes its subtasks.
fn tasks_writes(client: &mut Live, list_id: &str, other_id: &str) {
    let parent = GtasksTask {
        notes: GtasksField::Set(String::from("parent notes")),
        due: GtasksField::Set(String::from("2026-11-10T23:30:00-05:00")),
        ..titled("parent")
    };
    let parent = retry("task insert", || {
        client
            .app
            .gtasks_task_insert(&mut client.session, list_id, &parent, None, None)
    });
    let parent_id = parent.id.clone().expect("the inserted task carries an id");

    assert_eq!(
        parent.due.as_deref(),
        Some("2026-11-11T00:00:00.000Z"),
        "the due date keeps its UTC day, at midnight"
    );

    let child = retry("subtask insert", || {
        client.app.gtasks_task_insert(
            &mut client.session,
            list_id,
            &titled("child"),
            Some(&parent_id),
            None,
        )
    });
    let child_id = child.id.clone().expect("the inserted task carries an id");
    assert_eq!(child.parent.as_deref(), Some(parent_id.as_str()));

    let sibling = retry("sibling insert", || {
        client.app.gtasks_task_insert(
            &mut client.session,
            list_id,
            &titled("sibling"),
            None,
            Some(&parent_id),
        )
    });
    let sibling_id = sibling.id.clone().expect("the inserted task carries an id");
    assert!(
        sibling.position > parent.position,
        "inserted after its previous sibling"
    );

    let patch = GtasksTask {
        notes: GtasksField::Null,
        due: GtasksField::Null,
        parent: Some(sibling_id.clone()),
        ..Default::default()
    };
    let patched = retry("task patch", || {
        client
            .app
            .gtasks_task_patch(&mut client.session, list_id, &parent_id, &patch, None)
    });
    assert_eq!(patched.title.as_deref(), Some("parent"));
    assert_eq!(patched.notes, GtasksField::Unset);
    assert_eq!(patched.due, GtasksField::Unset);
    assert_eq!(patched.parent, None);

    let stale = patched.etag.clone();
    let renamed = retry("task update", || {
        client.app.gtasks_task_update(
            &mut client.session,
            list_id,
            &parent_id,
            &titled("parent renamed"),
            None,
        )
    });

    let err = client
        .app
        .gtasks_task_patch(
            &mut client.session,
            list_id,
            &parent_id,
            &titled("stale"),
            stale.as_deref(),
        )
        .expect_err("a stale etag is refused");
    assert!(precondition_failed(&err), "{err:?}");

    let err = client
        .app
        .gtasks_task_delete(&mut client.session, list_id, &parent_id, stale.as_deref())
        .expect_err("a stale etag is refused");
    assert!(precondition_failed(&err), "{err:?}");

    let current = renamed.etag.as_deref();
    let renamed = retry("guarded task patch", || {
        client.app.gtasks_task_patch(
            &mut client.session,
            list_id,
            &parent_id,
            &titled("parent"),
            current,
        )
    });

    let before = retry("task get", || {
        client
            .app
            .gtasks_task_get(&mut client.session, list_id, &child_id)
    });
    let done = GtasksTask {
        status: GtasksField::Set(GtasksTaskStatus::Completed),
        ..Default::default()
    };
    retry("task complete", || {
        client
            .app
            .gtasks_task_patch(&mut client.session, list_id, &parent_id, &done, None)
    });
    let child = retry("task get", || {
        client
            .app
            .gtasks_task_get(&mut client.session, list_id, &child_id)
    });
    assert_eq!(child.status.as_option(), Some(&GtasksTaskStatus::Completed));
    assert!(child.completed.as_option().is_some());
    assert!(
        child.updated > before.updated,
        "the cascade moves the update time"
    );

    let undone = GtasksTask {
        status: GtasksField::Set(GtasksTaskStatus::NeedsAction),
        ..Default::default()
    };
    let reopened = retry("task reopen", || {
        client
            .app
            .gtasks_task_patch(&mut client.session, list_id, &parent_id, &undone, None)
    });
    assert_eq!(
        reopened.completed,
        GtasksField::Unset,
        "reopening drops the time"
    );

    let since = renamed
        .updated
        .clone()
        .expect("a task carries its update time");
    retry("task delete", || {
        client
            .app
            .gtasks_task_delete(&mut client.session, list_id, &sibling_id, None)
    });

    let incremental = GtasksTaskListParams {
        updated_min: Some(&since),
        show_deleted: true,
        show_hidden: true,
        ..Default::default()
    };
    let changed = retry("tasks list", || {
        client
            .app
            .gtasks_task_list(&mut client.session, list_id, &incremental)
    });
    let deleted = changed
        .items
        .iter()
        .find(|task| task.id.as_deref() == Some(sibling_id.as_str()))
        .expect("the incremental listing returns the deletion");
    assert_eq!(deleted.deleted, GtasksField::Set(true));

    let listed = retry("tasks list", || {
        client
            .app
            .gtasks_task_list(&mut client.session, list_id, &Default::default())
    });
    assert!(
        listed
            .items
            .iter()
            .all(|t| t.id.as_deref() != Some(&sibling_id)),
        "a default listing hides deleted tasks"
    );

    let moved = retry("task move", || {
        client.app.gtasks_task_move(
            &mut client.session,
            list_id,
            &child_id,
            &GtasksTaskMoveParams {
                destination_tasklist: Some(other_id),
                ..Default::default()
            },
        )
    });
    assert_eq!(moved.id.as_deref(), Some(child_id.as_str()));
    assert_eq!(moved.parent, None);

    let everything = GtasksTaskListParams {
        show_deleted: true,
        show_hidden: true,
        ..Default::default()
    };
    let source = retry("tasks list", || {
        client
            .app
            .gtasks_task_list(&mut client.session, list_id, &everything)
    });
    assert!(
        source
            .items
            .iter()
            .all(|t| t.id.as_deref() != Some(&child_id))
    );

    retry("tasks clear", || {
        client.app.gtasks_task_clear(&mut client.session, other_id)
    });
    let cleared = retry("tasks list", || {
        client
            .app
            .gtasks_task_list(&mut client.session, other_id, &everything)
    });
    let hidden = cleared
        .items
        .iter()
        .find(|task| task.id.as_deref() == Some(child_id.as_str()))
        .expect("a hidden task stays listable");
    assert_eq!(hidden.hidden, Some(true));
    assert_eq!(hidden.deleted, GtasksField::Unset);

    let child = retry("subtask insert", || {
        client.app.gtasks_task_insert(
            &mut client.session,
            list_id,
            &titled("child 2"),
            Some(&parent_id),
            None,
        )
    });
    let child_id = child.id.clone().expect("the inserted task carries an id");
    retry("task delete", || {
        client
            .app
            .gtasks_task_delete(&mut client.session, list_id, &parent_id, None)
    });
    let child = retry("task get", || {
        client
            .app
            .gtasks_task_get(&mut client.session, list_id, &child_id)
    });
    assert_eq!(child.deleted, GtasksField::Set(true));
}

/// A bare task carrying a title.
fn titled(title: &str) -> GtasksTask {
    GtasksTask {
        title: GtasksField::Set(String::from(title)),
        ..Default::default()
    }
}

fn precondition_failed(err: &GtasksSendError) -> bool {
    err.is_precondition_failed()
}

/// Who the run acts as.
#[derive(Clone, Copy, Debug)]
enum Principal {
    /// The service account itself, on the task lists it owns.
    ServiceAccount,
    /// The Workspace user the service account acts for.
    Delegated,
}

fn connect(principal: Principal) -> Live {
    env_logger::try_init().ok();

    let view = NetView {
        connect_timeout: Some(TIMEOUT),
        read_timeout: Some(TIMEOUT),
        write_timeout: Some(TIMEOUT),
        ..NetView::default()
    };
    let mut app = App::new(&Config(Arc::new(view)));

    let token = token(&mut app, principal);
    let session = GtasksSession::new(SecretString::from(format!("Bearer {token}")));

    Live { app, session }
}

/// The bearer token the run authenticates with.
///
/// `GTASKS_ACCESS_TOKEN` short-circuits everything when it is set, for
/// the token you minted by hand. Otherwise a service account key, held
/// inline in `GTASKS_SERVICE_ACCOUNT_KEY` or at the path
/// `GTASKS_SERVICE_ACCOUNT_KEY_FILE`, is traded for a fresh token,
/// acting as `GTASKS_SERVICE_ACCOUNT_SUBJECT` for a delegated principal.
fn token(app: &mut App, principal: Principal) -> String {
    if let Ok(token) = env::var("GTASKS_ACCESS_TOKEN") {
        return token;
    }

    let Some(key) = service_account_key() else {
        panic!(
            "set GTASKS_ACCESS_TOKEN, or GTASKS_SERVICE_ACCOUNT_KEY / \
             GTASKS_SERVICE_ACCOUNT_KEY_FILE to mint one"
        );
    };

    match principal {
        Principal::ServiceAccount => mint_token(app, &key, None),
        Principal::Delegated => mint_token(app, &key, Some(subject())),
    }
}

/// The Workspace user a delegated principal acts as.
fn subject() -> String {
    env::var("GTASKS_SERVICE_ACCOUNT_SUBJECT").unwrap_or_else(|_| String::from(DEFAULT_SUBJECT))
}

/// The service account key, inline or read from its path.
fn service_account_key() -> Option<String> {
    if let Some(key) = env::var("GTASKS_SERVICE_ACCOUNT_KEY")
        .ok()
        .filter(|key| !key.is_empty())
    {
        return Some(key);
    }

    let path = env::var("GTASKS_SERVICE_ACCOUNT_KEY_FILE").ok()?;
    let key = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("cannot read the service account key at {path}: {err}"));

    Some(key)
}

/// The subset of a service account key file the JWT bearer grant needs.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
struct ServiceAccountKey {
    client_email: String,
    private_key: String,
    #[serde(default = "default_token_uri")]
    token_uri: String,
}

fn default_token_uri() -> String {
    String::from("https://oauth2.googleapis.com/token")
}

/// Signs a JWT bearer assertion with the service account key and trades
/// it for an access token (RFC 7523 section 2.1), acting as `subject`
/// when one is given and as the service account itself otherwise.
///
/// `iat` and `exp` come from the clock here, through the session; the
/// coroutines underneath stay clock-free.
fn mint_token(app: &mut App, key: &str, subject: Option<String>) -> String {
    let key: ServiceAccountKey =
        serde_json::from_str(key).expect("the service account key is valid JSON");

    let signer = Oauth20JwtBearerKey::from_pkcs8_pem(&key.private_key)
        .expect("the service account key holds a PKCS#8 private key");

    let token_uri: Url = key.token_uri.parse().expect("the token URI is a valid URL");

    let mut session = Oauth20Session::new(token_uri, key.client_email.as_str());

    let claims = Oauth20JwtBearerClaims {
        iss: key.client_email.as_str().into(),
        sub: subject.map(Cow::from),
        scope: [Cow::from(TASKS_SCOPE)].into_iter().collect(),
        ..Default::default()
    };

    let assertion = session
        .jwt_bearer_assertion_sign(&signer, claims, None, Duration::from_secs(600))
        .expect("sign the assertion");

    let params = Oauth20JwtBearerGrantRequestParams {
        assertion,
        scope: Default::default(),
    };

    let response = app
        .oauth20_jwt_bearer_grant_request(&mut session, params)
        .expect("trade the assertion for an access token");

    match response {
        Ok(granted) => granted.access_token.expose_secret().to_owned(),
        Err(err) => panic!("the token endpoint refused the assertion: {err:?}"),
    }
}

/// Milliseconds since the Unix epoch, to mint a unique list name per
/// run.
fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

/// Runs `body`, then `cleanup` whichever way `body` went, and only then
/// re-raises a panic `body` may have raised.
///
/// These flows run against a real account and every step panics on
/// failure, so a teardown written as the last statements of a flow
/// would be skipped the moment anything goes wrong.
fn with_cleanup<B, C>(client: &mut Live, body: B, cleanup: C)
where
    B: FnOnce(&mut Live),
    C: FnOnce(&mut Live),
{
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| body(client)));

    if panic::catch_unwind(AssertUnwindSafe(|| cleanup(client))).is_err() {
        eprintln!("WARNING: cleanup itself failed, the account may hold leftovers");
    }

    if let Err(payload) = outcome {
        panic::resume_unwind(payload);
    }
}

fn report_leftover(what: &str, id: &str, err: &dyn Debug) {
    eprintln!("WARNING: could not clean up {what} `{id}`, remove it by hand: {err:?}");
}

/// Runs a call, retrying with a growing delay while Google rate limits
/// it, and panics on any other error.
fn retry<T>(what: &str, mut call: impl FnMut() -> Result<T, GtasksSendError>) -> T {
    let mut delay = Duration::from_secs(2);

    for attempt in 1..=6 {
        match call() {
            Ok(out) => return out,
            Err(err) if attempt < 6 && rate_limited(&err) => {
                eprintln!("{what}: rate limited, retrying in {delay:?}");
                thread::sleep(delay);
                delay *= 2;
            }
            Err(err) => panic!("{what}: {err:?}"),
        }
    }

    unreachable!("the last attempt either returns or panics")
}

fn rate_limited(err: &GtasksSendError) -> bool {
    err.is_retryable()
        || (err.status() == Some(403) && {
            let message = err.to_string().to_lowercase();
            message.contains("rate limit") || message.contains("usage limits")
        })
}
