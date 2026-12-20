//! Query assertions for tests (Rails `ActiveRecord::Assertions::QueryAssertions`): count or match the SQL a
//! block sends. The `assert_*` forms panic with Rails' message; the `check_*` forms hand the failure back as
//! a value, for a test that expects it.
//!
//! ```
//! # use loco_orm::prelude::*;
//! # use loco_orm::query_assertions::*;
//! # use loco_orm::raw;
//! # #[tokio::main] async fn main() -> Result<()> {
//! let db = Db::connect("sqlite::memory:").await?;
//! assert_queries_count(1, async { raw::execute("SELECT 1").run().await.unwrap(); }).on(&db).await;
//! assert_no_queries(async {}).on(&db).await;
//! assert_queries_match("SELECT", Some(1), async { raw::execute("SELECT 1").run().await.unwrap(); }).on(&db).await;
//! # Ok(()) }
//! ```

use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::exec::{Current, Db, Run};

/// The pool of the database in scope ([`Current`]); an assertion with none panics, as a
/// failed one does.
#[allow(
    clippy::panic,
    reason = "a query assertion with no pool in scope is a broken test, reported by panicking"
)]
fn db_in_scope() -> Db {
    Current::db().unwrap_or_else(|| match Current::get() {
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("the executor in scope has no pool to watch"),
    })
}

/// What matches a statement's SQL (Rails' `match === sql`): a `&str` is a substring, a closure any test.
pub trait QueryMatch {
    /// Whether `sql` matches.
    fn matches(&self, sql: &str) -> bool;
}

impl QueryMatch for &str {
    fn matches(&self, sql: &str) -> bool {
        sql.contains(*self)
    }
}

impl QueryMatch for String {
    fn matches(&self, sql: &str) -> bool {
        sql.contains(self.as_str())
    }
}

impl<F: Fn(&str) -> bool> QueryMatch for F {
    fn matches(&self, sql: &str) -> bool {
        self(sql)
    }
}

/// The statements a block sent: `queries` without introspection (`SCHEMA`) and query-cache answers (Rails'
/// `SQLCounter#log`), `all` with the introspection ones (`include_schema: true`).
#[derive(Debug, Clone, Default)]
pub struct Captured {
    /// The statements without introspection and query-cache answers.
    pub queries: Vec<String>,
    /// Every statement, introspection included.
    pub all: Vec<String>,
}

impl Captured {
    fn pick(&self, include_schema: bool) -> &[String] {
        if include_schema {
            &self.all
        } else {
            &self.queries
        }
    }
}

/// Run `fut` and return its output with the statements it sent.
pub fn capture_queries<T>(
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = (T, Captured)>> {
    Run::__new(async move {
        let db = &db_in_scope();
        let log = Arc::new(Mutex::new(Captured::default()));
        let sink = Arc::clone(&log);
        let out = db
            .subscribed(
                move |event| {
                    if event.cached() {
                        return;
                    }
                    let mut log = sink
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    log.all.push(event.sql().to_owned());
                    if event.name().as_deref() != Some("SCHEMA") {
                        log.queries.push(event.sql().to_owned());
                    }
                },
                fut.into_future(),
            )
            .await;
        let captured = log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        (out, captured)
    })
}

fn listing(queries: &[String]) -> String {
    if queries.is_empty() {
        String::new()
    } else {
        format!("\nQueries:\n{}", queries.join("\n"))
    }
}

/// [`assert_queries_count`] as a value: `Err` holds Rails' message (`1 instead of 2 queries were executed.`).
/// `count: None` is "any number, at least one".
pub fn check_queries_count<T>(
    count: Option<usize>,
    include_schema: bool,
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = (T, Result<(), String>)>> {
    Run::__new(async move {
        let (out, captured) = capture_queries(fut).await;
        let queries = captured.pick(include_schema);
        let verdict = match count {
            Some(n) if queries.len() != n => Err(format!(
                "{} instead of {n} queries were executed. Queries: {}",
                queries.len(),
                queries.join("\n\n")
            )),
            None if queries.is_empty() => Err(format!(
                "1 or more queries expected, but none were executed.{}",
                listing(queries)
            )),
            _ => Ok(()),
        };
        (out, verdict)
    })
}

/// Rails `assert_queries_count(n) { .. }`: panics unless the block sent exactly `n` statements.
#[allow(
    clippy::panic,
    reason = "a failed assertion reports by panicking, as Rails' `assert_*` raise"
)]
#[allow(
    clippy::missing_panics_doc,
    reason = "test and fixture helper: it panics by design to fail the test"
)]
pub fn assert_queries_count<T>(
    count: usize,
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = T>> {
    Run::__new(async move {
        let (out, verdict) = check_queries_count(Some(count), false, fut).await;
        if let Err(message) = verdict {
            panic!("{message}");
        }
        out
    })
}

/// Rails `assert_queries_count { .. }` with no count: panics unless the block sent at least one statement.
#[allow(
    clippy::panic,
    reason = "a failed assertion reports by panicking, as Rails' `assert_*` raise"
)]
#[allow(
    clippy::missing_panics_doc,
    reason = "test and fixture helper: it panics by design to fail the test"
)]
pub fn assert_any_queries<T>(fut: impl IntoFuture<Output = T>) -> Run<impl Future<Output = T>> {
    Run::__new(async move {
        let (out, verdict) = check_queries_count(None, false, fut).await;
        if let Err(message) = verdict {
            panic!("{message}");
        }
        out
    })
}

/// Rails `assert_no_queries { .. }`.
pub fn assert_no_queries<T>(fut: impl IntoFuture<Output = T>) -> Run<impl Future<Output = T>> {
    Run::__new(async move { assert_queries_count(0, fut).await })
}

/// [`assert_queries_match`] as a value.
#[allow(
    clippy::similar_names,
    reason = "names kept as written; a rename would touch unrelated lines"
)]
pub fn check_queries_match<T>(
    matcher: impl QueryMatch,
    count: Option<usize>,
    include_schema: bool,
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = (T, Result<(), String>)>> {
    Run::__new(async move {
        let (out, captured) = capture_queries(fut).await;
        let queries = captured.pick(include_schema);
        let matched = queries.iter().filter(|q| matcher.matches(q)).count();
        let verdict = match count {
            Some(n) if matched != n => Err(format!(
                "{matched} instead of {n} queries were executed.{}",
                listing(queries)
            )),
            None if matched == 0 => Err(format!(
                "1 or more queries expected, but none were executed.{}",
                listing(queries)
            )),
            _ => Ok(()),
        };
        (out, verdict)
    })
}

/// Rails `assert_queries_match(pattern, count: ..) { .. }`: panics unless `count` statements (at least one when
/// `None`) match.
#[allow(
    clippy::panic,
    reason = "a failed assertion reports by panicking, as Rails' `assert_*` raise"
)]
#[allow(
    clippy::missing_panics_doc,
    reason = "test and fixture helper: it panics by design to fail the test"
)]
pub fn assert_queries_match<T>(
    matcher: impl QueryMatch,
    count: Option<usize>,
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = T>> {
    Run::__new(async move {
        let (out, verdict) = check_queries_match(matcher, count, false, fut).await;
        if let Err(message) = verdict {
            panic!("{message}");
        }
        out
    })
}

/// Rails `assert_no_queries_match(pattern) { .. }`.
pub fn assert_no_queries_match<T>(
    matcher: impl QueryMatch,
    fut: impl IntoFuture<Output = T>,
) -> Run<impl Future<Output = T>> {
    Run::__new(async move { assert_queries_match(matcher, Some(0), fut).await })
}
