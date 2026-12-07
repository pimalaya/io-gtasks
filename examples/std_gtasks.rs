//! # Std client
//!
//! Std client: list the open tasks of the default task list.
//!
//! Lists the tasks of the default list still to be done, and prints each
//! one. Needs an OAuth 2.0 access token with the tasks.readonly scope,
//! read from the `GTASKS_ACCESS_TOKEN` environment variable:
//!
//! ```sh
//! GTASKS_ACCESS_TOKEN="<token>" cargo run --example std_gtasks
//! ```
//!
//! The crate picks no TLS provider: this example takes the one its
//! dev-dependency on pimalaya-stream enables (`rustls-ring`).

use std::env;

use io_gtasks::v1::{
    client::{GtasksClient, std::GtasksClientStd},
    rest::tasks::list::GtasksTaskListParams,
};
use secrecy::SecretString;

fn main() {
    env_logger::try_init().ok();

    let token = env::var("GTASKS_ACCESS_TOKEN").expect("GTASKS_ACCESS_TOKEN not set");
    let http_auth = SecretString::from(format!("Bearer {token}"));

    let mut client = GtasksClientStd::new(http_auth, Default::default());

    let params = GtasksTaskListParams {
        max_results: Some(100),
        show_completed: Some(false),
        ..Default::default()
    };

    let tasks = client.task_list("@default", &params).unwrap();

    for task in &tasks.items {
        let due = task.due.as_deref().unwrap_or("(no due date)");
        let title = task.title.as_deref().unwrap_or("(no title)");
        println!("{due}: {title}");
    }
}
