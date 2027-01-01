//! SQL in the request log, and the query tags added to it.

use std::panic::Location;

use loco_orm::{
    exec::StatementEvent,
    query_logs::{QueryLogs, Tag, TagName},
    Db,
};

use super::{add_sql, count_sql, filter, recording, sql_failed, Recording, SqlEntry};
use crate::{
    bgworker::execution::request_id, config::Config, controller::RouteInfo,
    environment::Environment, logger::Format,
};

/// What the running statement is for.
#[derive(Clone)]
pub enum Tagged {
    Route(RouteInfo),
    Job(&'static str),
}

tokio::task_local! {
    static TAGGED: Tagged;
}

/// Run `fut` with its statements tagged.
pub fn tagged<F: std::future::Future>(
    what: Tagged,
    fut: F,
) -> impl std::future::Future<Output = F::Output> {
    TAGGED.scope(what, fut)
}

/// What the statements run now are tagged with.
pub fn current_tag() -> Option<Tagged> {
    TAGGED.try_with(Clone::clone).ok()
}

pub(super) fn query_logs(with_request_id: bool) -> QueryLogs {
    let read = |f: fn(&Tagged) -> Option<&'static str>| {
        move || {
            TAGGED
                .try_with(|tagged| f(tagged).map(Into::into))
                .ok()
                .flatten()
        }
    };
    let tags = QueryLogs::new()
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
        ));
    if !with_request_id {
        return tags;
    }
    // In a job, the request that queued it.
    tags.tag(Tag::call(TagName::new("request_id"), || {
        request_id().map(|id| (&*id).into())
    }))
}

/// The line of the app a statement comes from: none when Loco itself sends it
/// (a job's record is found by the queue), as Rails leaves its own frames out.
fn app_source(at: &Location<'_>) -> Option<String> {
    let here = Location::caller().file();
    let framework = here
        .strip_suffix("instrumentation/sql.rs")
        .or_else(|| here.strip_suffix("instrumentation\\sql.rs"));
    // Loco's own tests stand in for an app.
    let own = framework.is_some_and(|src| at.file().starts_with(src));
    if own && !at.file().ends_with("tests.rs") {
        return None;
    }
    Some(format!("{}:{}", at.file(), at.line()))
}

/// Apply the config's logging and loading settings to the app's database.
pub fn install(db: &Db, config: &Config, environment: &Environment) {
    // Process-wide, so only ever switched on: an app booted without the
    // setting does not turn it off for one that has it.
    if config.database.strict_loading_by_default {
        loco_orm::load::set_strict_loading_by_default(true);
    }
    if config.database.query_log_tags {
        db.set_query_logs(query_logs(config.database.query_log_request_id));
    }
    if super::wants_request_log(config, environment) || config.logger.spans {
        let print = matches!(config.logger.format, Format::Rails | Format::Json);
        db.on_statement_when(
            move || wants_details(print),
            move |event| statement(event, print),
        );
    }
}

/// Whether anything but the count and the time of a statement is logged.
fn wants_details(print: bool) -> bool {
    recording().map_or_else(
        || print && tracing::enabled!(target: "loco_rs::sql", tracing::Level::DEBUG),
        |recording| recording == Recording::Text,
    )
}

/// One statement: into the current request's record, else (a job, a task) its
/// own debug line.
fn statement(event: &StatementEvent<'_>, print: bool) {
    let recording = recording();
    if recording.is_none()
        && !(print && tracing::enabled!(target: "loco_rs::sql", tracing::Level::DEBUG))
    {
        return;
    }
    // Rails leaves schema lookups out, and the request block is about queries.
    if event.is_transaction_control() {
        return;
    }
    if event.is_schema() {
        return;
    }
    let ms = event.elapsed().into();
    if recording.is_some() && event.error().is_some() {
        sql_failed(&shown(event));
    }
    if recording == Some(Recording::Count) {
        return count_sql(ms);
    }
    let entry = SqlEntry {
        name: event.name().unwrap_or_else(|| "SQL".to_string()),
        sql: shown(event),
        binds: binds(event),
        ms,
        cached: event.cached(),
        source: event.source().and_then(app_source),
        error: event
            .error()
            .map(|error| super::scrub::text(&error.to_string())),
    };
    if recording.is_some() {
        add_sql(entry);
    } else {
        tracing::debug!(target: "loco_rs::sql", "  {}", entry.line());
    }
}

/// The statement without its literals, and without the secrets of the request
/// that stand where the database reads a name: `"s3cret"` in raw SQL.
fn shown(event: &StatementEvent<'_>) -> String {
    super::scrub::values(event.loggable_sql().into_owned())
}

/// The bound values as Rails prints them, with secrets masked: filtered
/// columns, binds whose column the SQL does not name (it may be any of them),
/// everything in Loco's session tables, and the value of a filtered param or
/// job argument whatever it is compared with.
fn binds(event: &StatementEvent<'_>) -> String {
    let private = event.sql().contains("loco_session") || event.sql().contains("loco_remember");
    let binds =
        event.loggable_binds_hiding(|column| private || column.is_none_or(filter::is_filtered));
    super::scrub::values(binds)
}
