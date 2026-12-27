//! `log_subscriber_test.rb`, the rows that were `na(R13)` (unit XN, D3303): the debug line a
//! statement is written as, with and without colour, the `ASYNC` form, and the `↳` source line of
//! verbose query logs. `loco_orm::exec::format_sql_log` / `sql_log_lines` write it from the same
//! fields Rails' `Event` carries.
use std::sync::{Mutex, MutexGuard, PoisonError};

use loco_orm::exec::SqlLogEntry;
use loco_orm::exec::{format_sql_log, set_verbose_query_logs, sql_log_lines, sql_log_lines_here};
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

/// `SQL_COLORINGS`: the statement and the escape code of its colour.
const COLORINGS: [(&str, &str); 8] = [
    ("SELECT", "34"),
    ("INSERT", "32"),
    ("UPDATE", "33"),
    ("DELETE", "31"),
    ("LOCK", "37"),
    ("ROLLBACK", "31"),
    ("TRANSACTION", "36"),
    ("OTHER", "35"),
];

fn event<'a>(sql: &'a str, name: Option<&'a str>) -> SqlLogEntry<'a> {
    SqlLogEntry {
        duration_ms: 0.9,
        sql,
        name,
        ..SqlLogEntry::default()
    }
}

/// The verbose flag is process-wide: the rows that set it run one at a time.
static VERBOSE: Mutex<()> = Mutex::new(());

fn verbose_lock() -> MutexGuard<'static, ()> {
    VERBOSE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tokio::test]
async fn log_subscriber__test_basic_query_logging_coloration() {
    let _cx = Cx::new(&[]).await;
    for (verb, color) in COLORINGS {
        let line = format_sql_log(&event(verb, None), true);
        check_match(
            "L95",
            &line,
            &format!("\x1b\\[1m\x1b\\[{color}m{verb}\x1b\\[0m"),
        );
    }
}

#[tokio::test]
async fn log_subscriber__test_logging_sql_coloration_disabled() {
    let _cx = Cx::new(&[]).await;
    for (verb, color) in COLORINGS {
        let line = format_sql_log(&event(verb, None), false);
        check_match(
            "L105",
            &line,
            &format!("\x1b\\[1m\x1b\\[{color}m{verb}\x1b\\[0m"),
        );
    }
}

#[tokio::test]
async fn log_subscriber__test_basic_payload_name_logging_coloration_generic_sql() {
    let _cx = Cx::new(&[]).await;
    for (verb, _) in COLORINGS {
        let line = format_sql_log(&event(verb, None), true);
        check_match("L114", &line, "\x1b\\[1m\x1b\\[35m \\(0\\.9ms\\)\x1b\\[0m");
        let line = format_sql_log(&event(verb, Some("SQL")), true);
        check_match(
            "L117",
            &line,
            "\x1b\\[1m\x1b\\[35mSQL \\(0\\.9ms\\)\x1b\\[0m",
        );
    }
}

#[tokio::test]
async fn log_subscriber__test_basic_payload_name_logging_coloration_named_sql() {
    let _cx = Cx::new(&[]).await;
    for (verb, _) in COLORINGS {
        for (key, name) in [
            ("L126", "Model Load"),
            ("L129", "Model Exists"),
            ("L132", "ANY SPECIFIC NAME"),
        ] {
            let line = format_sql_log(&event(verb, Some(name)), true);
            check_match(
                key,
                &line,
                &format!("\x1b\\[1m\x1b\\[36m{name} \\(0\\.9ms\\)\x1b\\[0m"),
            );
        }
    }
}

#[tokio::test]
async fn log_subscriber__test_async_query() {
    let _cx = Cx::new(&[]).await;
    let line = format_sql_log(
        &SqlLogEntry {
            duration_ms: 0.9,
            sql: "SELECT * from models",
            name: Some("Model Load"),
            async_lock_wait_ms: Some(0.01),
            ..SqlLogEntry::default()
        },
        false,
    );
    check_match(
        "L139",
        &line,
        r"ASYNC Model Load \(0\.0ms\) \(db time 0\.9ms\)  SELECT",
    );
}

/// The four statements that take a `WHERE ID IN SELECT` after the verb.
const NESTED: [(&str, &str); 4] = [
    ("SELECT", "34"),
    ("INSERT", "32"),
    ("UPDATE", "33"),
    ("DELETE", "31"),
];

#[tokio::test]
async fn log_subscriber__test_query_logging_coloration_with_nested_select() {
    let _cx = Cx::new(&[]).await;
    for (verb, color) in NESTED {
        let sql = format!("{verb} WHERE ID IN SELECT");
        let line = format_sql_log(&event(&sql, None), true);
        check_match(
            "L147",
            &line,
            &format!(
                "\x1b\\[1m\x1b\\[35m \\(0\\.9ms\\)\x1b\\[0m  \x1b\\[1m\x1b\\[{color}m{verb} WHERE ID IN SELECT\x1b\\[0m"
            ),
        );
    }
}

#[tokio::test]
async fn log_subscriber__test_query_logging_coloration_with_multi_line_nested_select() {
    let _cx = Cx::new(&[]).await;
    for (verb, color) in NESTED {
        let sql = format!(
            "        {verb}\n        WHERE ID IN (\n          SELECT ID FROM THINGS\n        )\n"
        );
        let line = format_sql_log(&event(&sql, None), true);
        check_match(
            "L162",
            &line,
            &format!(
                "(?is)\x1b\\[1m\x1b\\[35m \\(0\\.9ms\\)\x1b\\[0m  \x1b\\[1m\x1b\\[{color}m.*{verb}.*\x1b\\[0m"
            ),
        );
    }
}

#[tokio::test]
async fn log_subscriber__test_query_logging_coloration_with_lock() {
    let _cx = Cx::new(&[]).await;
    let select = "      SELECT * FROM\n        (SELECT * FROM mytable FOR UPDATE) ss\n      WHERE col1 = 5;\n";
    let line = format_sql_log(&event(select, None), true);
    check_match(
        "L175",
        &line,
        "(?is)\x1b\\[1m\x1b\\[35m \\(0\\.9ms\\)\x1b\\[0m  \x1b\\[1m\x1b\\[37m.*FOR UPDATE.*\x1b\\[0m",
    );
    let lock = "      LOCK TABLE films IN SHARE MODE;\n";
    let line = format_sql_log(&event(lock, None), true);
    check_match(
        "L181",
        &line,
        "(?is)\x1b\\[1m\x1b\\[35m \\(0\\.9ms\\)\x1b\\[0m  \x1b\\[1m\x1b\\[37m.*LOCK TABLE.*\x1b\\[0m",
    );
}

fn hi_mom() -> SqlLogEntry<'static> {
    SqlLogEntry {
        sql: "hi mom!",
        ..SqlLogEntry::default()
    }
}

#[tokio::test]
async fn log_subscriber__test_verbose_query_logs() {
    let _cx = Cx::new(&[]).await;
    let _guard = verbose_lock();
    set_verbose_query_logs(true);
    let lines = sql_log_lines_here(&hi_mom(), false);
    set_verbose_query_logs(false);
    check("L197", &i64::try_from(lines.len()).unwrap());
    check_match("L198", lines.last().map_or("", String::as_str), "\u{21b3}");
}

#[tokio::test]
async fn log_subscriber__test_verbose_query_with_ignored_callstack() {
    let _cx = Cx::new(&[]).await;
    let _guard = verbose_lock();
    set_verbose_query_logs(true);
    // `def logger.query_source_location; nil; end`
    let lines = sql_log_lines(&hi_mom(), false, None);
    set_verbose_query_logs(false);
    check("L210", &i64::try_from(lines.len()).unwrap());
    check_match("L211", lines.last().map_or("", String::as_str), "\u{21b3}");
}

#[tokio::test]
async fn log_subscriber__test_verbose_query_logs_disabled_by_default() {
    let _cx = Cx::new(&[]).await;
    let _guard = verbose_lock();
    let lines = sql_log_lines_here(&hi_mom(), false);
    check_match("L219", lines.last().map_or("", String::as_str), "\u{21b3}");
}

// ---- bind_parameter_test.rb (unit XN, D3304): the binds the SQL log line shows. ------------------

use std::sync::{Arc, Mutex as StdMutex};

use loco_orm::filter::{set_default, AttrFilter};
use loco_orm::raw;

/// The bind placeholder of a raw statement on this run's dialect.
fn ph(cx: &Cx) -> &'static str {
    match cx.db().dialect() {
        loco_orm::Dialect::Postgres => "$1",
        _ => "?",
    }
}

/// Run `sql` with `value` bound and answer the log line of the statement as the debug log writes it.
async fn logged_line(cx: &Cx, sql: &str, value: impl loco_orm::types::IntoBind) -> String {
    let seen: Arc<StdMutex<Vec<(String, String)>>> = Arc::default();
    let sink = Arc::clone(&seen);
    cx.db().on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((event.sql().to_owned(), event.loggable_binds()));
    });
    raw::select_all(sql)
        .bind(value)
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let (statement, binds) = seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(s, _)| s == sql)
        .cloned()
        .unwrap();
    format_sql_log(
        &SqlLogEntry {
            sql: &statement,
            name: Some("SQL"),
            binds: &binds,
            ..SqlLogEntry::default()
        },
        false,
    )
}

#[tokio::test]
async fn bind_parameter__test_logs_binds_after_type_cast() {
    let cx = Cx::new(&["topics"]).await;
    // `QueryAttribute.new("id", "10", Type::Integer.new)`: the text is cast to the integer 10.
    let id = loco_orm::types::cast::integer("10").unwrap();
    let line = logged_line(
        &cx,
        &format!("select * from topics where id = {}", ph(&cx)),
        id,
    )
    .await;
    check_match("L306", &line, r#"\[\["id", 10\]\]\z"#);
}

#[tokio::test]
async fn bind_parameter__test_logs_unnamed_binds() {
    let cx = Cx::new(&["topics"]).await;
    // A bind with no attribute behind it (no column named by the statement) has no name.
    let line = logged_line(&cx, &format!("select cast({} as text)", ph(&cx)), "abcd").await;
    check_match("L338", &line, r#"\[\[nil, "abcd"\]\]\z"#);
}

#[tokio::test]
async fn bind_parameter__test_binds_with_filtered_attributes() {
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE xn_users (id integer, auth_token text)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    // `ActiveRecord::Base.filter_attributes = [:auth]`
    let _filters = set_default([AttrFilter::name_contains("auth")]);
    let line = logged_line(
        &cx,
        &format!("select * from xn_users where auth_token = {}", ph(&cx)),
        "abcd",
    )
    .await;
    check_match("L370", &line, r#"\[\["auth_token", "\[FILTERED\]"\]\]"#);
}
