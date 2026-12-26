//! # List the tasks of a task list (`tasks.list`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasks/list>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v1::{
    rest::tasks::GtasksTasks,
    send::{GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send},
};

/// Query parameters for listing tasks (`tasks.list`).
///
/// The API has no sync token: an incremental listing filters on
/// `updated_min` instead, with `show_deleted` and `show_hidden` set so
/// that deletions and the tasks completed in other clients come back
/// too.
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GtasksTaskListParams<'a> {
    /// The upper bound on the completion time of the returned tasks, as
    /// an RFC 3339 timestamp.
    pub completed_max: Option<&'a str>,
    /// The lower bound on the completion time of the returned tasks, as
    /// an RFC 3339 timestamp.
    pub completed_min: Option<&'a str>,
    /// The upper bound on the due date of the returned tasks, as an RFC
    /// 3339 timestamp.
    pub due_max: Option<&'a str>,
    /// The lower bound on the due date of the returned tasks, as an RFC
    /// 3339 timestamp.
    pub due_min: Option<&'a str>,
    /// The maximum number of tasks to return per page, 20 by default
    /// and 100 at most.
    pub max_results: Option<u32>,
    /// The page token from a previous list response.
    pub page_token: Option<&'a str>,
    /// Whether to include the tasks assigned to the user from another
    /// surface, such as a document or a chat space.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_assigned: bool,
    /// Whether to include the completed tasks, true by default. The
    /// tasks completed in another client are hidden as well, so they
    /// also need `show_hidden`.
    pub show_completed: Option<bool>,
    /// Whether to include the deleted tasks.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_deleted: bool,
    /// Whether to include the hidden tasks: the ones cleared from their
    /// list, and the ones completed in another client.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_hidden: bool,
    /// The lower bound on the last modification time of the returned
    /// tasks, as an RFC 3339 timestamp.
    pub updated_min: Option<&'a str>,
}

/// I/O-free coroutine listing the tasks of a task list (`tasks.list`).
///
/// Sends the `tasks.list` request from the given query parameters.
pub async fn gtasks_task_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    tasklist_id: &str,
    params: &GtasksTaskListParams<'_>,
) -> Result<GtasksTasks, GtasksSendError> {
    debug!("prepare tasks listing");
    trace!("tasklist_id: {tasklist_id:?}");
    trace!("params: {params:?}");

    let mut url = gtasks_api_url(&["lists", tasklist_id, "tasks"])?;
    http_query_append(&mut url, params)?;

    let request = gtasks_request(http_auth, "GET", url)?;

    let out = gtasks_send(io, request).await?;

    debug!("tasks listed");
    trace!("out: {out:?}");

    Ok(out)
}
