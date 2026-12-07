//! # Get a task list (`tasklists.get`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v1::{
    rest::tasklists::GtasksTaskList,
    send::{GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send},
};

/// I/O-free coroutine getting a task list by id (`tasklists.get`).
///
/// Sends the `tasklists.get` request for the given task list id,
/// `@default` naming the default list of the user.
pub async fn gtasks_tasklist_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
) -> Result<GtasksTaskList, GtasksSendError> {
    debug!("prepare task list retrieval");
    trace!("tasklist_id: {tasklist_id:?}");

    let url = gtasks_api_url(&["users", "@me", "lists", tasklist_id])?;
    let request = gtasks_request(http_auth, "GET", url)?;

    let out = gtasks_send(io, request).await?;

    debug!("task list retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
