//! # Delete a task (`tasks.delete`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/delete>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::send::{
    GtasksNoResponse, GtasksSendError, gtasks_api_url, gtasks_request_with, gtasks_send,
};

/// I/O-free coroutine deleting a task (`tasks.delete`).
///
/// Sends the `tasks.delete` request for the given task list and task id.
/// The task is flagged deleted rather than erased, so a listing with
/// `showDeleted` still returns it, and its subtasks are deleted with it.
/// Deleting an assigned task also deletes the original one on the
/// surface it comes from.
///
/// `if_match` gates the deletion on the etag a read returned, so a task
/// that changed since comes back as HTTP 412 rather than vanishing.
pub async fn gtasks_task_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    task_id: &str,
    if_match: Option<&str>,
) -> Result<GtasksNoResponse, GtasksSendError> {
    debug!("prepare task deletion");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("task_id: {task_id:?}");

    let url = gtasks_api_url(&["lists", tasklist_id, "tasks", task_id])?;
    let request = gtasks_request_with(http_auth, "DELETE", url, None, Vec::new(), if_match)?;

    let out = gtasks_send(io, request).await?;

    debug!("task deleted");
    trace!("out: {out:?}");

    Ok(out)
}
