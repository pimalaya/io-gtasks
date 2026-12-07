//! # Task lists
//!
//! Offline coverage of the task lists (`tasklists`): the six methods
//! and the task list representation.

mod scripted;

use io_gtasks::v1::{
    field::GtasksField,
    rest::tasklists::{
        GtasksTaskList,
        delete::gtasks_tasklist_delete,
        get::gtasks_tasklist_get,
        insert::gtasks_tasklist_insert,
        list::{GtasksTasklistListParams, gtasks_tasklist_list},
        patch::gtasks_tasklist_patch,
        update::gtasks_tasklist_update,
    },
};

use crate::scripted::*;

const TASKLIST: &str = r#"{"kind":"tasks#taskList","id":"list-1","etag":"\"tag-1\"","title":"Groceries","updated":"2026-11-06T07:51:57.869Z","selfLink":"https://www.googleapis.com/tasks/v1/users/@me/lists/list-1"}"#;

fn titled(title: &str) -> GtasksTaskList {
    GtasksTaskList {
        title: GtasksField::Set(String::from(title)),
        ..Default::default()
    }
}

#[test]
fn lists_task_lists_page_by_page() {
    let params = GtasksTasklistListParams {
        max_results: Some(2),
        page_token: Some("page-2"),
    };
    let body =
        format!(r#"{{"kind":"tasks#taskLists","items":[{TASKLIST}],"nextPageToken":"page-3"}}"#);
    let (request, ret) = exchange(
        gtasks_tasklist_list(IO, &auth(), &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);
    assert_eq!(out.next_page_token.as_deref(), Some("page-3"));

    assert_eq!(
        request_line(&request),
        "GET /tasks/v1/users/@me/lists?maxResults=2&pageToken=page-2"
    );
}

#[test]
fn lists_task_lists_without_a_query() {
    let (request, ret) = exchange(
        gtasks_tasklist_list(IO, &auth(), &Default::default()),
        &json_response("200 OK", "{}"),
    );

    assert!(ret.unwrap().items.is_empty());
    assert_eq!(request_line(&request), "GET /tasks/v1/users/@me/lists");
}

#[test]
fn gets_the_default_task_list() {
    let (request, ret) = exchange(
        gtasks_tasklist_get(IO, &auth(), "@default"),
        &json_response("200 OK", TASKLIST),
    );
    let out = ret.unwrap();

    assert_eq!(out.id.as_deref(), Some("list-1"));
    assert_eq!(out.title, GtasksField::Set(String::from("Groceries")));
    assert_eq!(out.updated.as_deref(), Some("2026-11-06T07:51:57.869Z"));

    assert_eq!(
        request_line(&request),
        "GET /tasks/v1/users/@me/lists/@default"
    );
}

#[test]
fn inserts_a_task_list() {
    let (request, ret) = exchange(
        gtasks_tasklist_insert(IO, &auth(), &titled("Groceries")),
        &json_response("200 OK", TASKLIST),
    );

    assert_eq!(ret.unwrap().id.as_deref(), Some("list-1"));
    assert_eq!(request_line(&request), "POST /tasks/v1/users/@me/lists");
    assert_eq!(request_body(&request), r#"{"title":"Groceries"}"#);
}

#[test]
fn updates_a_task_list() {
    let tasklist = GtasksTaskList {
        id: Some(String::from("list-1")),
        ..titled("Errands")
    };
    let (request, ret) = exchange(
        gtasks_tasklist_update(IO, &auth(), "list-1", &tasklist),
        &json_response("200 OK", TASKLIST),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PUT /tasks/v1/users/@me/lists/list-1"
    );
    assert_eq!(
        request_body(&request),
        r#"{"id":"list-1","title":"Errands"}"#
    );
}

#[test]
fn patches_a_task_list() {
    let (request, ret) = exchange(
        gtasks_tasklist_patch(IO, &auth(), "list-1", &titled("Errands")),
        &json_response("200 OK", TASKLIST),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PATCH /tasks/v1/users/@me/lists/list-1"
    );
    assert_eq!(request_body(&request), r#"{"title":"Errands"}"#);
}

#[test]
fn deletes_a_task_list() {
    let (request, ret) = exchange(
        gtasks_tasklist_delete(IO, &auth(), "list-1"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /tasks/v1/users/@me/lists/list-1"
    );
    assert_eq!(request_body(&request), "");
}
