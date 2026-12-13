//! The SQL log line (Rails `ActiveRecord::LogSubscriber`, D398): one `tracing` event per
//! statement, `Book Load (0.3ms)  SELECT ... [["id", 1]]`, binary binds shown by size.

use super::instrument::StatementEvent;
use crate::ast::StatementKind;
use crate::error::Dialect;
use crate::types::Value;
use std::fmt::Write as _;

/// The tracing target of the SQL log; enable it with `loco_orm::sql=debug`.
pub const LOG_TARGET: &str = "loco_orm::sql";

/// What a filtered value shows as (Rails `[FILTERED]`).
pub const MASK: &str = "[FILTERED]";

type BindMask = std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>;

static BIND_MASK: std::sync::RwLock<Option<BindMask>> = std::sync::RwLock::new(None);

/// Install (or clear) the predicate saying which bind names the log hides: `filter` sets it
/// from the process-wide default filters (D1010), so the log needs no upward import.
pub(crate) fn set_bind_mask(mask: Option<BindMask>) {
    *BIND_MASK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = mask;
}

fn masks_bind(name: &str) -> bool {
    BIND_MASK
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|m| m(name))
}

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(String),
    Word(String),
    Placeholder,
    Open,
    Close,
    Comma,
    Other,
}

/// A quoted name starting at `i` (the quote is `chars[i]`): the identifier and where the scan goes on.
fn quoted_ident(chars: &[char], i: usize) -> (Tok, usize) {
    let quote = chars[i];
    let mut j = i + 1;
    let mut name = String::new();
    while j < chars.len() && chars[j] != quote {
        name.push(chars[j]);
        j += 1;
    }
    (Tok::Ident(name), j + 1)
}

/// A string literal starting at `i`: where the scan goes on after its closing quote.
fn skip_string(chars: &[char], i: usize) -> usize {
    let mut j = i + 1;
    while j < chars.len() && chars[j] != '\'' {
        j += 1;
    }
    j + 1
}

/// A numbered placeholder (`$1`) starting at `i`: where the scan goes on after its digits.
fn skip_numbered(chars: &[char], i: usize) -> usize {
    let mut j = i + 1;
    while chars.get(j).is_some_and(char::is_ascii_digit) {
        j += 1;
    }
    j
}

/// A word starting at `i`, upper-cased, and where the scan goes on.
fn word(chars: &[char], i: usize) -> (Tok, usize) {
    let mut j = i;
    let mut w = String::new();
    while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
        w.push(chars[j]);
        j += 1;
    }
    (Tok::Word(w.to_ascii_uppercase()), j)
}

fn tokenize(sql: &str) -> Vec<Tok> {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let (tok, next) = match c {
            '"' | '`' => quoted_ident(&chars, i),
            '\'' => (Tok::Other, skip_string(&chars, i)),
            '?' => (Tok::Placeholder, i + 1),
            '$' if chars.get(i + 1).is_some_and(char::is_ascii_digit) => {
                (Tok::Placeholder, skip_numbered(&chars, i))
            }
            '(' => (Tok::Open, i + 1),
            ')' => (Tok::Close, i + 1),
            ',' => (Tok::Comma, i + 1),
            c if c.is_alphanumeric() || c == '_' => word(&chars, i),
            _ => (Tok::Other, i + 1),
        };
        out.push(tok);
        i = next;
    }
    out
}

/// The column each bind belongs to, in bind order: `"col" = ?`, `"col" IN (?, ?)`,
/// `INSERT (cols) VALUES (?, ?)`, `LIMIT ?`; `None` where the SQL does not say.
pub(crate) fn bind_names(sql: &str) -> Vec<Option<String>> {
    let toks = tokenize(sql);
    let (values_at, insert_cols) = insert_columns(&toks);
    let mut names = Vec::new();
    let mut in_values = 0usize;
    for (i, t) in toks.iter().enumerate() {
        if *t != Tok::Placeholder {
            continue;
        }
        if values_at.is_some_and(|v| i > v) && !insert_cols.is_empty() {
            names.push(Some(insert_cols[in_values % insert_cols.len()].clone()));
            in_values += 1;
            continue;
        }
        names.push(column_before(&toks[..i]));
    }
    names
}

/// For an `INSERT`: where `VALUES` is, and the column names listed before it.
fn insert_columns(toks: &[Tok]) -> (Option<usize>, Vec<String>) {
    let mut insert_cols: Vec<String> = Vec::new();
    if !matches!(toks.first(), Some(Tok::Word(w)) if w == "INSERT") {
        return (None, insert_cols);
    }
    let values_at = toks
        .iter()
        .position(|t| matches!(t, Tok::Word(w) if w == "VALUES"));
    if let Some(v) = values_at {
        let mut in_list = false;
        for t in &toks[..v] {
            match t {
                Tok::Open => in_list = true,
                Tok::Close => in_list = false,
                Tok::Ident(n) if in_list => insert_cols.push(n.clone()),
                _ => {}
            }
        }
    }
    (values_at, insert_cols)
}

/// Words that sit before a placeholder without naming its column.
const NOT_A_COLUMN: [&str; 23] = [
    "WHERE", "AND", "OR", "ON", "SET", "SELECT", "FROM", "WHEN", "THEN", "ELSE", "NOT", "IN",
    "BETWEEN", "LIKE", "ILIKE", "LIMIT", "OFFSET", "VALUES", "AS", "CAST", "IS", "NULL", "HAVING",
];

/// The column a placeholder belongs to, from the tokens before it: the nearest quoted name, `LIMIT` / `OFFSET`, or a
/// bare column of raw SQL (`id = ?`).
fn column_before(before: &[Tok]) -> Option<String> {
    let mut crossed_operator = false;
    for back in before.iter().rev() {
        match back {
            Tok::Ident(n) => return Some(n.clone()),
            // Raw SQL writes a bare column: `id = ?`. A word in front of an operator and the
            // placeholder is that column, unless it is a keyword.
            Tok::Word(w) if crossed_operator && !NOT_A_COLUMN.contains(&w.as_str()) => {
                return Some(w.to_ascii_lowercase());
            }
            Tok::Word(w) if w == "LIMIT" || w == "OFFSET" => return Some(w.clone()),
            Tok::Word(w)
                if ["IN", "NOT", "AND", "BETWEEN", "LIKE", "ILIKE"].contains(&w.as_str()) => {}
            Tok::Other => crossed_operator = true,
            Tok::Placeholder | Tok::Open | Tok::Comma => {}
            _ => break,
        }
    }
    None
}

/// A bind as Rails' log shows it (`type_casted_binds`): text, dates and times as quoted strings
/// (`"2026-03-02"`, `"2026-03-01 12:00:00"`, a fraction only when it is not zero), a decimal without
/// trailing zeros (`1.5`), a boolean as `1`/`0` on SQLite and `true`/`false` on PostgreSQL.
fn show(value: &Value, dialect: Dialect) -> String {
    match value {
        Value::Null => "nil".into(),
        Value::Bytes(bytes) => format!("\"<{} bytes of binary data>\"", bytes.len()),
        Value::Text(text) => show_text(text, dialect),
        Value::Bool(b) => match dialect {
            Dialect::Sqlite => i32::from(*b).to_string(),
            _ => b.to_string(),
        },
        Value::I16(_) | Value::I32(_) | Value::I64(_) | Value::F32(_) | Value::F64(_) => {
            show_number(value)
        }
        Value::Date(_)
        | Value::Timestamp(_)
        | Value::NaiveDateTime(_)
        | Value::Time(_)
        | Value::Uuid(_) => show_quoted(value),
        Value::Decimal(d) => show_decimal(d, dialect),
        Value::Numeric(text) => text.clone(),
        Value::Json(j) => format!("{:?}", j.to_string()),
        Value::Array(items) => show_array(items, dialect),
    }
}

/// A number as its digits.
fn show_number(value: &Value) -> String {
    match value {
        Value::I16(n) => n.to_string(),
        Value::I32(n) => n.to_string(),
        Value::I64(n) => n.to_string(),
        Value::F32(n) => n.to_string(),
        Value::F64(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A date, time or uuid as the quoted string Rails logs.
fn show_quoted(value: &Value) -> String {
    match value {
        Value::Date(d) => format!("\"{d}\""),
        Value::Timestamp(t) => format!("\"{}\"", rails_time(&t.naive_utc())),
        Value::NaiveDateTime(t) => format!("\"{}\"", rails_time(t)),
        Value::Time(t) => format!("\"{}\"", t.format("%H:%M:%S")),
        Value::Uuid(u) => format!("\"{u}\""),
        _ => String::new(),
    }
}

/// A text bind: quoted, and on PostgreSQL an array literal shown as the array it spells.
fn show_text(text: &str, dialect: Dialect) -> String {
    match array_text(text).filter(|_| dialect == Dialect::Postgres) {
        Some(shown) => format!("{shown:?}"),
        None => format!("{text:?}"),
    }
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
fn show_array(items: &[Value], dialect: Dialect) -> String {
    let inner: Vec<String> = items
        .iter()
        .map(|v| match v {
            Value::Text(t) if t.contains([' ', ',', '"', '{', '}']) => format!("{t:?}"),
            Value::Text(t) => t.clone(),
            other => show(other, dialect),
        })
        .collect();
    format!("\"{{{}}}\"", inner.join(","))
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

/// `2026-03-01 12:00:00`, with `.ffffff` when the microseconds are not zero (Rails `quoted_date`).
fn rails_time(t: &chrono::NaiveDateTime) -> String {
    let micros = t.and_utc().timestamp_subsec_micros();
    if micros == 0 {
        t.format("%Y-%m-%d %H:%M:%S").to_string()
    } else {
        format!("{}.{micros:06}", t.format("%Y-%m-%d %H:%M:%S"))
    }
}

impl StatementEvent<'_> {
    /// The binds as Rails' `payload[:type_casted_binds]`: what the driver is given, one per
    /// placeholder, as JSON (dates and times as strings, a boolean `1`/`0` on SQLite, a decimal a
    /// string, binary as its size in the log and a hex string here).
    #[must_use]
    pub fn type_casted_binds(&self) -> Vec<serde_json::Value> {
        let dialect = self.dialect();
        self.binds()
            .iter()
            .map(|value| type_casted(value, dialect))
            .collect()
    }

    /// The column each bind belongs to, in bind order (`None` where the SQL does not say).
    #[must_use]
    pub fn bind_names(&self) -> Vec<Option<String>> {
        bind_names(self.sql())
    }

    /// The binds as Rails logs them: `[["id", 1], ["title", "x"]]`; binary values show
    /// their size, never their bytes. Empty when the statement has no binds.
    #[must_use]
    pub fn loggable_binds(&self) -> String {
        if self.binds().is_empty() {
            return String::new();
        }
        let names = self.bind_names();
        let pairs: Vec<String> = self
            .binds()
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let name = names
                    .get(i)
                    .cloned()
                    .flatten()
                    .map_or_else(|| "nil".to_string(), |n| format!("{n:?}"));
                let shown = match names.get(i).and_then(Option::as_deref) {
                    Some(column) if !matches!(value, Value::Null) && masks_bind(column) => {
                        format!("{:?}", MASK)
                    }
                    _ => show(value, self.dialect()),
                };
                format!("[{name}, {shown}]")
            })
            .collect();
        format!("[{}]", pairs.join(", "))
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
        let _ = write!(line, "({ms:.1}ms)  {}", self.sql());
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
pub(crate) fn log_event(event: &StatementEvent<'_>) {
    if !tracing::enabled!(target: LOG_TARGET, tracing::Level::DEBUG) {
        return;
    }
    if let Some(line) = event.log_line() {
        tracing::debug!(target: "loco_orm::sql", "{line}");
    }
}

/// A number as the JSON number it is.
fn cast_number(value: &Value) -> serde_json::Value {
    match value {
        Value::I16(n) => serde_json::json!(n),
        Value::I32(n) => serde_json::json!(n),
        Value::I64(n) => serde_json::json!(n),
        Value::F32(n) => serde_json::json!(n),
        Value::F64(n) => serde_json::json!(n),
        _ => serde_json::Value::Null,
    }
}

/// A date, time or uuid as the string Rails sends.
fn cast_text(value: &Value) -> serde_json::Value {
    match value {
        Value::Date(d) => serde_json::json!(d.to_string()),
        Value::Timestamp(t) => serde_json::json!(rails_time(&t.naive_utc())),
        Value::NaiveDateTime(t) => serde_json::json!(rails_time(t)),
        Value::Time(t) => serde_json::json!(t.format("%H:%M:%S").to_string()),
        Value::Uuid(u) => serde_json::json!(u.to_string()),
        _ => serde_json::Value::Null,
    }
}

/// One bind as the JSON `type_casted_binds` holds: the value Rails would have sent.
fn type_casted(value: &Value, dialect: Dialect) -> serde_json::Value {
    match value {
        Value::Null => serde_json::Value::Null,
        Value::Bool(b) => match dialect {
            Dialect::Sqlite => serde_json::json!(i32::from(*b)),
            _ => serde_json::json!(b),
        },
        Value::I16(_) | Value::I32(_) | Value::I64(_) | Value::F32(_) | Value::F64(_) => {
            cast_number(value)
        }
        Value::Text(t) => serde_json::json!(t),
        Value::Bytes(b) => serde_json::json!(hex(b)),
        Value::Date(_)
        | Value::Timestamp(_)
        | Value::NaiveDateTime(_)
        | Value::Time(_)
        | Value::Uuid(_) => cast_text(value),
        // SQLite has no decimal: Rails casts a BigDecimal to a float there.
        Value::Decimal(d) if dialect == Dialect::Sqlite => {
            serde_json::json!(d.to_string().parse::<f64>().unwrap_or(0.0))
        }
        Value::Decimal(d) => {
            let mut text = d.normalize().to_string();
            if !text.contains('.') {
                text.push_str(".0");
            }
            serde_json::json!(text)
        }
        Value::Numeric(t) => serde_json::json!(t),
        Value::Json(j) => serde_json::json!(j.to_string()),
        Value::Array(_) => serde_json::json!(show(value, dialect)),
    }
}

/// The bytes as lowercase hex.
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(sql: &str) -> Vec<String> {
        bind_names(sql)
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect()
    }

    #[test]
    fn where_and_limit_binds_are_named() {
        let sql = r#"SELECT "books".* FROM "books" WHERE "books"."id" = ? AND "books"."status" = ? LIMIT ?"#;
        assert_eq!(names(sql), ["id", "status", "LIMIT"]);
    }

    #[test]
    fn a_bare_column_of_raw_sql_names_its_bind() {
        assert_eq!(names("select * from topics where id = ?"), ["id"]);
        assert_eq!(
            names("select * from users where auth_token = ? and age > ?"),
            ["auth_token", "age"]
        );
        assert_eq!(names("select cast(? as text)"), [""]);
    }

    #[test]
    fn in_list_binds_share_the_column() {
        let sql = r#"SELECT "developers".* FROM "developers" WHERE "developers"."id" IN (?, ?, ?)"#;
        assert_eq!(names(sql), vec!["id", "id", "id"]);
    }

    #[test]
    fn insert_binds_follow_the_column_list() {
        let sql = r#"INSERT INTO "binaries" ("data", "name") VALUES (?, ?)"#;
        assert_eq!(names(sql), vec!["data", "name"]);
    }

    #[test]
    fn binary_values_show_their_size_only() {
        assert_eq!(
            show(&Value::Bytes(vec![0; 16]), Dialect::Sqlite),
            "\"<16 bytes of binary data>\""
        );
        assert_eq!(show(&Value::Null, Dialect::Sqlite), "nil");
        assert_eq!(show(&Value::Text("x".into()), Dialect::Sqlite), "\"x\"");
    }
}
