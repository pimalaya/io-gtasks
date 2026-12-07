//! # Get a task (`tasks.get`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasks::GtasksTask,
    send::{GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send},
};

/// I/O-free coroutine getting a task by id (`tasks.get`).
///
/// Sends the `tasks.get` request for the given task list and task id.
pub async fn gtasks_task_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    task_id: &str,
) -> Result<GtasksTask, GtasksSendError> {
    debug!("prepare task retrieval");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("task_id: {task_id:?}");

    let url = gtasks_api_url(&["lists", tasklist_id, "tasks", task_id])?;
    let request = gtasks_request(http_auth, "GET", url)?;

    let out = gtasks_send(io, request).await?;

    debug!("task retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
