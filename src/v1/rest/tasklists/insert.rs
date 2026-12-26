//! # Create a task list (`tasklists.insert`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/insert>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasklists::GtasksTaskList,
    send::{GtasksSendError, gtasks_api_url, gtasks_request_json, gtasks_send},
};

/// I/O-free coroutine creating a task list (`tasklists.insert`).
///
/// Sends the `tasklists.insert` request from the given task list. The
/// request body is never logged; the task list the server returns is, at
/// trace level.
pub async fn gtasks_tasklist_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist: &GtasksTaskList,
) -> Result<GtasksTaskList, GtasksSendError> {
    debug!("prepare task list for creation");

    let url = gtasks_api_url(&["users", "@me", "lists"])?;
    let request = gtasks_request_json(http_auth, "POST", url, tasklist, None)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list created");
    trace!("out: {out:?}");

    Ok(out)
}
