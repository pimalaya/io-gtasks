//! # Create a task (`tasks.insert`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/insert>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasks::GtasksTask,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_json, gtasks_send},
};

/// I/O-free coroutine creating a task (`tasks.insert`).
///
/// Sends the `tasks.insert` request from the given task. The request body
/// is never logged; the task the server returns is, at trace level.
/// `parent` creates it as a subtask of that task rather than at the top
/// level, and `previous` right after that sibling rather than first among
/// its siblings. An assigned task can neither be a parent nor have one.
pub async fn gtasks_task_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    task: &GtasksTask,
    parent: Option<&str>,
    previous: Option<&str>,
) -> Result<GtasksTask, GtasksSendError> {
    debug!("prepare task for creation");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("parent: {parent:?}");
    trace!("previous: {previous:?}");

    let mut url = gtasks_api_url(&["lists", tasklist_id, "tasks"])?;

    if let Some(parent) = parent {
        url.query_pairs_mut().append_pair("parent", parent);
    }

    if let Some(previous) = previous {
        url.query_pairs_mut().append_pair("previous", previous);
    }

    let request = gtasks_request_json(http_auth, "POST", url, task, None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task created");
    trace!("out: {out:?}");

    Ok(out)
}
