//! SQL in the request log, and the query tags added to it.

use std::fmt::Write as _;

use loco_orm::{
    exec::StatementEvent,
    query_logs::{QueryLogs, Tag, TagName},
    Db,
};

use super::{add_sql, filter, is_collecting, SqlEntry};
use crate::{config::Config, controller::RouteInfo, environment::Environment};

/// What the running statement is for.
#[derive(Clone)]
pub(crate) enum Tagged {
    Route(RouteInfo),
    Job(&'static str),
}

tokio::task_local! {
    static TAGGED: Tagged;
}

/// Run `fut` with its statements tagged.
pub(crate) async fn tagged<F: std::future::Future>(what: Tagged, fut: F) -> F::Output {
    TAGGED.scope(what, fut).await
}

fn query_logs() -> QueryLogs {
    let read = |f: fn(&Tagged) -> Option<&'static str>| {
        move || {
            TAGGED
                .try_with(|tagged| f(tagged).map(Into::into))
                .ok()
                .flatten()
        }
    };
    QueryLogs::new()
        .tag(Tag::call(
            TagName::new("controller"),
            read(|t| match t {
                Tagged::Route(info) => Some(info.controller()),
                Tagged::Job(_) => None,
            }),
        ))
        .tag(Tag::call(
            TagName::new("action"),
            read(|t| match t {
                Tagged::Route(info) => Some(info.action()),
                Tagged::Job(_) => None,
            }),
        ))
        .tag(Tag::call(
            TagName::new("job"),
            read(|t| match t {
                Tagged::Job(name) => Some(name),
                Tagged::Route(_) => None,
            }),
        ))
}

/// Apply the config's logging and loading settings to the app's database.
pub(crate) fn install(db: &Db, config: &Config, environment: &Environment) {
    // Process-wide, so only ever switched on: an app booted without the
    // setting does not turn it off for one that has it.
    if config.database.strict_loading_by_default {
        loco_orm::load::set_strict_loading_by_default(true);
    }
    if config.database.query_log_tags {
        db.set_query_logs(query_logs());
    }
    if super::wants_request_log(config, environment) || config.logger.sql_spans {
        db.on_statement(statement);
    }
}

/// One statement: into the current request's record, else (a job, a task) its
/// own debug line.
fn statement(event: &StatementEvent<'_>) {
    let collecting = is_collecting();
    if !collecting && !tracing::enabled!(target: "loco_rs::sql", tracing::Level::DEBUG) {
        return;
    }
    // Rails leaves schema lookups out, and the request block is about queries.
    if event.is_transaction_control() {
        return;
    }
    let name = event.name();
    if name.as_deref() == Some("SCHEMA") {
        return;
    }
    let entry = SqlEntry {
        name: name.unwrap_or_else(|| "SQL".to_string()),
        sql: event.sql().to_string(),
        binds: binds(event),
        ms: event.elapsed().as_secs_f64() * 1000.0,
        cached: event.cached(),
        source: event.source().map(|at| {
            let mut source = String::new();
            let _ = write!(source, "{}:{}", at.file(), at.line());
            source
        }),
        error: event.error().map(ToString::to_string),
    };
    if collecting {
        add_sql(entry);
    } else {
        tracing::debug!(target: "loco_rs::sql", "  {}", entry.line());
    }
}

/// The bound values, with filtered columns masked.
fn binds(event: &StatementEvent<'_>) -> String {
    let names = event.bind_names();
    let filtered = |name: &Option<String>| name.as_deref().is_some_and(filter::is_filtered);
    if !names.iter().any(filtered) {
        return event.loggable_binds();
    }
    let pairs: Vec<String> = event
        .type_casted_binds()
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            let name = names.get(i).and_then(Option::as_deref);
            let shown = if name.is_some_and(filter::is_filtered) && !value.is_null() {
                serde_json::Value::from(filter::FILTERED)
            } else {
                value
            };
            let name = name.map_or_else(|| "nil".to_string(), |n| format!("{n:?}"));
            format!("[{name}, {shown}]")
        })
        .collect();
    format!("[{}]", pairs.join(", "))
}
