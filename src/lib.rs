#![allow(clippy::missing_const_for_fn)]
#![allow(clippy::module_name_repetitions)]
// Fires across the `Hooks` and `Mailer` trait methods, which return `Result` —
// already `#[must_use]` — and are exported API a `#[must_use]` cannot be added
// to without churn. Suppressed on Linux CI but not on macOS, so it also made
// the lint gate platform-dependent.
#![allow(clippy::must_use_candidate)]
#![doc = include_str!("../README.md")]

pub use self::errors::Error;
/// `#[derive(HttpError)]`: implements [`errors::HttpError`] from
/// `#[http(status = 409, code = "...")]` attributes.
#[cfg(feature = "macros")]
pub use loco_macros::HttpError;

mod banner;
pub mod bgworker;
mod byte_size;
mod depcheck;
pub mod initializers;
pub mod prelude;

pub mod data;
pub mod doctor;

#[cfg(feature = "with-db")]
pub mod db;
#[cfg(feature = "with-db")]
pub mod model;
// Under `orm` the database modules keep their paths (`loco_rs::db`, `loco_rs::model`), so the
// final switch renames nothing in apps.
#[cfg(loco_orm_db)]
#[path = "orm/db.rs"]
pub mod db;
#[cfg(loco_orm_db)]
#[path = "orm/model.rs"]
pub mod model;
/// loco-orm, re-exported: `loco_rs::orm::Db`, `loco_rs::orm::Error`.
#[cfg(feature = "orm")]
pub use loco_orm as orm;
#[cfg(feature = "with-db")]
pub mod schema;
#[cfg(all(feature = "db-sqlite", any(feature = "with-db", feature = "worker")))]
pub(crate) mod sqlite_pragmas;
mod tera;

pub mod app;
pub mod auth;
pub mod boot;
pub mod cache;
#[cfg(feature = "cli")]
pub mod cli;
pub mod clock;
pub mod config;
pub mod controller;
mod env_vars;
pub mod environment;
pub mod errors;
pub mod hash;
pub mod logger;
#[cfg(feature = "mailer")]
pub mod mailer;
pub mod net;
#[cfg(feature = "notifications")]
pub mod notifications;
pub mod scheduler;
pub mod task;
#[cfg(feature = "testing-core")]
pub mod testing;
#[cfg(feature = "testing-core")]
pub use axum_test::TestServer;
pub mod storage;
#[cfg(feature = "testing-core")]
pub mod tests_cfg;
pub mod validation;
pub use validator;
#[cfg(feature = "with-db")]
pub mod cargo_config;

/// Application results options list
pub type Result<T, E = Error> = std::result::Result<T, E>;
