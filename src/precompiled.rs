//! Code every app would otherwise compile again.
//!
//! The entry points are generic over the app ([`Hooks`]), so the compiler builds them, and
//! every `async fn` only they reach, in the app's own binary: on each rebuild. A development
//! build uses an instance a dependency already has, though (`-Z share-generics`, on by default
//! without optimization). Building the entry points once here, for an app with nothing in it,
//! leaves the app with the parts that name its own type.

use crate::{app::Hooks, controller::RouteSet};

struct NoApp;

impl Hooks for NoApp {
    fn app_name() -> &'static str {
        ""
    }

    fn routes(_routes: &mut RouteSet) {}

    #[cfg(loco_db)]
    fn migrations() -> loco_orm::migrate::Migrations {
        loco_orm::migrate::Migrations::new()
    }
}

/// Never called: a public function is compiled whether or not anything calls it.
#[doc(hidden)]
pub fn entry_points() {
    drop(Box::pin(crate::cli::main::<NoApp>()) as std::pin::Pin<Box<dyn Future<Output = _>>>);
}
