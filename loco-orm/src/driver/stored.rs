//! Values a statement is about to store. One the database could not give back is refused before
//! the statement is sent, so a write that fails leaves nothing behind; and a value the server
//! refuses is reported with the column it was meant for.

use chrono::{Datelike as _, Timelike as _};

use super::bind_names::hide_value;
#[cfg(feature = "postgres")]
use super::bind_names::hide_values;
use super::sqlite_decimal;
use crate::ast::Statement;
use crate::error::{hides_values_of, Dialect, Error, Result, Violation, MASK};
use crate::types::Bind;

/// Refuse `statement` when it stores a value that would not read back. A value that is only
/// compared (`WHERE price < ..`) is left alone. The walk over the binds is all a good statement
/// pays; the SQL text is read only once a bind is in doubt.
pub(super) fn check(statement: &Statement, dialect: Dialect) -> Result<()> {
    for (index, bind) in statement.binds.iter().enumerate() {
        let Some(refusal) = refusal(bind, dialect) else {
            continue;
        };
        let target = Target::of(&statement.sql);
        let Some(column) = target.column(index) else {
            continue;
        };
        return Err(hide_value(
            refusal.of_column(column, &target.table),
            column,
            bind,
        ));
    }
    Ok(())
}

/// [`check`] for one value, for a renderer that knows its column but not its table.
pub fn storable(bind: &Bind, column: &str, dialect: Dialect) -> Result<()> {
    match refusal(bind, dialect) {
        Some(refusal) => Err(hide_value(refusal.of_column(column, ""), column, bind)),
        None => Ok(()),
    }
}

/// Why a value cannot be stored.
#[derive(Debug)]
enum Refusal {
    /// `SQLite` has no NaN: it would store NULL.
    NotANumber,
    /// Past the range its column declares.
    OutOfRange(String),
    /// Everything else, in words.
    Value(String),
}

impl Refusal {
    fn of_column(self, column: &str, table: &str) -> Error {
        // These messages quote the value.
        let shown = |message: String, hidden: &str| {
            if hides_values_of(column) && !message.contains(crate::encryption::NO_KEYS) {
                format!("{MASK} {hidden}")
            } else {
                message
            }
        };
        match self {
            Self::NotANumber => Error::NotNullViolation(Box::new(Violation {
                table: Some(table.to_owned()),
                column: Some(column.to_owned()),
                message: format!("SQLite would store NaN as NULL in {table}.{column}"),
                ..Violation::default()
            })),
            Self::OutOfRange(message) => Error::ValueOutOfRange {
                column: Some(column.to_owned()),
                message: shown(message, "is out of range"),
            },
            Self::Value(message) => Error::UnstorableValue {
                column: Some(column.to_owned()),
                message: shown(message, "cannot be stored unchanged"),
            },
        }
    }
}

/// Why `bind` would not read back equal on `dialect`, if so.
#[inline]
fn refusal(bind: &Bind, dialect: Dialect) -> Option<Refusal> {
    // Nearly every value is of a kind with nothing to refuse: settled without a call.
    match bind {
        Bind::Null(_)
        | Bind::Bool(_)
        | Bind::I16(_)
        | Bind::I32(_)
        | Bind::I64(_)
        | Bind::Text(_)
        | Bind::Bytes(_)
        | Bind::Uuid(_) => None,
        Bind::Date(v) if four_digits(v.year()) => None,
        Bind::Timestamp(v)
            if v.timestamp_subsec_nanos() < 1_000_000_000 && four_digits(v.year()) =>
        {
            None
        }
        _ => refused(bind, dialect),
    }
}

/// The years a date of SQLite can have: it is a text, and those of other years sort wrongly.
fn four_digits(year: i32) -> bool {
    (0..=9999).contains(&year)
}

/// [`refusal`] of the kinds that have one.
fn refused(bind: &Bind, dialect: Dialect) -> Option<Refusal> {
    let sqlite = dialect == Dialect::Sqlite;
    let message = match bind {
        Bind::F64(v) if sqlite && v.is_nan() => return Some(Refusal::NotANumber),
        Bind::F32(v) if sqlite && v.is_nan() => return Some(Refusal::NotANumber),
        Bind::Decimal(v) if sqlite && !sqlite_decimal::is_exact(v) => {
            format!("SQLite cannot store {v} exactly: a decimal column keeps 15 to 16 digits")
        }
        Bind::Numeric(v) if sqlite && !sqlite_decimal::is_exact_text(v) => {
            format!("SQLite cannot store {v} exactly: a decimal column keeps 15 to 16 digits")
        }
        Bind::Time(v) if !sqlite && v.nanosecond() >= 1_000_000_000 => leap(v),
        Bind::Timestamp(v) if !sqlite && v.nanosecond() >= 1_000_000_000 => leap(v),
        Bind::NaiveDateTime(v) if !sqlite && v.nanosecond() >= 1_000_000_000 => leap(v),
        Bind::Date(v) if sqlite && !four_digits(v.year()) => far(v),
        Bind::Timestamp(v) if sqlite && !four_digits(v.year()) => far(v),
        Bind::NaiveDateTime(v) if sqlite && !four_digits(v.year()) => far(v),
        // A JSON column of SQLite has numeric affinity: a document that is only a number is kept as
        // a number, and past 64 bits as a rounded one.
        Bind::Json(serde_json::Value::Number(v))
            if sqlite && !v.is_f64() && v.as_i64().is_none() =>
        {
            format!("SQLite cannot store the JSON number {v} exactly")
        }
        Bind::Json(v) => crate::json_document::too_deep(v)?,
        Bind::Held(held) if held.out_of_range() => {
            return Some(Refusal::OutOfRange(held.message().to_owned()))
        }
        // The server names no column for a value inside an array's text.
        Bind::Array(_, items) if !sqlite && items.iter().any(holds_nul) => NUL.to_owned(),
        Bind::Array(_, items) => return items.iter().find_map(|item| refusal(item, dialect)),
        other => return unencodable(other).map(|m| Refusal::Value(m.to_owned())),
    };
    Some(Refusal::Value(message))
}

fn far(v: &dyn std::fmt::Display) -> String {
    format!("SQLite cannot compare {v}: it keeps a date as text, with a year of 0000 to 9999")
}

fn leap(v: &dyn std::fmt::Display) -> String {
    format!("PostgreSQL has no leap second: it would store {v} as the next second")
}

/// The reason a bind that never became a database value carries.
pub fn unencodable(bind: &Bind) -> Option<&str> {
    match bind {
        Bind::Unencodable(message) => Some(message),
        Bind::Held(held) => Some(held.message()),
        Bind::Array(_, items) => items.iter().find_map(unencodable),
        _ => None,
    }
}

/// What the server said about a statement it refused, kept to name the column at fault.
#[cfg(feature = "postgres")]
#[derive(Debug, Default)]
pub(super) struct Rejected {
    code: String,
    message: String,
    detail: String,
    context: String,
}

#[cfg(feature = "postgres")]
impl Rejected {
    /// [`super::translate_for`], remembering a refused value.
    pub(super) fn note(&mut self, error: sqlx::Error, read: bool) -> Error {
        if let Some(db) = error
            .as_database_error()
            .and_then(|e| e.try_downcast_ref::<sqlx::postgres::PgDatabaseError>())
            && matches!(db.code(), "22001" | "22003" | "22008" | "22021" | "22P05")
        {
            *self = Self {
                code: db.code().to_owned(),
                message: db.message().to_owned(),
                detail: db.detail().unwrap_or_default().to_owned(),
                context: db.r#where().unwrap_or_default().to_owned(),
            };
        }
        super::translate_for(error, Dialect::Postgres, read)
    }

    /// `error` with the column the refused value was for, when the statement or the table tells.
    /// Boxed: it may open a connection, which would grow the future of every statement.
    pub(super) fn named<'a>(
        self,
        error: Error,
        statement: &'a Statement,
        cfg: &'a super::PgOpts,
    ) -> std::pin::Pin<Box<dyn Future<Output = Error> + Send + 'a>> {
        Box::pin(async move {
            let error = self.look_up(error, statement, cfg).await;
            super::bind_names::hide_values(error, &statement.sql, &statement.binds)
        })
    }

    async fn look_up(self, error: Error, statement: &Statement, cfg: &super::PgOpts) -> Error {
        if self.code.is_empty() {
            return error;
        }
        let mut columns = self.columns(statement, cfg).await;
        let mut message = self.message;
        // The server does not say which of several it means: all that can be meant are named.
        let column = if let [_] = columns.as_slice() {
            columns.pop()
        } else {
            if !columns.is_empty() {
                message = format!("{message} (one of `{}`)", columns.join("`, `"));
            }
            None
        };
        let error = match self.code.as_str() {
            "22001" => Error::ValueTooLong { column, message },
            "22003" | "22008" => Error::ValueOutOfRange { column, message },
            _ if column.is_some() => Error::UnstorableValue {
                column,
                message: NUL.to_owned(),
            },
            _ => error,
        };
        hide_values(error, &statement.sql, &statement.binds)
    }

    /// The columns the refused value can be for.
    async fn columns(&self, statement: &Statement, cfg: &super::PgOpts) -> Vec<String> {
        // `COPY t, line 1, column name: "abcdef"`: the server names it itself.
        if let Some((_, rest)) = self
            .context
            .strip_prefix("COPY ")
            .and_then(|c| c.split_once(", column "))
        {
            let name = rest.split_once(": ").map_or(rest, |(name, _)| name);
            return vec![name.to_owned()];
        }
        let target = Target::of(&statement.sql);
        let mut found: Vec<&str> = Vec::new();
        for (at, bind) in statement.binds.iter().enumerate() {
            if let Some(column) = target.column(at)
                && !found.contains(&column)
                && self.refuses(bind)
            {
                found.push(column);
            }
        }
        if found.len() > 1
            && let Some(kind) = self.column_type()
        {
            let look = columns_of_type(&cfg.url, &target.table, &found, kind);
            let named = tokio::time::timeout(std::time::Duration::from_secs(2), look).await;
            if let Ok(Ok(mut named)) = named
                && !named.is_empty()
            {
                named.sort_by_key(|name| found.iter().position(|f| f == name));
                return named;
            }
        }
        found.into_iter().map(ToOwned::to_owned).collect()
    }

    /// Whether `bind` can be the value the server refused.
    fn refuses(&self, bind: &Bind) -> bool {
        if let Bind::Array(_, items) = bind {
            return items.iter().any(|item| self.refuses(item));
        }
        match self.code.as_str() {
            // Trailing blanks are cut before the length is checked.
            "22001" => match (bind, self.numbers(&self.message).first()) {
                (Bind::Text(v), Some(limit)) => {
                    v.trim_end_matches(' ').chars().count() as u64 > *limit
                }
                (Bind::Text(_), None) => true,
                _ => false,
            },
            "22003" => self.overflows(bind),
            "22008" => matches!(
                bind,
                Bind::Date(_) | Bind::Timestamp(_) | Bind::NaiveDateTime(_)
            ),
            _ => holds_nul(bind),
        }
    }

    fn overflows(&self, bind: &Bind) -> bool {
        if let [precision, scale, ..] = self.numbers(&self.detail)[..] {
            let (Ok(precision), Ok(scale)) = (i32::try_from(precision), i32::try_from(scale))
            else {
                return false;
            };
            // Near the limit the float is only an estimate: a value that rounds up to it counts.
            #[allow(clippy::cast_precision_loss, reason = "an estimate")]
            let size = match bind {
                Bind::Decimal(v) => v.to_string().parse().unwrap_or(f64::INFINITY),
                Bind::Numeric(v) => v.parse().unwrap_or(f64::INFINITY),
                Bind::F64(v) => *v,
                Bind::F32(v) => f64::from(*v),
                Bind::I16(v) => f64::from(*v),
                Bind::I32(v) => f64::from(*v),
                Bind::I64(v) => *v as f64,
                _ => return false,
            };
            let half = 10f64.powi(-scale) / 2.0;
            return size.abs() + half >= 10f64.powi(precision - scale) || size.is_infinite();
        }
        match (self.message.as_str(), bind) {
            ("smallint out of range", Bind::I32(v)) => i16::try_from(*v).is_err(),
            ("smallint out of range", Bind::I64(v)) => i16::try_from(*v).is_err(),
            ("integer out of range", Bind::I64(v)) => i32::try_from(*v).is_err(),
            (_, Bind::Decimal(_) | Bind::Numeric(_) | Bind::F64(_)) => true,
            _ => false,
        }
    }

    /// The type the refusal is about, as `format_type` writes it.
    fn column_type(&self) -> Option<String> {
        if let [precision, scale, ..] = self.numbers(&self.detail)[..] {
            return Some(format!("numeric({precision},{scale})"));
        }
        let (_, tail) = self
            .message
            .split_once(" for type ")
            .or_else(|| Some(("", self.message.strip_suffix(" out of range")?)))?;
        Some(tail.to_owned())
    }

    /// The whole numbers in `text`, in order.
    #[allow(clippy::unused_self, reason = "reads as a step of the refusal")]
    fn numbers(&self, text: &str) -> Vec<u64> {
        text.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    }
}

/// Which of `columns` of `table` have the type `kind`. The statement's own connection may sit in
/// a failed transaction, so this asks over one of its own.
#[cfg(feature = "postgres")]
async fn columns_of_type(
    url: &str,
    table: &str,
    columns: &[&str],
    kind: String,
) -> std::result::Result<Vec<String>, sqlx::Error> {
    use sqlx::Connection as _;
    let mut conn = sqlx::PgConnection::connect(url).await?;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT a.attname::text FROM pg_attribute a \
         JOIN pg_class c ON c.oid = a.attrelid \
         WHERE c.relname = $1 AND c.relkind IN ('r', 'p') AND a.attname = ANY($2) \
         AND format_type(a.atttypid, a.atttypmod) = $3",
    )
    .bind(table)
    .bind(columns)
    .bind(kind)
    .fetch_all(&mut conn)
    .await?;
    let _ = conn.close().await;
    Ok(names)
}

const NUL: &str = "PostgreSQL cannot store the NUL character in text";

/// Whether text in `bind` holds the NUL character, which PostgreSQL has no way to store.
fn holds_nul(bind: &Bind) -> bool {
    fn json(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(s) => s.contains('\0'),
            serde_json::Value::Array(items) => items.iter().any(json),
            serde_json::Value::Object(map) => {
                map.iter().any(|(key, v)| key.contains('\0') || json(v))
            }
            _ => false,
        }
    }
    match bind {
        Bind::Text(v) | Bind::Enum(_, v) => v.contains('\0'),
        Bind::Json(v) => json(v),
        _ => false,
    }
}

/// What a write statement writes to: its table, and the column each bind is stored in.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) table: String,
    /// By bind position; `None` for a bind that is only compared.
    columns: Vec<Option<String>>,
}

impl Target {
    pub(super) fn column(&self, bind: usize) -> Option<&str> {
        self.columns.get(bind)?.as_deref()
    }

    /// Read it from the statement's text: `INSERT INTO t (a, b) VALUES (..), (..)` or `SELECT ..`,
    /// with its `DO UPDATE SET`, and `UPDATE t SET a = .., b = ..`. Anything else stores nothing.
    pub(super) fn of(sql: &str) -> Self {
        let mut out = Self::default();
        let mut tokens = Tokens::new(sql);
        while let Some(token) = tokens.next() {
            match token {
                Token::Bind(at) => out.put(at, None),
                Token::Word(w) if w.eq_ignore_ascii_case("into") => out.insert(&mut tokens),
                Token::Word(w) if w.eq_ignore_ascii_case("update") => out.update(&mut tokens),
                _ => {}
            }
        }
        out
    }

    fn put(&mut self, at: usize, column: Option<&str>) {
        if self.columns.len() <= at {
            self.columns.resize(at + 1, None);
        }
        if let Some(column) = column {
            self.columns[at] = Some(column.to_owned());
        }
    }

    /// After `INSERT INTO`: the table, the columns, then the values up to the statement's tail.
    fn insert(&mut self, tokens: &mut Tokens<'_>) {
        let base = tokens.depth;
        while let Some(token) = tokens.next() {
            match token {
                Token::Name(n) => self.table = n,
                Token::Word(w) => n_or_as(&mut self.table, w),
                Token::Open => break,
                Token::Bind(_) | Token::Close | Token::Comma => return,
                Token::Equals | Token::Other => {}
            }
        }
        let mut columns = Vec::new();
        while tokens.depth > base {
            match tokens.next() {
                Some(Token::Name(n)) => columns.push(n),
                Some(Token::Word(w)) => columns.push(w.to_owned()),
                Some(_) => {}
                None => return,
            }
        }
        // `VALUES (a, b), (a, b)` counts inside its parentheses, `SELECT a, b` outside them.
        let mut items = None;
        let mut at = 0;
        while let Some(token) = tokens.next() {
            let depth = tokens.depth - base.min(tokens.depth);
            match token {
                Token::Word(w) if depth == 0 => {
                    if w.eq_ignore_ascii_case("values") {
                        items = Some(1);
                    } else if w.eq_ignore_ascii_case("select") {
                        items = Some(0);
                    } else if ["on", "returning", "from", "where"]
                        .iter()
                        .any(|k| w.eq_ignore_ascii_case(k))
                    {
                        return;
                    }
                }
                Token::Open if items == Some(1) && depth == 1 => at = 0,
                Token::Comma if items == Some(depth) => at += 1,
                Token::Bind(bind) => {
                    let column = items.and_then(|_| columns.get(at)).map(String::as_str);
                    self.put(bind, column);
                }
                _ => {}
            }
        }
    }

    /// After `UPDATE`: the table (none in `DO UPDATE SET`), then `column = value` pairs up to the
    /// `WHERE`.
    fn update(&mut self, tokens: &mut Tokens<'_>) {
        let base = tokens.depth;
        let mut named = false;
        loop {
            match tokens.next() {
                Some(Token::Word(w)) if w.eq_ignore_ascii_case("set") => break,
                Some(Token::Name(n)) if !named => {
                    self.table = n;
                    named = !tokens.dotted();
                }
                Some(Token::Word(w)) if !named => {
                    n_or_as(&mut self.table, w);
                    named = !tokens.dotted();
                }
                Some(Token::Name(_) | Token::Word(_) | Token::Other) => {}
                // `FOR UPDATE`, or a shape this does not know.
                Some(Token::Bind(at)) => return self.put(at, None),
                _ => return,
            }
        }
        let mut column: Option<String> = None;
        let mut value = false;
        while let Some(token) = tokens.next() {
            let top = tokens.depth == base;
            match token {
                Token::Name(n) if !value => column = Some(n),
                Token::Word(w) => {
                    if top
                        && ["where", "from", "returning"]
                            .iter()
                            .any(|k| w.eq_ignore_ascii_case(k))
                    {
                        return;
                    }
                    if !value {
                        column = Some(w.to_owned());
                    }
                }
                Token::Equals if top => value = true,
                Token::Comma if top => value = false,
                Token::Bind(at) => self.put(at, column.as_deref().filter(|_| value)),
                _ => {}
            }
        }
    }
}

/// A bare table name, not the `AS` or `OR` words around one.
fn n_or_as(table: &mut String, word: &str) {
    if !word.eq_ignore_ascii_case("as") {
        word.clone_into(table);
    }
}

#[derive(Debug)]
enum Token<'a> {
    /// A quoted name, unquoted.
    Name(String),
    Word(&'a str),
    /// The bind at this position, from 0.
    Bind(usize),
    Open,
    Close,
    Comma,
    Equals,
    Other,
}

/// The tokens of a statement; strings and comments are skipped.
struct Tokens<'a> {
    sql: &'a str,
    at: usize,
    depth: usize,
    /// Plain `?` marks seen so far.
    marks: usize,
}

impl<'a> Tokens<'a> {
    const fn new(sql: &'a str) -> Self {
        Self {
            sql,
            at: 0,
            depth: 0,
            marks: 0,
        }
    }

    /// Whether a `.` comes next: the name just read was a schema.
    fn dotted(&self) -> bool {
        self.sql.as_bytes().get(self.at) == Some(&b'.')
    }

    fn take_while(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let from = self.at;
        let bytes = self.sql.as_bytes();
        while bytes.get(self.at).is_some_and(|b| keep(*b)) {
            self.at += 1;
        }
        self.sql.get(from..self.at).unwrap_or_default()
    }

    /// The text up to the closing `quote`, which is doubled inside; `at` is past the opening one.
    fn quoted(&mut self, quote: u8) -> String {
        let bytes = self.sql.as_bytes();
        let from = self.at;
        loop {
            match bytes.get(self.at) {
                None => break,
                Some(b) if *b == quote => {
                    if bytes.get(self.at + 1) != Some(&quote) {
                        break;
                    }
                    self.at += 2;
                }
                Some(_) => self.at += 1,
            }
        }
        let text = self.sql.get(from..self.at).unwrap_or_default();
        self.at += 1;
        let one = char::from(quote).to_string();
        text.replace(&one.repeat(2), &one)
    }

    fn next(&mut self) -> Option<Token<'a>> {
        let bytes = self.sql.as_bytes();
        loop {
            let byte = *bytes.get(self.at)?;
            let next = bytes.get(self.at + 1).copied();
            match byte {
                b if b.is_ascii_whitespace() => self.at += 1,
                b'-' if next == Some(b'-') => {
                    self.take_while(|b| b != b'\n');
                }
                b'/' if next == Some(b'*') => {
                    let rest = self.sql.get(self.at..).unwrap_or_default();
                    self.at += rest.find("*/").map_or(rest.len(), |end| end + 2);
                }
                b'\'' => {
                    self.at += 1;
                    self.quoted(b'\'');
                    return Some(Token::Other);
                }
                b'"' | b'`' => {
                    self.at += 1;
                    return Some(Token::Name(self.quoted(byte)));
                }
                b'$' | b'?' => {
                    self.at += 1;
                    let number = self.take_while(|b| b.is_ascii_digit());
                    if let Ok(n) = number.parse::<usize>() {
                        self.marks = self.marks.max(n);
                        return Some(Token::Bind(n.saturating_sub(1)));
                    }
                    if byte == b'$' {
                        return Some(Token::Other);
                    }
                    self.marks += 1;
                    return Some(Token::Bind(self.marks - 1));
                }
                b if b.is_ascii_alphabetic() || b == b'_' || b >= 0x80 => {
                    let word =
                        self.take_while(|b| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80);
                    return Some(Token::Word(word));
                }
                _ => {
                    self.at += 1;
                    return Some(match byte {
                        b'(' => {
                            self.depth += 1;
                            Token::Open
                        }
                        b')' => {
                            self.depth = self.depth.saturating_sub(1);
                            Token::Close
                        }
                        b',' => Token::Comma,
                        b'=' => Token::Equals,
                        _ => Token::Other,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(sql: &str) -> (String, Vec<Option<String>>) {
        let t = Target::of(sql);
        (t.table, t.columns)
    }

    fn names(list: &[&str]) -> Vec<Option<String>> {
        list.iter()
            .map(|n| (!n.is_empty()).then(|| (*n).to_owned()))
            .collect()
    }

    #[test]
    fn insert_binds_go_to_their_columns() {
        assert_eq!(
            columns(
                r#"INSERT INTO "a"."t" ("x", "y""z", "w") VALUES ($1, $2::mood, DEFAULT), (lower($3), '),(', $4) ON CONFLICT ("x") DO UPDATE SET "w" = "excluded"."w", "x" = $5 WHERE "t"."x" > $6 RETURNING "x""#
            ),
            ("t".to_owned(), names(&["x", "y\"z", "x", "w", "x", ""]))
        );
        assert_eq!(
            columns("insert into t (a, b) values (?, ?), (?, ?)"),
            ("t".to_owned(), names(&["a", "b", "a", "b"]))
        );
        assert_eq!(
            columns(
                r#"INSERT INTO "t" ("a", "b") SELECT coalesce("q", $1), $2 FROM "s" WHERE "s"."c" = $3"#
            ),
            ("t".to_owned(), names(&["a", "b", ""]))
        );
    }

    #[test]
    fn update_binds_go_to_their_columns() {
        assert_eq!(
            columns(
                r#"UPDATE "t" AS "u" SET "a" = $1, "b" = CASE WHEN "id" = $2 THEN $3 END, "c" = "c" + $4 FROM "s" WHERE "u"."a" = $5"#
            ),
            ("t".to_owned(), names(&["a", "b", "b", "c", ""]))
        );
        assert_eq!(
            columns(r#"UPDATE "s"."t" SET "a" = ? /* ? */ WHERE "a" = ?"#),
            ("t".to_owned(), names(&["a", ""]))
        );
    }

    #[test]
    fn reads_store_nothing() {
        for sql in [
            r#"SELECT * FROM "t" WHERE "a" = $1 FOR UPDATE"#,
            r#"DELETE FROM "t" WHERE "a" = $1"#,
        ] {
            assert_eq!(columns(sql).1, names(&[""]), "{sql}");
        }
    }
}
