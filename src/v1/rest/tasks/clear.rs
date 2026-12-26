//! # Clear the completed tasks of a task list (`tasks.clear`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/clear>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::send::{
    GtasksNoResponse, GtasksSendError, gtasks_api_url, gtasks_request_with, gtasks_send,
};

/// I/O-free coroutine clearing the completed tasks of a task list
/// (`tasks.clear`).
///
/// Sends the `tasks.clear` request for the given task list id. The
/// completed tasks are hidden rather than deleted: a listing with
/// `showHidden` still returns them.
pub async fn gtasks_task_clear<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
) -> Result<GtasksNoResponse, GtasksSendError> {
    debug!("prepare task list clear");
    trace!("tasklist_id: {tasklist_id:?}");

    let url = gtasks_api_url(&["lists", tasklist_id, "clear"])?;
    let content_type = Some("application/json");
    let request = gtasks_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list cleared");
    trace!("out: {out:?}");

    Ok(out)
}
