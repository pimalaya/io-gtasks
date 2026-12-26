//! # Replace a task (`tasks.update`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/update>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasks::GtasksTask,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_json, gtasks_send},
};

/// I/O-free coroutine replacing a task (`tasks.update`).
///
/// Sends the `tasks.update` request, replacing the task of the given id
/// as a whole: every writable field the task leaves unset is cleared. The
/// request body is never logged; the task the server returns is, at trace
/// level.
///
/// `if_match` gates the write on the etag a read returned, so a
/// concurrent change comes back as HTTP 412 rather than being
/// overwritten; `None` overwrites unconditionally.
pub async fn gtasks_task_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    task_id: &str,
    task: &GtasksTask,
    if_match: Option<&str>,
) -> Result<GtasksTask, GtasksSendError> {
    debug!("prepare task for update");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("task_id: {task_id:?}");

    let url = gtasks_api_url(&["lists", tasklist_id, "tasks", task_id])?;
    let request = gtasks_request_json(http_auth, "PUT", url, task, if_match)?;

    let out = gtasks_send(io, request).await?;

    debug!("task updated");
    trace!("out: {out:?}");

    Ok(out)
}
