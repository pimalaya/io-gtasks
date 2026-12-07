//! # List the task lists of the user (`tasklists.list`)
//!
//! <https://developers.google.com/workspace/tasks/reference/rest/v1/tasklists/list>

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_append};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v1::{
    rest::tasklists::GtasksTaskLists,
    send::{GtasksSendError, gtasks_api_url, gtasks_request, gtasks_send},
};

/// Query parameters for listing task lists (`tasklists.list`).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GtasksTasklistListParams<'a> {
    /// The maximum number of task lists to return per page, 1000 by
    /// default and at most.
    pub max_results: Option<u32>,
    /// The page token from a previous list response.
    pub page_token: Option<&'a str>,
}

/// I/O-free coroutine listing the task lists of the user
/// (`tasklists.list`).
///
/// Sends the `tasklists.list` request from the given query parameters.
pub async fn gtasks_tasklist_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    params: &GtasksTasklistListParams<'_>,
) -> Result<GtasksTaskLists, GtasksSendError> {
    debug!("prepare task lists listing");
    trace!("params: {params:?}");

    let mut url = gtasks_api_url(&["users", "@me", "lists"])?;
    http_query_append(&mut url, params)?;

    let request = gtasks_request(http_auth, "GET", url)?;

    let out = gtasks_send(io, request).await?;

    debug!("task lists listed");
    trace!("out: {out:?}");

    Ok(out)
}
