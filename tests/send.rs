//! # The exchange
//!
//! The exchange every coroutine runs: the authorized request builder, the
//! path encoding, the entity tag guard, the JSON parsing, the error
//! envelope and its retry delay, the redirect refusal and, on the scripted
//! host, the request as asked and a host failure.

mod scripted;

use core::{error::Error, time::Duration};

use io_free::net::connect::NetProfile;
use io_gtasks::v1::{
    rest::{
        tasklists::get::gtasks_tasklist_get,
        tasks::{delete::gtasks_task_delete, get::gtasks_task_get},
    },
    send::{
        GTASKS_API_BASE, GtasksApiError, GtasksNoResponse, GtasksSendError, gtasks_api_url,
        gtasks_request, gtasks_request_with, gtasks_send, parse_api_error,
    },
};
use io_http::{
    coroutine::{HttpSendError, HttpYield},
    rfc3986::query::{HttpQuerySerializeError, http_query_append},
    rfc9110::request::HttpRequest,
    rfc9112::send::Http11SendError,
};
use secrecy::SecretString;
use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::scripted::*;

#[test]
fn targets_the_versioned_api_base() {
    assert_eq!(GTASKS_API_BASE, "https://tasks.googleapis.com/tasks/v1/");
}

#[test]
fn authorizes_every_request() {
    let (request, ret) = exchange(
        gtasks_tasklist_get(IO, &auth(), "@default"),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    assert!(
        request.contains("Authorization: Bearer fake-token"),
        "got: {request}"
    );
    assert!(
        request.contains("Accept: application/json"),
        "got: {request}"
    );
    assert!(
        request.contains("host: tasks.googleapis.com"),
        "got: {request}"
    );
    assert!(!request.contains("If-Match"), "got: {request}");
}

#[test]
fn encodes_each_path_segment_on_its_own() {
    let (request, _) = exchange(
        gtasks_task_get(IO, &auth(), "a/b?c#d", "x:y z"),
        &json_response("200 OK", "{}"),
    );

    assert_eq!(
        request_line(&request),
        "GET /tasks/v1/lists/a%2Fb%3Fc%23d/tasks/x:y%20z"
    );
}

#[test]
fn guards_a_write_with_the_given_entity_tag() {
    let (request, ret) = exchange(
        gtasks_task_delete(IO, &auth(), "list-1", "task-1", Some("\"tag-1\"")),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /tasks/v1/lists/list-1/tasks/task-1"
    );
    assert!(request.contains("If-Match: \"tag-1\""), "got: {request}");
}

#[test]
fn recognises_a_failed_entity_tag_guard() {
    let response = json_response(
        "412 Precondition Failed",
        r#"{"error":{"code":412,"message":"Precondition Failed"}}"#,
    );
    let (_, ret) = exchange(
        gtasks_task_delete(IO, &auth(), "list-1", "task-1", Some("\"old\"")),
        &response,
    );
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert!(err.is_precondition_failed());
    assert!(!err.is_retryable());
}

#[test]
fn surfaces_the_error_envelope() {
    let response = json_response(
        "403 Forbidden",
        r#"{"error":{"code":403,"message":"Insufficient Permission","errors":[]}}"#,
    );
    let (_, ret) = exchange(gtasks_tasklist_get(IO, &auth(), "@default"), &response);
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert_eq!(err.status(), Some(403));
    assert!(err.to_string().contains("Insufficient Permission"));
    assert!(!err.is_retryable());
    assert!(!err.is_precondition_failed());
}

#[test]
fn falls_back_to_the_raw_error_body() {
    let response = http_response("502 Bad Gateway", &[], "upstream exploded");
    let (_, ret) = exchange(gtasks_tasklist_get(IO, &auth(), "@default"), &response);
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert_eq!(err.status(), Some(502));
    assert!(err.to_string().contains("upstream exploded"));
    assert!(err.is_retryable());
}

#[test]
fn refuses_to_follow_a_redirect() {
    let response = http_response(
        "302 Found",
        &[("Location", "https://elsewhere.example.org/")],
        "",
    );
    let (request, ret) = exchange(gtasks_tasklist_get(IO, &auth(), "@default"), &response);
    let Err(err) = ret else {
        panic!("expected a redirect refusal");
    };

    assert!(
        matches!(&err, GtasksSendError::UnexpectedRedirect(url) if url.as_str() == "https://elsewhere.example.org/"),
        "got: {err}"
    );
    assert_eq!(err.status(), None);
    assert_eq!(request.matches("GET ").count(), 1, "got: {request}");
}

#[test]
fn surfaces_a_broken_http_reply() {
    let (_, ret) = exchange(
        gtasks_tasklist_get(IO, &auth(), "@default"),
        b"definitely not HTTP\r\n\r\n",
    );
    let Err(err) = ret else {
        panic!("expected a transport error");
    };

    assert!(matches!(err, GtasksSendError::Send(_)), "got: {err}");
    assert_eq!(err.status(), None);
    assert!(!err.is_retryable());
}

#[test]
fn reports_an_unparsable_success_body() {
    let response = json_response("200 OK", "{not json");
    let (_, ret) = exchange(gtasks_tasklist_get(IO, &auth(), "@default"), &response);
    let Err(err) = ret else {
        panic!("expected a parse error");
    };

    assert!(
        matches!(err, GtasksSendError::ParseResponse(_)),
        "got: {err}"
    );
}

#[test]
fn flags_the_transient_statuses_as_retryable() {
    let error = |status, body: &[u8]| {
        let mut err = GtasksApiError::parse(status, body);
        err.method = String::from("GET");
        GtasksSendError::Api(Box::new(err))
    };

    for status in [429, 500, 502, 503, 504] {
        let err = error(status, b"busy");
        assert!(err.is_retryable(), "{status} should be retryable");
    }

    for status in [400, 401, 403, 404, 409, 412] {
        let err = error(status, b"nope");
        assert!(!err.is_retryable(), "{status} should not be retryable");
    }
}

/// A 5xx may follow a write that landed: only a safe method is worth
/// sending again on it, while a rate limit is worth it for any method.
#[test]
fn a_5xx_is_worth_sending_again_only_to_a_safe_method() {
    let unavailable = r#"{"error":{"code":503,"message":"backend error"}}"#;
    let unavailable = http_response("503 Service Unavailable", &[], unavailable);
    let auth = auth();

    let get = gtasks_task_get(IO, &auth, "@default", "t1");
    let (_, ret) = exchange(get, &unavailable);
    let err = ret.unwrap_err();
    assert_eq!(err.api().unwrap().method, "GET");
    assert!(err.is_retryable());

    let delete = gtasks_task_delete(IO, &auth, "@default", "t1", None);
    let (_, ret) = exchange(delete, &unavailable);
    let err = ret.unwrap_err();
    assert_eq!(err.api().unwrap().method, "DELETE");
    assert!(!err.is_retryable());

    let throttled = r#"{"error":{"code":429,"message":"slow down","status":"RESOURCE_EXHAUSTED"}}"#;
    let throttled = http_response("429 Too Many Requests", &[], throttled);
    let delete = gtasks_task_delete(IO, &auth, "@default", "t1", None);
    let (_, ret) = exchange(delete, &throttled);
    assert!(ret.unwrap_err().is_retryable());

    let parsed = GtasksApiError::parse(503, b"");
    assert!(parsed.method.is_empty());
    assert!(!parsed.is_retryable());
}

/// An envelope without a code keeps the HTTP status, and a blank message
/// falls back rather than surfacing as an empty error.
#[test]
fn parses_error_bodies() {
    let (status, message) =
        parse_api_error(400, br#"{"error":{"code":403,"message":"Forbidden"}}"#);
    assert_eq!(status, 403);
    assert_eq!(message, "Forbidden");

    let (status, message) = parse_api_error(418, br#"{"error":{"message":"   "}}"#);
    assert_eq!(status, 418);
    assert_eq!(message, "unknown Tasks API error");

    let (status, message) = parse_api_error(500, b"  boom  ");
    assert_eq!(status, 500);
    assert_eq!(message, "boom");

    let (status, message) = parse_api_error(503, b"");
    assert_eq!(status, 503);
    assert_eq!(message, "unknown Tasks API error");
}

#[test]
fn refuses_an_id_the_path_would_drop() {
    for id in ["", ".", "..", ".\t.", "a\tb", "\n", "a\rb"] {
        let task = refused(gtasks_task_get(IO, &auth(), "list-1", id));
        assert!(
            matches!(task, Some(Err(GtasksSendError::InvalidRequest(_)))),
            "task id {id:?} should be refused before any request"
        );

        let list = refused(gtasks_task_get(IO, &auth(), id, "task-1"));
        assert!(
            matches!(list, Some(Err(GtasksSendError::InvalidRequest(_)))),
            "task list id {id:?} should be refused before any request"
        );
    }
}

#[test]
fn keeps_an_encoded_dot_segment_as_an_id() {
    let (request, _) = exchange(
        gtasks_task_get(IO, &auth(), "list-1", "%2e%2e"),
        &json_response("200 OK", "{}"),
    );

    assert_eq!(
        request_line(&request),
        "GET /tasks/v1/lists/list-1/tasks/%252e%252e"
    );
}

#[test]
fn refuses_an_entity_tag_holding_a_control_character() {
    for tag in ["\"a\"\r\nX-Injected: 1", "\"a\"\n", "\"a\"\0", "\"a\"\t"] {
        let out = refused(gtasks_task_delete(
            IO,
            &auth(),
            "list-1",
            "task-1",
            Some(tag),
        ));
        assert!(
            matches!(out, Some(Err(GtasksSendError::InvalidRequest(_)))),
            "entity tag {tag:?} should be refused before any request"
        );
    }
}

#[test]
fn refuses_a_token_holding_a_line_break() {
    let auth = SecretString::from("Bearer fake-token\r\nX-Injected: 1");
    let out = refused(gtasks_tasklist_get(IO, &auth, "@default"));

    let Some(Err(err)) = out else {
        panic!("expected a refusal before any request, got {out:?}");
    };

    assert!(
        matches!(err, GtasksSendError::InvalidRequest(_)),
        "got: {err:?}"
    );
    assert!(!err.to_string().contains("X-Injected"), "got: {err}");
}

#[test]
fn flags_a_rate_limit_reason_as_retryable() {
    let err = api_error(
        "403 Forbidden",
        &[],
        r#"{"error":{"code":403,"message":"Rate Limit Exceeded","errors":[{"domain":"usageLimits","reason":"rateLimitExceeded","message":"Rate Limit Exceeded"}],"status":"PERMISSION_DENIED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"RATE_LIMIT_EXCEEDED"}]}}"#,
    );
    let api = err.api().unwrap();

    assert_eq!(api.reasons, ["rateLimitExceeded"]);
    assert_eq!(api.google_status.as_deref(), Some("PERMISSION_DENIED"));
    assert_eq!(api.detail_reasons, ["RATE_LIMIT_EXCEEDED"]);
    assert!(api.has_reason("rateLimitExceeded"));
    assert!(err.is_rate_limited());
    assert!(err.is_retryable());
}

/// Waiting does not lift the daily quota.
#[test]
fn tells_a_rate_limit_from_another_refusal() {
    let error = |code: u16, reason: &str, status: &str| {
        GtasksApiError::parse(
            code,
            format!(
                r#"{{"error":{{"code":{code},"message":"no","errors":[{{"reason":"{reason}"}}],"status":"{status}"}}}}"#
            )
            .as_bytes(),
        )
    };

    assert!(error(403, "userRateLimitExceeded", "PERMISSION_DENIED").is_rate_limited());
    assert!(error(403, "quotaExceeded", "PERMISSION_DENIED").is_rate_limited());
    assert!(error(400, "badRequest", "RESOURCE_EXHAUSTED").is_rate_limited());
    assert!(error(429, "badRequest", "UNKNOWN").is_rate_limited());

    let daily = error(403, "dailyLimitExceeded", "PERMISSION_DENIED");
    assert!(daily.has_reason("dailyLimitExceeded"));
    assert!(!daily.is_rate_limited());
    assert!(!daily.is_retryable());

    let denied = error(403, "insufficientPermissions", "PERMISSION_DENIED");
    assert!(!denied.is_rate_limited());

    let missing = error(404, "notFound", "NOT_FOUND");
    assert!(missing.is_not_found());
    assert!(!missing.is_retryable());
}

#[test]
fn carries_the_delay_of_the_retry_after_header() {
    let err = api_error("429 Too Many Requests", &[("Retry-After", "120")], "busy");

    assert_eq!(err.retry_after(), Some(Duration::from_secs(120)));
}

/// The header wins over the envelope.
#[test]
fn carries_the_delay_of_the_envelope() {
    let body = r#"{"error":{"code":429,"message":"busy","status":"RESOURCE_EXHAUSTED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"RATE_LIMIT_EXCEEDED"},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"1.5s"}]}}"#;
    let err = api_error("429 Too Many Requests", &[], body);

    assert_eq!(err.retry_after(), Some(Duration::from_millis(1500)));
    assert_eq!(err.api().unwrap().detail_reasons, ["RATE_LIMIT_EXCEEDED"]);

    let err = api_error("429 Too Many Requests", &[("Retry-After", "7")], body);
    assert_eq!(err.retry_after(), Some(Duration::from_secs(7)));
}

/// A delay of another shape must not cost the envelope.
#[test]
fn reads_no_delay_out_of_a_date_or_a_malformed_value() {
    for value in ["Fri, 13 Nov 2026 12:00:00 GMT", "-5", "+5", "soon", ""] {
        let err = api_error("503 Service Unavailable", &[("Retry-After", value)], "");
        assert_eq!(err.retry_after(), None, "got a delay out of {value:?}");
    }

    let err = api_error("503 Service Unavailable", &[], "");
    assert_eq!(err.retry_after(), None);

    let body =
        r#"{"error":{"code":429,"message":"busy","details":[{"retryDelay":{"seconds":30}}]}}"#;
    let err = api_error("400 Bad Request", &[], body);
    assert_eq!(err.status(), Some(429));
    assert_eq!(err.retry_after(), None);
}

/// A refusal reads the same whether the server keeps the connection or
/// closes it: connections are the host's, and the error carries no
/// keep-alive flag any more.
#[test]
fn reads_a_refusal_the_same_whatever_the_connection() {
    let kept = api_error("404 Not Found", &[("Connection", "keep-alive")], "");
    let closed = api_error("404 Not Found", &[("Connection", "close")], "");

    assert_eq!(kept.api(), closed.api());
    assert!(closed.is_not_found());
}

/// Runs an exchange answered by a non-2xx response and returns its
/// error.
fn api_error(status: &str, headers: &[(&str, &str)], body: &str) -> GtasksSendError {
    let response = http_response(status, headers, body);
    let (_, ret) = exchange(gtasks_tasklist_get(IO, &auth(), "@default"), &response);

    match ret {
        Err(err) => err,
        Ok(_) => panic!("expected an API error"),
    }
}

/// A method that is not a token is refused by the layer's serialiser
/// before any byte is written, and reads as an invalid request naming
/// the method.
#[test]
fn refuses_a_method_that_is_not_a_token() {
    let url = gtasks_api_url(&["users", "@me", "lists"]).unwrap();
    let request = gtasks_request(&auth(), "GE T", url).unwrap();
    let (written, ret) = exchange(gtasks_send::<_, serde_json::Value>(IO, request), b"");

    assert!(written.is_empty(), "got: {written}");
    assert!(
        matches!(&ret, Err(GtasksSendError::InvalidRequest(reason)) if reason.contains("GE T")),
        "got: {ret:?}"
    );
}

/// No parameter struct of the crate holds a value the serializer
/// refuses, so the refusal is provoked on the two lines every call
/// taking parameters builds its URL with.
#[test]
fn refuses_a_parameter_the_query_cannot_carry() {
    #[derive(Serialize)]
    struct Params {
        pair: (u32, u32),
    }

    fn list_url(params: &Params) -> Result<Url, GtasksSendError> {
        let mut url = gtasks_api_url(&["users", "@me", "lists"])?;
        http_query_append(&mut url, params)?;
        Ok(url)
    }

    let err = list_url(&Params { pair: (1, 2) }).unwrap_err();
    let cause = HttpQuerySerializeError::UnsupportedShape;

    assert!(
        matches!(&err, GtasksSendError::InvalidRequest(_)),
        "got: {err:?}"
    );
    assert_eq!(err.to_string(), format!("Invalid Tasks request: {cause}"));
    assert!(err.source().is_none());
}

fn get(path: &[&str]) -> HttpRequest {
    let auth = SecretString::from("Bearer fake-token");
    let url = gtasks_api_url(path).unwrap();
    gtasks_request(&auth, "GET", url).unwrap()
}

/// The request asked is the one built, with the default profile, the
/// host of its URL written by the host's serialiser.
#[test]
fn request_is_asked_as_built() {
    let request = get(&["users", "@me", "lists", "@default"]);
    let run = script(gtasks_send::<_, Value>(IO, request), vec![ok(b"{}")]);
    let wire = run.wire();

    assert!(
        wire.starts_with("GET /tasks/v1/users/@me/lists/@default HTTP/1.1\r\n"),
        "{wire}"
    );
    assert!(wire.contains("host: tasks.googleapis.com\r\n"), "{wire}");
    assert!(
        wire.contains("Authorization: Bearer fake-token\r\n"),
        "{wire}"
    );
    assert!(wire.contains("Accept: application/json\r\n"), "{wire}");

    let HttpYield::Send(params) = &run.asked[0] else {
        panic!("expected one HttpSend");
    };
    assert_eq!(params.profile, NetProfile::default());
}

#[test]
fn empty_success_body_reads_as_an_empty_object() {
    let request = get(&["users", "@me", "lists", "L1"]);
    let run = script(
        gtasks_send::<_, GtasksNoResponse>(IO, request),
        vec![send(204, b"")],
    );
    assert_eq!(run.output.unwrap(), GtasksNoResponse);

    let request = get(&["users", "@me", "lists", "L1"]);
    let run = script(gtasks_send::<_, Value>(IO, request), vec![send(200, b"")]);
    assert_eq!(run.output.unwrap(), serde_json::json!({}));
}

/// A redirect is a value, never followed nor handed to the host to
/// decide; neither its message nor its `Debug` holds the userinfo or
/// the query values of the URL it names.
#[test]
fn redirect_returns_unexpected_redirect() {
    let location = "https://alice:hunter2@other.example.com/tasks/?token=s3cr3t";
    let request = get(&["users", "@me", "lists"]);
    let reply = send_with(302, &[("Location", location)]);
    let run = script(gtasks_send::<_, Value>(IO, request), vec![reply]);

    assert!(run.decides().is_empty());

    let err = run.output.unwrap_err();
    let message = err.to_string();

    assert!(
        matches!(&err, GtasksSendError::UnexpectedRedirect(url) if url.as_str() == location),
        "{err:?}"
    );
    assert!(!message.contains("hunter2"), "{message}");
    assert!(!message.contains("s3cr3t"), "{message}");
    let shown = "https://[REDACTED]@other.example.com/tasks/?token=[REDACTED]";
    assert!(message.ends_with(shown), "{message}");

    let debug = format!("{err:?}");
    assert!(!debug.contains("hunter2"), "{debug}");
    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(debug.contains(shown), "{debug}");
}

/// A 3xx carrying no location reads as its status.
#[test]
fn redirect_without_location_returns_api_error() {
    let request = get(&["users", "@me", "lists"]);
    let run = script(gtasks_send::<_, Value>(IO, request), vec![send(302, b"")]);

    assert_eq!(run.output.unwrap_err().status(), Some(302));
}

#[test]
fn host_failure_returns_send_error() {
    let request = get(&["users", "@me", "lists"]);
    let reply = fail(HttpSendError::Send(Http11SendError::Eof));
    let run = script(gtasks_send::<_, Value>(IO, request), vec![reply]);

    assert!(matches!(
        run.output.unwrap_err(),
        GtasksSendError::Send(HttpSendError::Send(Http11SendError::Eof))
    ));
}

/// The token is checked where the request is built, before anything
/// is asked, and the error never quotes it.
#[test]
fn token_holding_a_control_character_is_refused() {
    for token in ["Bearer fake\r\nX-Injected: 1", "Bearer fake\n", "Bearer \0"] {
        let auth = SecretString::from(token);
        let url = gtasks_api_url(&["users", "@me", "lists"]).unwrap();
        let err = gtasks_request(&auth, "GET", url).unwrap_err();

        assert!(
            matches!(&err, GtasksSendError::InvalidRequest(_)),
            "{err:?}"
        );
        assert!(!err.to_string().contains("fake"), "{err}");
    }
}

/// A method that is not a token is refused by the host's serialiser
/// and read as an invalid request, as one refused before it is asked.
#[test]
fn head_refused_by_the_host_is_an_invalid_request() {
    use io_http::rfc9110::request::HttpRequestError;

    let auth = SecretString::from("Bearer fake-token");
    let url = gtasks_api_url(&["users", "@me", "lists"]).unwrap();
    let request = gtasks_request_with(&auth, "GE T", url, None, Vec::new(), None).unwrap();
    let refusal = HttpRequestError::InvalidMethod("GE T".into());
    let reply = fail(HttpSendError::Send(Http11SendError::InvalidRequest(
        refusal,
    )));
    let run = script(gtasks_send::<_, Value>(IO, request), vec![reply]);

    assert!(
        matches!(run.output, Err(GtasksSendError::InvalidRequest(_))),
        "{:?}",
        run.output
    );
}
