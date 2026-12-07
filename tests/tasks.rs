//! # Tasks
//!
//! The tasks (`tasks`): the eight methods, their query parameters, the
//! task representation and the tri-state of its writable fields.

mod scripted;

use io_gtasks::v1::{
    field::GtasksField,
    rest::tasks::{
        GtasksSurfaceType, GtasksTask, GtasksTaskStatus,
        clear::gtasks_task_clear,
        delete::gtasks_task_delete,
        get::gtasks_task_get,
        insert::gtasks_task_insert,
        list::{GtasksTaskListParams, gtasks_task_list},
        r#move::{GtasksTaskMoveParams, gtasks_task_move},
        patch::gtasks_task_patch,
        update::gtasks_task_update,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::scripted::*;

const TASK: &str = r#"{
  "kind": "tasks#task",
  "id": "task-1",
  "etag": "\"tag-1\"",
  "title": "Buy milk",
  "updated": "2026-11-06T07:52:50.536Z",
  "selfLink": "https://www.googleapis.com/tasks/v1/lists/list-1/tasks/task-1",
  "parent": "task-0",
  "position": "00000000000000000001",
  "notes": "Two litres",
  "status": "completed",
  "due": "2026-11-12T00:00:00.000Z",
  "completed": "2026-11-06T07:52:55.094Z",
  "deleted": true,
  "hidden": true,
  "links": [{"type": "email", "description": "Groceries", "link": "https://mail.google.com/mail/#all/abc"}],
  "webViewLink": "https://tasks.google.com/task/abc?sa=6",
  "assignmentInfo": {
    "linkToTask": "https://docs.google.com/document/d/doc-1",
    "surfaceType": "SOME_FUTURE_SURFACE",
    "driveResourceInfo": {"driveFileId": "doc-1", "resourceKey": "key-1"},
    "spaceInfo": {"space": "spaces/space-1"}
  }
}"#;

fn titled(title: &str) -> GtasksTask {
    GtasksTask {
        title: GtasksField::Set(String::from(title)),
        ..Default::default()
    }
}

#[test]
fn lists_tasks_with_every_filter() {
    let params = GtasksTaskListParams {
        completed_max: Some("2026-11-30T00:00:00Z"),
        completed_min: Some("2026-11-01T00:00:00Z"),
        due_max: Some("2026-12-31T00:00:00Z"),
        due_min: Some("2026-12-01T00:00:00Z"),
        max_results: Some(100),
        page_token: Some("page-2"),
        show_assigned: true,
        show_completed: Some(false),
        show_deleted: true,
        show_hidden: true,
        updated_min: Some("2026-11-06T07:52:00.000Z"),
    };
    let body = format!(r#"{{"kind":"tasks#tasks","items":[{TASK}],"nextPageToken":"page-3"}}"#);
    let (request, ret) = exchange(
        gtasks_task_list(IO, &auth(), "list-1", &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);
    assert_eq!(out.next_page_token.as_deref(), Some("page-3"));

    assert!(request_line(&request).starts_with("GET /tasks/v1/lists/list-1/tasks?"));

    for pair in [
        "completedMax=2026-11-30T00%3A00%3A00Z",
        "completedMin=2026-11-01T00%3A00%3A00Z",
        "dueMax=2026-12-31T00%3A00%3A00Z",
        "dueMin=2026-12-01T00%3A00%3A00Z",
        "maxResults=100",
        "pageToken=page-2",
        "showAssigned=true",
        "showCompleted=false",
        "showDeleted=true",
        "showHidden=true",
        "updatedMin=2026-11-06T07%3A52%3A00.000Z",
    ] {
        assert_query(&request, pair);
    }
}

/// The false flags stay off the wire, and so does an unset `showCompleted`,
/// whose server default is true.
#[test]
fn lists_tasks_without_a_query() {
    let (request, ret) = exchange(
        gtasks_task_list(IO, &auth(), "@default", &Default::default()),
        &json_response("200 OK", "{}"),
    );

    assert!(ret.unwrap().items.is_empty());

    assert_eq!(request_line(&request), "GET /tasks/v1/lists/@default/tasks");
}

#[test]
fn gets_a_task_with_every_field() {
    let (request, ret) = exchange(
        gtasks_task_get(IO, &auth(), "list-1", "task-1"),
        &json_response("200 OK", TASK),
    );
    let task = ret.unwrap();

    assert_eq!(
        request_line(&request),
        "GET /tasks/v1/lists/list-1/tasks/task-1"
    );

    assert_eq!(task.id.as_deref(), Some("task-1"));
    assert_eq!(task.etag.as_deref(), Some("\"tag-1\""));
    assert_eq!(task.title.as_deref(), Some("Buy milk"));
    assert_eq!(task.parent.as_deref(), Some("task-0"));
    assert_eq!(task.position.as_deref(), Some("00000000000000000001"));
    assert_eq!(task.notes.as_deref(), Some("Two litres"));
    assert_eq!(task.status, GtasksField::Set(GtasksTaskStatus::Completed));
    assert_eq!(task.due.as_deref(), Some("2026-11-12T00:00:00.000Z"));
    assert_eq!(task.completed.as_deref(), Some("2026-11-06T07:52:55.094Z"));
    assert_eq!(task.deleted, GtasksField::Set(true));
    assert_eq!(task.hidden, Some(true));
    assert_eq!(task.links[0].link_type.as_deref(), Some("email"));
    assert_eq!(task.links[0].description.as_deref(), Some("Groceries"));
    assert_eq!(
        task.web_view_link.as_deref(),
        Some("https://tasks.google.com/task/abc?sa=6")
    );

    let assignment = task.assignment_info.expect("the assignment is parsed");
    assert_eq!(
        assignment.surface_type,
        Some(GtasksSurfaceType::ContextTypeUnspecified),
        "an unknown surface reads as unspecified"
    );
    assert_eq!(
        assignment
            .drive_resource_info
            .and_then(|info| info.drive_file_id),
        Some(String::from("doc-1"))
    );
    assert_eq!(
        assignment.space_info.and_then(|info| info.space),
        Some(String::from("spaces/space-1"))
    );
}

#[test]
fn reads_a_minimal_task_as_unset_fields() {
    let body = r#"{"id":"task-1","title":"","status":"needsAction","links":[]}"#;
    let (_, ret) = exchange(
        gtasks_task_get(IO, &auth(), "list-1", "task-1"),
        &json_response("200 OK", body),
    );
    let task = ret.unwrap();

    assert_eq!(task.title, GtasksField::Set(String::new()));
    assert_eq!(task.status, GtasksField::Set(GtasksTaskStatus::NeedsAction));
    assert_eq!(task.notes, GtasksField::Unset);
    assert_eq!(task.due, GtasksField::Unset);
    assert_eq!(task.completed, GtasksField::Unset);
    assert_eq!(task.deleted, GtasksField::Unset);
    assert_eq!(task.parent, None);
}

#[test]
fn inserts_a_subtask_after_a_sibling() {
    let task = GtasksTask {
        notes: GtasksField::Null,
        due: GtasksField::Set(String::from("2026-11-10T00:00:00.000Z")),
        ..titled("Buy milk")
    };
    let (request, ret) = exchange(
        gtasks_task_insert(IO, &auth(), "list-1", &task, Some("task-0"), Some("task-9")),
        &json_response("200 OK", TASK),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "POST /tasks/v1/lists/list-1/tasks?parent=task-0&previous=task-9"
    );
    assert_eq!(
        request_body(&request),
        r#"{"title":"Buy milk","notes":null,"due":"2026-11-10T00:00:00.000Z"}"#
    );
}

#[test]
fn inserts_a_top_level_task() {
    let (request, _) = exchange(
        gtasks_task_insert(IO, &auth(), "list-1", &titled("a"), None, None),
        &json_response("200 OK", TASK),
    );

    assert_eq!(request_line(&request), "POST /tasks/v1/lists/list-1/tasks");
}

#[test]
fn updates_a_task_under_a_guard() {
    let task = GtasksTask {
        id: Some(String::from("task-1")),
        status: GtasksField::Set(GtasksTaskStatus::NeedsAction),
        ..titled("Buy milk")
    };
    let (request, ret) = exchange(
        gtasks_task_update(IO, &auth(), "list-1", "task-1", &task, Some("\"tag-1\"")),
        &json_response("200 OK", TASK),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PUT /tasks/v1/lists/list-1/tasks/task-1"
    );
    assert!(request.contains("If-Match: \"tag-1\""), "got: {request}");
    assert_eq!(
        request_body(&request),
        r#"{"id":"task-1","title":"Buy milk","status":"needsAction"}"#
    );
}

#[test]
fn patches_a_task_clearing_what_is_null() {
    let task = GtasksTask {
        notes: GtasksField::Null,
        due: GtasksField::Null,
        completed: GtasksField::Null,
        status: GtasksField::Set(GtasksTaskStatus::NeedsAction),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gtasks_task_patch(IO, &auth(), "list-1", "task-1", &task, None),
        &json_response("200 OK", TASK),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "PATCH /tasks/v1/lists/list-1/tasks/task-1"
    );
    assert!(!request.contains("If-Match"), "got: {request}");
    assert_eq!(
        request_body(&request),
        r#"{"notes":null,"status":"needsAction","due":null,"completed":null}"#
    );
}

#[test]
fn deletes_a_task() {
    let (request, ret) = exchange(
        gtasks_task_delete(IO, &auth(), "list-1", "task-1", None),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /tasks/v1/lists/list-1/tasks/task-1"
    );
}

#[test]
fn moves_a_task_to_another_list() {
    let params = GtasksTaskMoveParams {
        parent: Some("task-0"),
        previous: Some("task-9"),
        destination_tasklist: Some("list-2"),
    };
    let (request, ret) = exchange(
        gtasks_task_move(IO, &auth(), "list-1", "task-1", &params),
        &json_response("200 OK", TASK),
    );

    assert_eq!(ret.unwrap().id.as_deref(), Some("task-1"));

    assert_eq!(
        request_line(&request),
        "POST /tasks/v1/lists/list-1/tasks/task-1/move?parent=task-0&previous=task-9&destinationTasklist=list-2"
    );
    assert_eq!(request_body(&request), "");
}

#[test]
fn moves_a_task_first_at_the_top_level() {
    let (request, _) = exchange(
        gtasks_task_move(IO, &auth(), "list-1", "task-1", &Default::default()),
        &json_response("200 OK", TASK),
    );

    assert_eq!(
        request_line(&request),
        "POST /tasks/v1/lists/list-1/tasks/task-1/move"
    );
}

#[test]
fn clears_the_completed_tasks_of_a_list() {
    let (request, ret) = exchange(
        gtasks_task_clear(IO, &auth(), "list-1"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(request_line(&request), "POST /tasks/v1/lists/list-1/clear");
}

#[test]
fn reads_an_unknown_status_without_failing_the_page() {
    let body =
        r#"{"items":[{"id":"task-1","status":"inProgress"},{"id":"task-2","status":"completed"}]}"#;
    let (_, ret) = exchange(
        gtasks_task_list(IO, &auth(), "list-1", &Default::default()),
        &json_response("200 OK", body),
    );
    let items = ret.unwrap().items;

    assert_eq!(items.len(), 2);
    assert_eq!(
        items[0].status.as_option(),
        Some(&GtasksTaskStatus::Unknown)
    );
    assert_eq!(
        items[1].status.as_option(),
        Some(&GtasksTaskStatus::Completed)
    );
}

#[test]
fn leaves_an_unknown_status_out_of_a_write() {
    let task: GtasksTask =
        serde_json::from_str(r#"{"title":"Buy milk","status":"inProgress"}"#).unwrap();
    let (request, _) = exchange(
        gtasks_task_update(IO, &auth(), "list-1", "task-1", &task, None),
        &json_response("200 OK", "{}"),
    );

    assert_eq!(request_body(&request), r#"{"title":"Buy milk"}"#);
}

#[derive(Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
struct Body {
    #[serde(default, skip_serializing_if = "GtasksField::is_unset")]
    notes: GtasksField<String>,
    #[serde(default, skip_serializing_if = "GtasksField::is_unset")]
    deleted: GtasksField<bool>,
}

#[test]
fn unset_fields_are_omitted() {
    let body = serde_json::to_value(Body::default()).unwrap();
    assert_eq!(body, json!({}));
}

#[test]
fn null_fields_serialize_as_explicit_null() {
    let body = Body {
        notes: GtasksField::Null,
        deleted: GtasksField::Null,
    };

    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        json!({ "notes": null, "deleted": null })
    );
}

#[test]
fn deserialization_distinguishes_missing_from_null() {
    let body: Body = serde_json::from_value(json!({ "notes": null })).unwrap();
    assert_eq!(body.notes, GtasksField::Null);
    assert_eq!(body.deleted, GtasksField::Unset);

    let body: Body = serde_json::from_value(json!({ "deleted": false })).unwrap();
    assert_eq!(body.notes, GtasksField::Unset);
    assert_eq!(body.deleted, GtasksField::Set(false));
}
