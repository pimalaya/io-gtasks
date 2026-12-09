//! # Std catalogue
//!
//! Std catalogue: list the open tasks of the default task list.
//!
//! Lists the tasks of the default list still to be done, and prints each
//! one. Needs an OAuth 2.0 access token with the tasks.readonly scope,
//! read from the `GTASKS_ACCESS_TOKEN` environment variable:
//!
//! ```sh
//! GTASKS_ACCESS_TOKEN="<token>" cargo run --example std_gtasks
//! ```
//!
//! The crate picks no TLS provider: this example's catalogue takes
//! io-free-hosts' std net module with the provider its dev-dependency
//! enables (`rustls-ring`).

use std::{env, sync::Arc};

use io_free_hosts::net::view::NetView;
use io_gtasks::v1::{
    client::{GtasksRun, GtasksSession},
    rest::tasks::list::GtasksTaskListParams,
};
use secrecy::SecretString;

io_free::app! {
    net: io_free_hosts::net::std;
    env: io_free_hosts::env::std;
}

/// The application's configuration: the net view alone, shared with the
/// net module.
struct Config(Arc<NetView>);

impl AsRef<Arc<NetView>> for Config {
    fn as_ref(&self) -> &Arc<NetView> {
        &self.0
    }
}

fn main() {
    env_logger::try_init().ok();

    let token = env::var("GTASKS_ACCESS_TOKEN").expect("GTASKS_ACCESS_TOKEN not set");
    let http_auth = SecretString::from(format!("Bearer {token}"));

    let config = Config(Arc::new(NetView::default()));
    let mut app = App::new(&config);
    let mut session = GtasksSession::new(http_auth);

    let params = GtasksTaskListParams {
        max_results: Some(100),
        show_completed: Some(false),
        ..Default::default()
    };

    let tasks = app
        .gtasks_task_list(&mut session, "@default", &params)
        .unwrap();

    for task in &tasks.items {
        let due = task.due.as_deref().unwrap_or("(no due date)");
        let title = task.title.as_deref().unwrap_or("(no title)");
        println!("{due}: {title}");
    }
}
