//! # Replace a task list (`tasklists.update`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/update>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasklists::GtasksTaskList,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_json, gtasks_send},
};

/// I/O-free coroutine replacing a task list (`tasklists.update`).
///
/// Sends the `tasklists.update` request, replacing the task list of the
/// given id as a whole. The request body is never logged; the task list
/// the server returns is, at trace level.
pub async fn gtasks_tasklist_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    tasklist: &GtasksTaskList,
) -> Result<GtasksTaskList, GtasksSendError> {
    debug!("prepare task list for update");
    trace!("tasklist_id: {tasklist_id:?}");

    let url = gtasks_api_url(&["users", "@me", "lists", tasklist_id])?;
    let request = gtasks_request_json(http_auth, "PUT", url, tasklist, None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list updated");
    trace!("out: {out:?}");

    Ok(out)
}
