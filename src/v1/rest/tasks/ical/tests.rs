use core::error::Error;

use alloc::{
    format,
    string::{String, ToString},
    vec,
};

use serde_json::json;

use crate::v1::{
    field::GtasksField,
    rest::tasks::{
        GtasksTask, GtasksTaskLink, GtasksTaskStatus,
        ical::{GtasksTaskIcalError, rfc3339_utc},
    },
};

fn task() -> GtasksTask {
    GtasksTask {
        id: Some(String::from("task-1")),
        etag: Some(String::from("\"tag-1\"")),
        title: GtasksField::Set(String::from("Buy milk, eggs")),
        updated: Some(String::from("2026-11-05T09:30:00.000Z")),
        parent: Some(String::from("task-0")),
        position: Some(String::from("00000000000000000000")),
        notes: GtasksField::Set(String::from("Two litres\nand a dozen")),
        status: GtasksField::Set(GtasksTaskStatus::Completed),
        due: GtasksField::Set(String::from("2026-11-10T00:00:00.000Z")),
        completed: GtasksField::Set(String::from("2026-11-06T07:52:55.094Z")),
        links: vec![
            GtasksTaskLink {
                link_type: Some(String::from("email")),
                description: Some(String::from("Groceries; list")),
                link: Some(String::from("https://mail.google.com/mail/#all/abc")),
            },
            GtasksTaskLink {
                link_type: Some(String::from("generic")),
                description: Some(String::from("nowhere")),
                link: None,
            },
        ],
        web_view_link: Some(String::from("https://tasks.google.com/task/abc")),
        ..Default::default()
    }
}

#[test]
fn to_ical_projects_every_mapped_field() {
    let ical = task().to_ical().replace("\r\n ", "");

    for line in [
        "BEGIN:VCALENDAR\r\n",
        "BEGIN:VTODO\r\n",
        "UID:task-1\r\n",
        "DTSTAMP:20261105T093000Z\r\n",
        "LAST-MODIFIED:20261105T093000Z\r\n",
        "SUMMARY:Buy milk\\, eggs\r\n",
        "DESCRIPTION:Two litres\\nand a dozen\r\n",
        "STATUS:COMPLETED\r\n",
        "COMPLETED:20261106T075255Z\r\n",
        "DUE;VALUE=DATE:20261110\r\n",
        "RELATED-TO;RELTYPE=PARENT:task-0\r\n",
        "X-GOOGLE-WEB-VIEW-LINK:https://tasks.google.com/task/abc\r\n",
        "LINK;VALUE=URI;LINKREL=related;LABEL=\"Groceries; list\":https://mail.google.com/mail/#all/abc\r\n",
        "END:VTODO\r\n",
    ] {
        assert!(ical.contains(line), "missing {line:?} in:\n{ical}");
    }

    assert_eq!(
        ical.matches("\r\nLINK").count(),
        1,
        "a link without URL is skipped"
    );
}

#[test]
fn to_ical_leaves_out_what_the_task_lacks() {
    let task = GtasksTask {
        id: Some(String::from("task-2")),
        title: GtasksField::Set(String::new()),
        notes: GtasksField::Null,
        status: GtasksField::Set(GtasksTaskStatus::NeedsAction),
        ..Default::default()
    };
    let ical = task.to_ical();

    assert!(ical.contains("STATUS:NEEDS-ACTION\r\n"), "{ical}");

    for name in [
        "SUMMARY",
        "DESCRIPTION",
        "DTSTAMP",
        "COMPLETED",
        "DUE",
        "RELATED-TO",
        "LINK",
    ] {
        assert!(!ical.contains(&format!("\n{name}")), "{name} in:\n{ical}");
    }
}

#[test]
fn from_ical_reads_back_what_to_ical_writes() {
    let source = task();
    let task = GtasksTask::from_ical(source.to_ical().as_bytes()).unwrap();

    assert_eq!(task.title, source.title);
    assert_eq!(task.notes, source.notes);
    assert_eq!(task.status, source.status);
    assert_eq!(task.due, source.due);
    assert_eq!(
        task.completed,
        GtasksField::Set(String::from("2026-11-06T07:52:55.000Z"))
    );
    assert_eq!(task.parent, source.parent);

    assert_eq!(task.id, None);
    assert_eq!(task.etag, None);
    assert_eq!(task.updated, None);
    assert_eq!(task.web_view_link, None);
    assert!(task.links.is_empty());
}

#[test]
fn from_ical_clears_what_the_vtodo_dropped_and_leaves_the_rest_alone() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\n",
        "VERSION:2.0\r\n",
        "PRODID:-//Example//EN\r\n",
        "BEGIN:VTODO\r\n",
        "UID:local-1\r\n",
        "DTSTAMP:20261105T093000Z\r\n",
        "SUMMARY:Call back\r\n",
        "STATUS:NEEDS-ACTION\r\n",
        "CATEGORIES:@phone,next\r\n",
        "PRIORITY:1\r\n",
        "X-PIMALAYA-GTD:waiting\r\n",
        "BEGIN:VALARM\r\n",
        "ACTION:DISPLAY\r\n",
        "TRIGGER:-PT15M\r\n",
        "END:VALARM\r\n",
        "END:VTODO\r\n",
        "END:VCALENDAR\r\n",
    );
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();

    assert_eq!(
        serde_json::to_value(&task).unwrap(),
        json!({
            "title": "Call back",
            "notes": null,
            "status": "needsAction",
            "due": null,
            "completed": null,
        })
    );
}

#[test]
fn from_ical_keeps_the_date_a_due_date_time_is_written_with() {
    for due in [
        "DUE;TZID=America/New_York:20261110T233000",
        "DUE:20261110T233000Z",
        "DUE:20261110T233000",
        "DUE;VALUE=DATE:20261110",
    ] {
        let ical = format!("BEGIN:VTODO\r\nUID:a\r\n{due}\r\nEND:VTODO\r\n");
        let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();

        assert_eq!(
            task.due,
            GtasksField::Set(String::from("2026-11-10T00:00:00.000Z")),
            "{due}"
        );
    }
}

#[test]
fn from_ical_leaves_the_due_date_alone_when_it_cannot_read_it() {
    let ical = "BEGIN:VTODO\r\nUID:a\r\nDUE:next tuesday\r\nEND:VTODO\r\n";
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();

    assert_eq!(task.due, GtasksField::Unset);
}

#[test]
fn from_ical_reads_the_status_from_completed_alone() {
    let ical = "BEGIN:VTODO\r\nUID:a\r\nCOMPLETED:20261101T101500Z\r\nEND:VTODO\r\n";
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(task.status, GtasksField::Set(GtasksTaskStatus::Completed));
    assert_eq!(
        task.completed,
        GtasksField::Set(String::from("2026-11-01T10:15:00.000Z"))
    );

    let ical = "BEGIN:VTODO\r\nUID:a\r\nSTATUS:COMPLETED\r\nEND:VTODO\r\n";
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(task.status, GtasksField::Set(GtasksTaskStatus::Completed));
    assert_eq!(task.completed, GtasksField::Unset);

    for status in ["IN-PROCESS", "CANCELLED", "NEEDS-ACTION"] {
        let ical = format!(
            "BEGIN:VTODO\r\nUID:a\r\nSTATUS:{status}\r\nCOMPLETED:20261101T101500Z\r\nEND:VTODO\r\n"
        );
        let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();
        assert_eq!(task.status, GtasksField::Set(GtasksTaskStatus::NeedsAction));
        assert_eq!(task.completed, GtasksField::Null);
    }
}

#[test]
fn from_ical_reads_only_a_parent_relation() {
    let ical = concat!(
        "BEGIN:VTODO\r\n",
        "UID:a\r\n",
        "RELATED-TO;RELTYPE=CHILD:c\r\n",
        "RELATED-TO;RELTYPE=SIBLING:s\r\n",
        "END:VTODO\r\n",
    );
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(task.parent, None);

    let ical = "BEGIN:VTODO\r\nUID:a\r\nRELATED-TO:p\r\nEND:VTODO\r\n";
    let task = GtasksTask::from_ical(ical.as_bytes()).unwrap();
    assert_eq!(task.parent.as_deref(), Some("p"));
}

#[test]
fn from_ical_reads_a_missing_summary_as_an_empty_title() {
    let task = GtasksTask::from_ical(b"BEGIN:VTODO\r\nUID:a\r\nEND:VTODO\r\n").unwrap();
    assert_eq!(task.title, GtasksField::Set(String::new()));
}

#[test]
fn from_ical_refuses_a_document_without_a_vtodo() {
    let ical = concat!(
        "BEGIN:VCALENDAR\r\n",
        "VERSION:2.0\r\n",
        "BEGIN:VEVENT\r\n",
        "UID:a\r\n",
        "END:VEVENT\r\n",
        "END:VCALENDAR\r\n",
    );
    let err = GtasksTask::from_ical(ical.as_bytes()).unwrap_err();
    assert!(matches!(err, GtasksTaskIcalError::NotATodo(ref name) if name == "VEVENT"));

    let ical = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
    let err = GtasksTask::from_ical(ical.as_bytes()).unwrap_err();
    assert!(matches!(err, GtasksTaskIcalError::NoTodo));

    let err = GtasksTask::from_ical(b"BEGIN:VTODO\r\n").unwrap_err();
    assert!(matches!(err, GtasksTaskIcalError::Parse(_)));
}

#[test]
fn rfc3339_utc_refuses_a_floating_or_malformed_value() {
    assert_eq!(rfc3339_utc("20261101T101500"), None);
    assert_eq!(rfc3339_utc("20261101Z"), None);
    assert_eq!(rfc3339_utc("2026-11-01T10:15:00Z"), None);
}

/// The message of a refused document says its own level only, never
/// the message of its source.
#[test]
fn no_error_message_repeats_its_source() {
    let err = GtasksTask::from_ical(b"BEGIN:VTODO\r\n").unwrap_err();
    let top = err.to_string();
    let mut cur = err.source();

    while let Some(source) = cur {
        assert!(
            !top.contains(&source.to_string()),
            "{top:?} repeats {source}"
        );
        cur = source.source();
    }
}
