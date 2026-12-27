//! Which column each bind of a statement belongs to, read from the SQL, and the values of
//! filtered columns taken out of what the database says about a statement that failed.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use crate::error::fx::FxHashMap;
use crate::error::{hidden_list, hides_values_of, hiding_is_on, Dialect, Error, MASK};
use crate::render::lex::{self, Kind, Lexer};
use crate::types::{Bind, Value};

/// The column of a bind (`None` where the SQL does not say) and whether its values are hidden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindName {
    pub column: Option<Arc<str>>,
    pub hidden: bool,
}

/// The bind names of the statements logged lately, by their SQL.
#[derive(Default)]
struct Kept(RwLock<Lists>);

#[derive(Default)]
struct Lists {
    /// The list of hidden columns the names were worked out with (`hidden_list`).
    hidden: u64,
    names: FxHashMap<Box<str>, Arc<[BindName]>>,
}

/// Statements kept, as many as a connection keeps prepared. When there are more, all are dropped.
pub const KEPT: usize = 1000;
/// A longer statement (a bulk insert) is seldom sent twice.
pub const KEPT_LENGTH: usize = 4096;

static NAMES: LazyLock<Kept> = LazyLock::new(Kept::default);

/// [`bind_names`] with what is hidden, worked out once per statement text.
pub fn known_names(sql: &str) -> Arc<[BindName]> {
    NAMES.get(sql, hidden_list, || {
        // A bulk insert names each column once per row.
        let mut asked: FxHashMap<Arc<str>, bool> = FxHashMap::default();
        let named = |column: Option<Arc<str>>| BindName {
            hidden: column.as_ref().is_some_and(|column| {
                asked.get(column).copied().unwrap_or_else(|| {
                    let hidden = hides_values_of(column);
                    asked.insert(Arc::clone(column), hidden);
                    hidden
                })
            }),
            column,
        };
        bind_names(sql).into_iter().map(named).collect()
    })
}

impl Kept {
    /// The names of `sql`, `work`ed out when they are not known for the `hidden` list of now.
    fn get(
        &self,
        sql: &str,
        hidden: impl Fn() -> u64,
        work: impl FnOnce() -> Arc<[BindName]>,
    ) -> Arc<[BindName]> {
        let list = hidden();
        {
            let kept = self.0.read().unwrap_or_else(PoisonError::into_inner);
            if kept.hidden == list
                && let Some(names) = kept.names.get(sql)
            {
                return Arc::clone(names);
            }
        }
        let names = work();
        if sql.len() <= KEPT_LENGTH {
            let mut kept = self.0.write().unwrap_or_else(PoisonError::into_inner);
            // A list changed meanwhile may have been read half way.
            if hidden() == list {
                if kept.hidden != list || kept.names.len() >= KEPT {
                    kept.names.clear();
                    kept.hidden = list;
                }
                kept.names.insert(sql.into(), Arc::clone(&names));
            }
        }
        names
    }
}

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(Arc<str>),
    Word(String),
    /// A bind, and its number when the SQL writes one (`$2`, `?2`).
    Placeholder(Option<usize>),
    Open,
    Close,
    Comma,
    Other,
}

fn tokenize(sql: &str) -> Vec<Tok> {
    Lexer::of_either(sql)
        .filter_map(|(kind, piece)| {
            Some(match kind {
                Kind::Comment => return None,
                Kind::Name => Tok::Ident(lex::unquoted(piece).into()),
                Kind::Word => Tok::Word(piece.to_ascii_uppercase()),
                Kind::Bind(n) => Tok::Placeholder((piece.len() > 1).then_some(n)),
                Kind::Text | Kind::Named => Tok::Other,
                Kind::Other => match piece {
                    "(" => Tok::Open,
                    ")" => Tok::Close,
                    "," => Tok::Comma,
                    _ => Tok::Other,
                },
            })
        })
        .collect()
}

/// The column each bind belongs to, in bind order: `"col" = ?`, `"col" IN (?, ?)`,
/// `INSERT (cols) VALUES (?, ?)`, `LIMIT ?`; `None` where the SQL does not say. A bind used more
/// than once (`$1` twice) goes by the column whose values are hidden, if one of them is.
pub fn bind_names(sql: &str) -> Vec<Option<Arc<str>>> {
    let toks = tokenize(sql);
    let (values_at, insert_cols) = insert_columns(&toks);
    // PostgreSQL numbers every bind; a bare `?` beside them is its jsonb operator.
    let numbered = toks.iter().any(|t| matches!(t, Tok::Placeholder(Some(_))));
    let mut names: Vec<Option<Arc<str>>> = Vec::new();
    // Within `VALUES (..), (..)`: how deep in parentheses, and at which value of the row.
    let mut row = None;
    for (i, t) in toks.iter().enumerate() {
        if values_at == Some(i) {
            row = Some((0_usize, 0_usize));
            continue;
        }
        if let Some((depth, at)) = &mut row {
            match t {
                Tok::Open => {
                    *depth += 1;
                    if *depth == 1 {
                        *at = 0;
                    }
                }
                Tok::Close => *depth = depth.saturating_sub(1),
                Tok::Comma if *depth == 1 => *at += 1,
                // `ON CONFLICT ..` or `RETURNING ..`
                Tok::Word(_) if *depth == 0 => row = None,
                _ => {}
            }
        }
        let Tok::Placeholder(number) = t else {
            continue;
        };
        let at = match number {
            Some(number) => number.saturating_sub(1),
            None if numbered => continue,
            None => names.len(),
        };
        let name = if let Some((_, at)) = row.filter(|_| !insert_cols.is_empty()) {
            insert_cols.get(at).cloned()
        } else {
            column_before(&toks[..i])
        };
        // A number no statement has room for is text that only looks like a bind.
        if at > usize::from(u16::MAX) {
            continue;
        }
        if names.len() <= at {
            names.resize(at + 1, None);
        }
        let hidden = |name: &Option<Arc<str>>| name.as_deref().is_some_and(hides_values_of);
        if names[at].is_none() || (hidden(&name) && !hidden(&names[at])) {
            names[at] = name;
        }
    }
    names
}

/// For an `INSERT`: where `VALUES` is, and the column names listed before it.
fn insert_columns(toks: &[Tok]) -> (Option<usize>, Vec<Arc<str>>) {
    let mut insert_cols: Vec<Arc<str>> = Vec::new();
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
                // A bare column of raw SQL.
                Tok::Word(w) if in_list => insert_cols.push(w.to_ascii_lowercase().into()),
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
fn column_before(before: &[Tok]) -> Option<Arc<str>> {
    let mut crossed_operator = false;
    for (i, back) in before.iter().enumerate().rev() {
        match back {
            Tok::Ident(n) => return Some(n.clone()),
            // The name of a function, as in `json_extract('{}', ?)`, is no column.
            Tok::Word(w)
                if matches!(before.get(i + 1), Some(Tok::Open))
                    && !NOT_A_COLUMN.contains(&w.as_str()) =>
            {
                break;
            }
            // Raw SQL writes a bare column: `id = ?`. A word in front of an operator and the
            // placeholder is that column, unless it is a keyword.
            Tok::Word(w) if crossed_operator && !NOT_A_COLUMN.contains(&w.as_str()) => {
                return Some(w.to_ascii_lowercase().into());
            }
            Tok::Word(w) if w == "LIMIT" || w == "OFFSET" => return Some(w.as_str().into()),
            Tok::Word(w)
                if ["IN", "NOT", "AND", "BETWEEN", "LIKE", "ILIKE"].contains(&w.as_str()) => {}
            Tok::Other => crossed_operator = true,
            Tok::Placeholder(_) | Tok::Open | Tok::Comma => {}
            _ => break,
        }
    }
    None
}

/// `error` without the bound values of filtered columns: `invalid input syntax for type bigint:
/// "..."` quotes the value it was given. A bind whose column the SQL does not say counts as
/// filtered, as in the log, and so does a literal of the SQL. Runs only for a statement that failed.
pub fn hide_values(error: Error, sql: &str, binds: &[Bind]) -> Error {
    if !hiding_is_on() || !quotes_a_value(&error) {
        return error;
    }
    let names = bind_names(sql);
    let mut values = super::literals::values(sql, dialect_of(&error));
    for (i, bind) in binds.iter().enumerate() {
        let name = names.get(i).and_then(Option::as_deref);
        if name.is_none_or(hides_values_of)
            && let Some(value) = bind.to_value()
        {
            texts_of(&value, &mut values);
        }
    }
    values.sort_unstable_by_key(|value| std::cmp::Reverse(value.len()));
    in_message(error, |message| {
        values.iter().fold(message, |m, value| without(&m, value))
    })
}

/// [`hide_values`] for one refused value of `column`.
pub fn hide_value(error: Error, column: &str, bind: &Bind) -> Error {
    if !hides_values_of(column) {
        return error;
    }
    let mut values = Vec::new();
    if let Some(value) = bind.to_value() {
        texts_of(&value, &mut values);
    }
    in_message(error, |message| {
        values.iter().fold(message, |m, value| without(&m, value))
    })
}

/// [`hide_values`] for a driver that keeps no values: when a bind belongs to a filtered column,
/// whatever the message quotes that is not part of the SQL itself.
pub fn hide_quoted(error: Error, sql: &str) -> Error {
    if !hiding_is_on() || !quotes_a_value(&error) {
        return error;
    }
    let error = hide_values(error, sql, &[]);
    let hidden = |name: &Option<Arc<str>>| name.as_deref().is_none_or(hides_values_of);
    if !bind_names(sql).iter().any(hidden) {
        return error;
    }
    in_message(error, |message| {
        crate::error::without_quoted(&message, |quoted| sql.contains(quoted))
    })
}

const fn dialect_of(error: &Error) -> Option<Dialect> {
    match error {
        Error::Database(e) | Error::PreparedStatementCacheExpired(e) => Some(e.dialect),
        _ => None,
    }
}

const fn quotes_a_value(error: &Error) -> bool {
    message_of(error).is_some()
}

const fn message_of(error: &Error) -> Option<&String> {
    match error {
        Error::UniqueViolation(v)
        | Error::ForeignKeyViolation(v)
        | Error::NotNullViolation(v)
        | Error::CheckViolation(v)
        | Error::ExclusionViolation(v) => Some(&v.message),
        Error::Database(e) | Error::PreparedStatementCacheExpired(e) => Some(&e.message),
        Error::ValueOutOfRange { message, .. }
        | Error::ValueTooLong { message, .. }
        | Error::UnstorableValue { message, .. }
        | Error::Configuration(message) => Some(message),
        _ => None,
    }
}

fn in_message(mut error: Error, clean: impl Fn(String) -> String) -> Error {
    let message = match &mut error {
        Error::UniqueViolation(v)
        | Error::ForeignKeyViolation(v)
        | Error::NotNullViolation(v)
        | Error::CheckViolation(v)
        | Error::ExclusionViolation(v) => &mut v.message,
        Error::Database(e) | Error::PreparedStatementCacheExpired(e) => &mut e.message,
        Error::ValueOutOfRange { message, .. }
        | Error::ValueTooLong { message, .. }
        | Error::UnstorableValue { message, .. }
        | Error::Configuration(message) => message,
        _ => return error,
    };
    *message = clean(std::mem::take(message));
    error
}

/// The texts a database can write `value` as.
fn texts_of(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Null | Value::Bool(_) | Value::Bytes(_) => {}
        Value::Text(text) | Value::Numeric(text) => out.push(text.clone()),
        Value::I16(n) => out.push(n.to_string()),
        Value::I32(n) => out.push(n.to_string()),
        Value::I64(n) => out.push(n.to_string()),
        Value::F32(n) => out.push(n.to_string()),
        Value::F64(n) => out.push(n.to_string()),
        Value::Decimal(n) => out.push(n.to_string()),
        Value::Uuid(u) => out.push(u.to_string()),
        Value::Date(d) => out.push(d.to_string()),
        Value::Time(t) => out.push(t.to_string()),
        Value::NaiveDateTime(t) => out.push(crate::types::quoted_date(t)),
        Value::Timestamp(t) => out.push(crate::types::quoted_date(&t.naive_utc())),
        Value::Json(json) => {
            out.push(json.to_string());
            json_texts(json, out);
        }
        Value::Array(items) => {
            for item in items {
                texts_of(item, out);
            }
        }
    }
}

fn json_texts(json: &serde_json::Value, out: &mut Vec<String>) {
    match json {
        serde_json::Value::String(text) => out.push(text.clone()),
        serde_json::Value::Number(n) => out.push(n.to_string()),
        serde_json::Value::Array(items) => {
            for item in items {
                json_texts(item, out);
            }
        }
        serde_json::Value::Object(fields) => {
            for item in fields.values() {
                json_texts(item, out);
            }
        }
        _ => {}
    }
}

/// `message` with `value` hidden where it stands: anywhere when it is long, as a whole word from
/// four characters, between quotes when it is shorter, so `1` does not eat a message.
fn without(message: &str, value: &str) -> String {
    let length = value.chars().count();
    if value.trim().is_empty() || !message.contains(value) {
        return message.to_owned();
    }
    let quote = |c: char| matches!(c, '"' | '\'' | '`');
    let mut out = String::with_capacity(message.len());
    let mut from = 0;
    for (at, _) in message.match_indices(value) {
        let end = at + value.len();
        let before = message[..at].chars().next_back();
        let after = message[end..].chars().next();
        let stands = match length {
            0..4 => before.is_some_and(quote) && after.is_some_and(quote),
            4..8 => {
                !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            }
            _ => true,
        };
        if stands {
            out.push_str(&message[from..at]);
            out.push_str(MASK);
            from = end;
        }
    }
    out.push_str(&message[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(sql: &str) -> Vec<String> {
        bind_names(sql)
            .into_iter()
            .map(|name| name.as_deref().unwrap_or_default().to_owned())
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
    fn a_comment_or_a_string_holds_no_bind_and_no_name() {
        for sql in [
            r#"/* a? "b" it's $1 */ SELECT 1 WHERE "title" = ? AND "password" = ?"#,
            "SELECT 1 WHERE \"title\" = ? -- isn't it?\n AND \"password\" = ?",
            r#"SELECT 1 WHERE "title" = ? AND "a" <> 'it''s?' AND "password" = ? /* c? */"#,
            r#"/* $2 /* $1 */ it's */ SELECT 1 WHERE "title" = $1 AND "password" = $2"#,
            r#"SELECT 1 WHERE "title" = $1 AND $$ it's $2 $$ <> "a" AND "password" = $2"#,
            r#"SELECT 1 WHERE "title" = $1 AND E'\' $2' <> "a" AND "password" = $2"#,
        ] {
            assert_eq!(names(sql), ["title", "password"], "{sql}");
        }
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
    fn a_numbered_bind_is_named_by_its_number() {
        assert_eq!(
            names(r#"SELECT 1 FROM "t" WHERE "b" = $2 AND "a" = $1"#),
            ["a", "b"]
        );
        assert_eq!(
            names(r#"SELECT 1 FROM "t" WHERE "a" = $1 AND "tags" ? 'x' AND "b" = $2"#),
            ["a", "b"]
        );
        assert_eq!(names("select * from t where a = ?1 or b = ?1"), ["a"]);
    }

    #[test]
    fn an_insert_names_its_binds_by_their_place() {
        let into = r#"INSERT INTO "t" ("name", "token", "at") VALUES"#;
        for (rest, want) in [
            ("('x', ?, now())", &["token"][..]),
            (
                "(?, DEFAULT, ?), (NULL, ?, ?)",
                &["name", "at", "token", "at"],
            ),
            (
                "(lower(?), coalesce(?, ?), ?)",
                &["name", "token", "token", "at"],
            ),
            (
                r#"(?, ?, ?) ON CONFLICT ("name") DO UPDATE SET "name" = ?, "token" = ? WHERE "t"."at" < ?"#,
                &["name", "token", "at", "name", "token", "at"],
            ),
            (
                "($3, $1, $2), ($3, $4, $2)",
                &["token", "at", "name", "token"],
            ),
        ] {
            assert_eq!(names(&format!("{into} {rest}")), want, "{rest}");
        }
    }

    #[test]
    fn a_function_does_not_name_a_bind() {
        assert_eq!(bind_names("SELECT json_extract('{}', ?1)"), [None]);
        assert_eq!(
            bind_names("SELECT 1 FROM t WHERE age = 1 AND f('x', ?) AND name = ?"),
            [None, Some("name".into())]
        );
        assert_eq!(names("SELECT 1 FROM t WHERE f(name = ?)"), ["name"]);
    }

    #[test]
    fn names_are_worked_out_once_per_statement_and_list() {
        let kept = Kept::default();
        let worked = std::cell::Cell::new(0);
        let get = |sql: &str, list: u64| {
            kept.get(
                sql,
                || list,
                || {
                    worked.set(worked.get() + 1);
                    let column = Some(format!("{sql} {list}").into());
                    [BindName {
                        column,
                        hidden: false,
                    }]
                    .into()
                },
            )[0]
            .column
            .clone()
        };
        for _ in 0..3 {
            assert_eq!(get("a", 1).as_deref(), Some("a 1"));
            assert_eq!(get("b", 1).as_deref(), Some("b 1"));
        }
        assert_eq!(worked.get(), 2);
        // Another list of hidden columns.
        assert_eq!(get("a", 2).as_deref(), Some("a 2"));
        assert_eq!(get("a", 2).as_deref(), Some("a 2"));
        assert_eq!(worked.get(), 3);
        for n in 0..=KEPT {
            get(&n.to_string(), 2);
        }
        assert!(kept.0.read().unwrap().names.len() <= KEPT);
    }

    #[test]
    fn names_worked_out_while_the_list_changed_are_not_kept() {
        let kept = Kept::default();
        let list = std::cell::Cell::new(1);
        kept.get(
            "a",
            || list.get(),
            || {
                list.set(2);
                [].into()
            },
        );
        assert!(kept.0.read().unwrap().names.is_empty());
    }

    #[test]
    fn a_short_value_is_only_hidden_between_quotes() {
        assert_eq!(
            without("bigint: \"12\" at line 12", "12"),
            "bigint: \"[FILTERED]\" at line 12"
        );
        assert_eq!(without("abcde abcd", "abcd"), "abcde [FILTERED]");
        assert_eq!(without("xlong-valuex", "long-value"), "x[FILTERED]x");
    }
}
