//! # Delete a task list (`tasklists.delete`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/delete>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::send::{
    GtasksNoResponse, GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send,
};

/// I/O-free coroutine deleting a task list (`tasklists.delete`).
///
/// Sends the `tasklists.delete` request for the given task list id. The
/// default list of the user cannot be deleted.
pub async fn gtasks_tasklist_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
) -> Result<GtasksNoResponse, GtasksSendError> {
    debug!("prepare task list deletion");
    trace!("tasklist_id: {tasklist_id:?}");

    let url = gtasks_api_url(&["users", "@me", "lists", tasklist_id])?;
    let request = gtasks_request(http_auth, "DELETE", url)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list deleted");
    trace!("out: {out:?}");

    Ok(out)
}
