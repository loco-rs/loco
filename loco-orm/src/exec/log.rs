//! The SQL log line (Rails `ActiveRecord::LogSubscriber`): one `tracing` event per
//! statement, `Book Load (0.3ms)  SELECT ... [["id", 1]]`, binary binds shown by size.

use super::instrument::StatementEvent;
use crate::ast::StatementKind;
use crate::driver::bind_names::known_names;
use crate::error::Dialect;
use crate::types::Value;
use std::fmt::{self, Write as _};

/// The tracing target of the SQL log; enable it with `loco_orm::sql=debug`.
pub const LOG_TARGET: &str = "loco_orm::sql";

pub use crate::error::MASK;

/// Room for a bind with its name (`["created_at", "2026-03-01 12:00:00"], `).
const BIND_LENGTH: usize = 48;

/// A bind as Rails' log shows it (`type_casted_binds`): text, dates and times as quoted strings
/// (`"2026-03-02"`, `"2026-03-01 12:00:00"`, a fraction only when it is not zero), a decimal without
/// trailing zeros (`1.5`), a boolean as `1`/`0` on SQLite and `true`/`false` on PostgreSQL.
///
/// Written into the line as it goes: a statement's log line makes no string per bind.
struct Shown<'a>(&'a Value, Dialect);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(value, dialect) = *self;
        match value {
            Value::Null => f.write_str("nil"),
            Value::Bytes(bytes) => write!(f, "\"<{} bytes of binary data>\"", bytes.len()),
            Value::Text(text) => show_text(f, text, dialect),
            Value::Bool(b) if dialect == Dialect::Sqlite => f.write_str(if *b { "1" } else { "0" }),
            Value::Bool(b) => write!(f, "{b}"),
            Value::I16(n) => write!(f, "{n}"),
            Value::I32(n) => write!(f, "{n}"),
            Value::I64(n) => write!(f, "{n}"),
            Value::F32(n) => write!(f, "{n}"),
            Value::F64(n) => write!(f, "{n}"),
            Value::Date(d) => write!(f, "\"{d}\""),
            Value::Timestamp(t) => show_date(f, &t.naive_utc()),
            Value::NaiveDateTime(t) => show_date(f, t),
            Value::Time(t) => write!(f, "\"{}\"", t.format("%H:%M:%S")),
            Value::Uuid(u) => write!(f, "\"{u}\""),
            Value::Decimal(d) => f.write_str(&show_decimal(d, dialect)),
            Value::Numeric(text) => f.write_str(text),
            Value::Json(j) => write!(f, "{:?}", j.to_string()),
            Value::Array(items) => show_array(f, items, dialect),
        }
    }
}

fn show_date(f: &mut fmt::Formatter<'_>, t: &chrono::NaiveDateTime) -> fmt::Result {
    match crate::types::quoted_date_buf(t) {
        Ok((bytes, len)) => {
            let text = std::str::from_utf8(&bytes[..usize::from(len)]).unwrap_or_default();
            write!(f, "\"{text}\"")
        }
        Err(text) => write!(f, "\"{text}\""),
    }
}

/// A text bind: quoted, and on PostgreSQL an array literal shown as the array it spells.
fn show_text(f: &mut fmt::Formatter<'_>, text: &str, dialect: Dialect) -> fmt::Result {
    if dialect == Dialect::Postgres
        && let Some(shown) = array_text(text)
    {
        return write!(f, "{shown:?}");
    }
    write!(f, "{text:?}")
}

/// A decimal without trailing zeros (`1.5`, `2.0`); PostgreSQL's driver sends a `numeric` as text, which Rails logs
/// as a string.
fn show_decimal(d: &rust_decimal::Decimal, dialect: Dialect) -> String {
    let mut text = d.normalize().to_string();
    if !text.contains('.') {
        text.push_str(".0");
    }
    if dialect == Dialect::Postgres {
        format!("{text:?}")
    } else {
        text
    }
}

/// An array bind as the `"{a,b}"` literal Rails logs.
fn show_array(f: &mut fmt::Formatter<'_>, items: &[Value], dialect: Dialect) -> fmt::Result {
    f.write_str("\"{")?;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(",")?;
        }
        match item {
            Value::Text(t) if t.contains([' ', ',', '"', '{', '}']) => write!(f, "{t:?}")?,
            Value::Text(t) => f.write_str(t)?,
            other => write!(f, "{}", Shown(other, dialect))?,
        }
    }
    f.write_str("}\"")
}

/// A one-dimensional PostgreSQL array literal written with every element quoted (`{"a","b c"}`),
/// as Rails writes it: an element is quoted only when it has to be (`{a,"b c"}`).
fn array_text(text: &str) -> Option<String> {
    let inner = text.strip_prefix('{')?.strip_suffix('}')?;
    if !inner.starts_with('"') {
        return None;
    }
    let shown: Vec<String> = quoted_items(inner)?.iter().map(|i| array_item(i)).collect();
    Some(format!("{{{}}}", shown.join(",")))
}

/// The items of `"a","b"` (the inside of a quoted array literal), unescaped; `None` when it is not that shape.
fn quoted_items(inner: &str) -> Option<Vec<String>> {
    let mut items = Vec::new();
    let mut chars = inner.chars().peekable();
    while chars.peek().is_some() {
        if chars.next()? != '"' {
            return None;
        }
        let mut item = String::new();
        loop {
            match chars.next()? {
                '\\' => item.push(chars.next()?),
                '"' => break,
                c => item.push(c),
            }
        }
        items.push(item);
        match chars.next() {
            None => break,
            Some(',') => {}
            Some(_) => return None,
        }
    }
    Some(items)
}

/// An array item as PostgreSQL writes it back: bare when it needs no quoting.
fn array_item(item: &str) -> String {
    let plain = !item.is_empty()
        && !item.eq_ignore_ascii_case("null")
        && !item.contains(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}' | '"' | '\\'));
    if plain {
        item.to_owned()
    } else {
        format!("\"{}\"", item.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// The binds of `sql` with the columns they belong to, those with hidden values as `[FILTERED]`.
fn binds_text(
    sql: &str,
    binds: &[Value],
    dialect: Dialect,
    hide: impl Fn(Option<&str>) -> bool,
) -> String {
    if binds.is_empty() {
        return String::new();
    }
    let names = known_names(sql);
    let mut out = String::with_capacity(binds.len().saturating_mul(BIND_LENGTH));
    out.push('[');
    for (i, value) in binds.iter().enumerate() {
        let name = names.get(i);
        let column = name.and_then(|name| name.column.as_deref());
        let separator = if i == 0 { "" } else { ", " };
        let _ = match column {
            Some(column) => write!(out, "{separator}[{column:?}, "),
            None => write!(out, "{separator}[nil, "),
        };
        if !matches!(value, Value::Null) && (name.is_some_and(|name| name.hidden) || hide(column)) {
            let _ = write!(out, "{MASK:?}]");
        } else {
            let _ = write!(out, "{}]", Shown(value, dialect));
        }
    }
    out.push(']');
    out
}

/// A statement as the `Debug` of a type that holds one shows it: as the log does, without the values
/// of hidden columns.
pub(crate) struct Sent<'a>(pub &'a str, pub &'a [Value], pub Dialect);

impl fmt::Debug for Sent<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(sql, binds, dialect) = *self;
        write!(
            f,
            "{:?}",
            crate::driver::literals::loggable(sql, Some(dialect))
        )?;
        if !binds.is_empty() {
            write!(f, " {}", binds_text(sql, binds, dialect, |_| false))?;
        }
        Ok(())
    }
}

/// [`Sent`] of a statement whose database is not known yet.
pub(crate) struct Unsent<'a>(pub &'a str, pub &'a [crate::types::Bind]);

impl fmt::Debug for Unsent<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Each keeps its place, one without a plain value included.
        let binds: Vec<Value> = (self.1.iter())
            .map(|bind| {
                bind.to_value()
                    .unwrap_or_else(|| Value::Text("..".to_owned()))
            })
            .collect();
        Sent(self.0, &binds, Dialect::Postgres).fmt(f)
    }
}

impl fmt::Debug for StatementEvent<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatementEvent")
            .field("name", &self.name())
            .field("statement", &Sent(self.sql(), self.binds(), self.dialect()))
            .field("dialect", &self.dialect())
            .field("elapsed", &self.elapsed())
            .field("cached", &self.cached())
            .field("error", &self.error())
            .finish_non_exhaustive()
    }
}

impl StatementEvent<'_> {
    /// The binds as Rails' `payload[:type_casted_binds]`, one per placeholder, as JSON: each as
    /// the log shows it (dates and times as strings, a boolean `1`/`0` on SQLite), NULL `null`.
    #[must_use]
    pub fn type_casted_binds(&self) -> Vec<serde_json::Value> {
        let cast = |value: &Value| match Shown(value, self.dialect()).to_string() {
            shown if shown == "nil" => serde_json::Value::Null,
            shown => serde_json::from_str(&shown).unwrap_or(serde_json::Value::String(shown)),
        };
        self.binds().iter().map(cast).collect()
    }

    /// The column each bind belongs to, in bind order (`None` where the SQL does not say).
    #[must_use]
    pub fn bind_names(&self) -> Vec<Option<String>> {
        known_names(self.sql())
            .iter()
            .map(|name| name.column.as_deref().map(str::to_owned))
            .collect()
    }

    /// The binds as Rails logs them: `[["id", 1], ["title", "x"]]`; binary values show
    /// their size, never their bytes. Empty when the statement has no binds.
    #[must_use]
    pub fn loggable_binds(&self) -> String {
        self.loggable_binds_hiding(|_| false)
    }

    /// [`loggable_binds`](Self::loggable_binds), also showing `[FILTERED]` for each bind
    /// `hide` answers `true` for; `None` is a bind whose column the SQL does not say.
    #[must_use]
    pub fn loggable_binds_hiding(&self, hide: impl Fn(Option<&str>) -> bool) -> String {
        binds_text(self.sql(), self.binds(), self.dialect(), hide)
    }

    /// Rails' log line: `Book Load (0.3ms)  SELECT ...  [["id", 1]]`, `CACHE ` first for
    /// a statement the query cache answered. `None` for schema and explain statements,
    /// which Rails ignores.
    #[must_use]
    pub fn log_line(&self) -> Option<String> {
        if matches!(
            self.kind(),
            Some(StatementKind::Schema | StatementKind::Explain)
        ) {
            return None;
        }
        let ms = self.elapsed().as_secs_f64() * 1000.0;
        let mut line = String::new();
        if self.cached() {
            line.push_str("CACHE ");
        }
        if let Some(name) = self.name() {
            line.push_str(&name);
            line.push(' ');
        }
        let _ = write!(line, "({ms:.1}ms)  {}", self.loggable_sql());
        let binds = self.loggable_binds();
        if !binds.is_empty() {
            line.push_str("  ");
            line.push_str(&binds);
        }
        Some(line)
    }
}

/// One statement as Rails' `LogSubscriber#sql` receives it (`Event.new(duration, sql:, name:, async:,
/// lock_wait:, cached:)`).
#[derive(Clone, Debug, Default)]
pub struct SqlLogEntry<'a> {
    /// `event.duration`, in milliseconds.
    pub duration_ms: f64,
    /// `payload[:sql]`.
    pub sql: &'a str,
    /// `payload[:name]` (`Book Load`, `SQL`); `None` (or blank) for none.
    pub name: Option<&'a str>,
    /// `payload[:cached]`.
    pub cached: bool,
    /// `payload[:async]` with `payload[:lock_wait]` in milliseconds: the statement ran on the
    /// background executor and the caller waited this long.
    pub async_lock_wait_ms: Option<f64>,
    /// The bound values as Rails logs them (`[["id", 1]]`), without the leading spaces.
    pub binds: &'a str,
}

const CLEAR: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const WHITE: &str = "\x1b[37m";

/// `color(text, color, bold: true)`.
fn colored(text: &str, color: &str) -> String {
    format!("{BOLD}{color}{text}{CLEAR}")
}

/// `LogSubscriber#sql_color`: the colour of a statement by its first word.
fn sql_color(sql: &str) -> &'static str {
    let trimmed = sql.trim_start();
    let word_end = trimmed
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(trimmed.len());
    let word = &trimmed[..word_end];
    let rest_ok = trimmed[word_end..]
        .chars()
        .next()
        .is_none_or(char::is_whitespace);
    let by_word = if word.is_empty() || !rest_ok {
        None
    } else {
        match word.to_ascii_lowercase().as_str() {
            "rollback" | "delete" => Some(RED),
            "lock" => Some(WHITE),
            "select" if sql.to_ascii_lowercase().contains("for update") => Some(WHITE),
            "select" => Some(BLUE),
            "insert" => Some(GREEN),
            "update" => Some(YELLOW),
            _ => None,
        }
    };
    by_word.unwrap_or_else(|| {
        if sql.trim_end().to_ascii_lowercase().ends_with("transaction") {
            CYAN
        } else {
            MAGENTA
        }
    })
}

/// Rails' debug line for a statement: `  Book Load (0.3ms)  SELECT ...  [["id", 1]]`, with
/// `ASYNC` and `CACHE` prefixes, and (when `colorize` is set) the name in bold cyan, or bold
/// magenta for `SQL` and no name, and the statement in the colour of its verb.
#[must_use]
pub fn format_sql_log(entry: &SqlLogEntry<'_>, colorize: bool) -> String {
    let name = entry.name.unwrap_or("");
    let mut label = match entry.async_lock_wait_ms {
        Some(wait) => format!(
            "ASYNC {name} ({wait:.1}ms) (db time {:.1}ms)",
            entry.duration_ms
        ),
        None => format!("{name} ({:.1}ms)", entry.duration_ms),
    };
    if entry.cached {
        label = format!("CACHE {label}");
    }
    let mut sql = entry.sql.to_owned();
    if colorize {
        label = colored(
            &label,
            if name.trim().is_empty() || name == "SQL" {
                MAGENTA
            } else {
                CYAN
            },
        );
        sql = colored(&sql, sql_color(entry.sql));
    }
    let binds = if entry.binds.is_empty() {
        String::new()
    } else {
        format!("  {}", entry.binds)
    };
    format!("  {label}  {sql}{binds}")
}

static VERBOSE_QUERY_LOGS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// `ActiveRecord.verbose_query_logs = value`: follow each statement's line with the caller's
/// source location (`  ↳ file:line`). Off by default.
pub fn set_verbose_query_logs(value: bool) {
    VERBOSE_QUERY_LOGS.store(value, std::sync::atomic::Ordering::Relaxed);
}

/// `ActiveRecord.verbose_query_logs`.
#[must_use]
pub fn verbose_query_logs() -> bool {
    VERBOSE_QUERY_LOGS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The lines Rails writes for a statement: the line itself, and, when verbose query logs are on,
/// the `↳` line with `source` (`query_source_location`); no source (`None`) writes no second line.
#[must_use]
pub fn sql_log_lines(entry: &SqlLogEntry<'_>, colorize: bool, source: Option<&str>) -> Vec<String> {
    let mut lines = vec![format_sql_log(entry, colorize)];
    if verbose_query_logs()
        && let Some(source) = source
    {
        lines.push(format!("  \u{21b3} {source}"));
    }
    lines
}

/// [`sql_log_lines`] with the source of the caller of this function.
#[must_use]
#[track_caller]
pub fn sql_log_lines_here(entry: &SqlLogEntry<'_>, colorize: bool) -> Vec<String> {
    let at = std::panic::Location::caller();
    sql_log_lines(
        entry,
        colorize,
        Some(&format!("{}:{}", at.file(), at.line())),
    )
}

/// `ActiveRecord::Base.benchmark(message, level:) { .. }`: run `body`, then write
/// `message (12.3ms)` to the SQL log at `level` (so a log set above that level never shows it).
/// Returns what `body` returned. The block is never silenced (Rails' `silence: false`).
pub async fn benchmark<T>(
    message: &str,
    level: tracing::Level,
    body: impl std::future::Future<Output = T>,
) -> T {
    let started = std::time::Instant::now();
    let out = body.await;
    let line = format!(
        "{message} ({:.1}ms)",
        started.elapsed().as_secs_f64() * 1000.0
    );
    match level {
        tracing::Level::ERROR => tracing::error!(target: "loco_orm::sql", "{line}"),
        tracing::Level::WARN => tracing::warn!(target: "loco_orm::sql", "{line}"),
        tracing::Level::INFO => tracing::info!(target: "loco_orm::sql", "{line}"),
        tracing::Level::DEBUG => tracing::debug!(target: "loco_orm::sql", "{line}"),
        tracing::Level::TRACE => tracing::trace!(target: "loco_orm::sql", "{line}"),
    }
    out
}

/// The hook behind `Db::log_statements`: one `tracing` debug event per statement.
pub fn log_event(event: &StatementEvent<'_>) {
    if !tracing::enabled!(target: LOG_TARGET, tracing::Level::DEBUG) {
        return;
    }
    if let Some(line) = event.log_line() {
        tracing::debug!(target: "loco_orm::sql", "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_values_show_their_size_only() {
        assert_eq!(
            Shown(&Value::Bytes(vec![0; 16]), Dialect::Sqlite).to_string(),
            "\"<16 bytes of binary data>\""
        );
        assert_eq!(Shown(&Value::Null, Dialect::Sqlite).to_string(), "nil");
        assert_eq!(
            Shown(&Value::Text("x".into()), Dialect::Sqlite).to_string(),
            "\"x\""
        );
    }
}
