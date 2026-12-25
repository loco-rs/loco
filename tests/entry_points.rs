//! What an app compiles to start and to run its commands.
#![cfg(all(loco_db, feature = "cli"))]

use loco_rs::{app::Hooks, cli, controller::RouteSet};

struct CountedApp;

impl Hooks for CountedApp {
    fn app_name() -> &'static str {
        "counted"
    }

    fn routes(_routes: &mut RouteSet) {}
}

/// The framework starts an app and runs its commands with code of its own: only
/// the hooks, and the way to them, are built for the app's type.
#[test]
fn an_app_adds_few_functions_to_the_framework() {
    drop(Box::pin(cli::main::<CountedApp>()) as cli::Main);

    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let functions: Vec<_> = program
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("_ZN") || name.starts_with("_R"))
        .filter(|name| name.contains("CountedApp"))
        .collect();
    let count = functions.len();
    assert!((1..=100).contains(&count), "{count} functions");
}
