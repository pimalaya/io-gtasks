//! # Patch a task list (`tasklists.patch`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/patch>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasklists::GtasksTaskList,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_json, gtasks_send},
};

/// I/O-free coroutine patching a task list (`tasklists.patch`).
///
/// Sends the `tasklists.patch` request, merging only the fields the
/// given task list sets. The request body is never logged; the task list
/// the server returns is, at trace level.
pub async fn gtasks_tasklist_patch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    tasklist: &GtasksTaskList,
) -> Result<GtasksTaskList, GtasksSendError> {
    debug!("prepare task list for patch");
    trace!("tasklist_id: {tasklist_id:?}");

    let url = gtasks_api_url(&["users", "@me", "lists", tasklist_id])?;
    let request = gtasks_request_json(http_auth, "PATCH", url, tasklist, None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list patched");
    trace!("out: {out:?}");

    Ok(out)
}
