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
#![doc = include_str!("../README.md")]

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
pub mod task;
#[cfg(feature = "testing")]
pub mod testing;
#[cfg(feature = "testing")]
pub use axum_test::TestServer;
pub mod storage;
#[cfg(feature = "testing")]
pub mod tests_cfg;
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
