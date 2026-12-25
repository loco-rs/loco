#![allow(
    clippy::missing_const_for_fn,
    reason = "`const` on a public function is a promise its body can then never break"
)]
#![allow(
    clippy::module_name_repetitions,
    reason = "the prelude exports types without their module, so `MailerWorker` keeps its full name"
)]
// Fires across the `Hooks` and `Mailer` trait methods, which return `Result` —
// already `#[must_use]` — and are exported API a `#[must_use]` cannot be added
// to without churn. Suppressed on Linux CI but not on macOS, so it also made
// the lint gate platform-dependent.
#![allow(clippy::must_use_candidate)]
// Extractors, tasks and hooks implement `async fn` trait methods whose shape is
// axum's or the app's; many read a header or a map and never await. Spelling
// the returned future by hand would be noisier and no faster.
#![allow(clippy::unused_async_trait_impl)]
// Copies and locks a request, a job or a query would pay for.
#![cfg_attr(
    not(test),
    warn(
        clippy::assigning_clones,
        clippy::await_holding_lock,
        clippy::await_holding_refcell_ref,
        clippy::format_collect,
        clippy::large_futures,
        clippy::large_types_passed_by_value,
        clippy::mutex_atomic,
        clippy::mutex_integer,
        clippy::needless_collect,
        clippy::needless_pass_by_value,
        clippy::rc_buffer,
        clippy::rc_mutex,
        clippy::redundant_clone
    )
)]
//! The Loco framework. Apps use it as [`loco-rs`](https://docs.rs/loco-rs), which
//! re-exports all of this crate and adds the test helpers.
//!
//! What the test helpers need of the framework's internals is public here and hidden from the
//! documentation: this crate is the same with and without them, so `cargo test` in an app does
//! not compile it again.

pub use self::errors::Error;
/// `#[derive(HttpError)]`: implements [`errors::HttpError`] from
/// `#[http(status = 409, code = "...")]` attributes.
pub use loco_macros::{FilteredDebug, HttpError};

mod backtrace;
mod banner;
pub mod bgworker;
mod byte_size;
mod depcheck;
pub mod initializers;
pub mod prelude;

pub mod data;
pub mod doctor;

#[cfg(loco_db)]
pub mod db;
#[cfg(loco_db)]
pub mod model;
/// loco-orm, Loco's ORM, re-exported: `loco_rs::orm::Db`, `loco_rs::orm::Error`.
#[cfg(loco_db)]
pub use loco_orm as orm;
// Read only by the SQLite queue worker.
#[cfg(feature = "sqlite")]
pub(crate) mod sqlite_pragmas;
mod tera;

pub mod app;
#[cfg(loco_db)]
pub mod attachments;
pub mod auth;
pub mod boot;
pub mod cache;
#[cfg(feature = "cli")]
pub mod cli;
pub mod clock;
pub mod config;
#[cfg(all(feature = "console", loco_db))]
mod console;
pub mod controller;
pub mod credentials;
pub mod describe;
mod env_vars;
pub mod environment;
pub mod error_reporter;
pub mod errors;
pub mod hash;
mod instrumentation;
pub mod jobs;
pub mod logger;
#[cfg(feature = "mailer")]
pub mod mailer;
pub mod net;
#[cfg(feature = "notifications")]
pub mod notifications;
// Only a development build shares instances across crates.
#[cfg(all(feature = "cli", debug_assertions))]
#[doc(hidden)]
pub mod precompiled;
mod say;
pub mod scheduler;
mod server;
mod spawn;
pub use spawn::spawn;
pub mod storage;
pub mod task;
// A context without an app, for tests.
#[doc(hidden)]
pub mod tests_cfg;
// `loco-rs` owns the test helpers; the unit tests of this crate use some of them on this crate.
#[cfg(test)]
#[allow(dead_code, unused_imports)]
#[path = "../facade/testing/mod.rs"]
mod testing;
// The macros write paths through `::loco_rs`.
#[cfg(test)]
extern crate self as loco_rs;
pub mod validation;
/// The [`validator`](https://docs.rs/validator) crate, which checks the
/// parameters of a request. `#[derive(Validate)]` works here without
/// `validator` in the app's own `Cargo.toml`.
pub mod validator {
    pub use ::validator::*;
    pub use loco_macros::Validate;

    #[doc(hidden)]
    pub mod __derive {
        pub use ::validator::Validate;
        pub use loco_macros::__erase;
    }
}

/// Application results options list
pub type Result<T, E = Error> = std::result::Result<T, E>;
