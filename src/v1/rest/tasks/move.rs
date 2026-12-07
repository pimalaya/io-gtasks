//! # Move a task (`tasks.move`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/move>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_append};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v1::{
    rest::tasks::GtasksTask,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_with, gtasks_send},
};

/// Query parameters for moving a task (`tasks.move`).
///
/// Leaving every one unset moves the task first among the top-level
/// tasks of its own list.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GtasksTaskMoveParams<'a> {
    /// The new parent of the task, which must exist in the destination
    /// list and not be hidden. Unset moves the task to the top level.
    /// An assigned or repeating task can neither become a parent nor
    /// get one, and a completed hidden task cannot be nested.
    pub parent: Option<&'a str>,
    /// The new previous sibling of the task, which must exist and not
    /// be hidden. Unset moves the task first among its siblings, the
    /// only place a completed hidden task can go.
    pub previous: Option<&'a str>,
    /// The list to move the task to. Unset moves it within its own
    /// list. A repeating task cannot change lists.
    pub destination_tasklist: Option<&'a str>,
}

/// I/O-free coroutine moving a task (`tasks.move`).
///
/// Sends the `tasks.move` request for the given task list and task id.
pub async fn gtasks_task_move<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    task_id: &str,
    params: &GtasksTaskMoveParams<'_>,
) -> Result<GtasksTask, GtasksSendError> {
    debug!("prepare task move");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("task_id: {task_id:?}");
    trace!("params: {params:?}");

    let mut url = gtasks_api_url(&["lists", tasklist_id, "tasks", task_id, "move"])?;
    http_query_append(&mut url, params)?;

    let content_type = Some("application/json");
    let request = gtasks_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task moved");
    trace!("out: {out:?}");

    Ok(out)
}
