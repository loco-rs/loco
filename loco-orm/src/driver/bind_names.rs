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
    /// A bind and its number, from 1.
    Placeholder(usize),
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
                Kind::Bind(n) => Tok::Placeholder(n),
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
        let at = number.saturating_sub(1);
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
        let list = toks[..v].iter().skip_while(|t| **t != Tok::Open);
        for t in list.take_while(|t| **t != Tok::Close) {
            match t {
                Tok::Ident(n) => insert_cols.push(n.clone()),
                // A bare column of raw SQL.
                Tok::Word(w) => insert_cols.push(w.to_ascii_lowercase().into()),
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
    if !hiding_is_on() || message_of(&error).is_none() {
        return error;
    }
    let names = bind_names(sql);
    let mut values = super::literals::values(sql, dialect_of(&error));
    let mut hides = !values.is_empty();
    let mut open = Vec::new();
    for (i, bind) in binds.iter().enumerate() {
        let name = names.get(i).and_then(Option::as_deref);
        let hidden = name.is_none_or(hides_values_of);
        if let Some(value) = bind.to_value() {
            hides |= hidden && !matches!(value, Value::Null);
            texts_of(&value, if hidden { &mut values } else { &mut open });
        }
    }
    values.sort_unstable_by_key(|value| std::cmp::Reverse(value.len()));
    let dialect = dialect_of(&error);
    let own_form = hides && quotes_in_its_own_form(&error);
    let mut error = in_message(error, |message| {
        values.iter().fold(message, |m, value| without(&m, value))
    });
    if own_form {
        let shown = super::literals::without_literals(sql, dialect);
        error = in_message(error, |message| {
            crate::error::without_quoted(&message, |quoted| {
                quoted == MASK || shown.contains(quoted) || open.iter().any(|text| text == quoted)
            })
        });
    }
    if !super::literals::is_torn(sql, dialect) {
        return error;
    }
    let shown = super::literals::loggable(sql, dialect);
    in_message(error, |message| without_pieces(&message, sql, &shown))
}

/// The words of the messages themselves: one says nothing of a value that holds it too.
const WORDING: [&str; 34] = [
    "a",
    "already",
    "ambiguous",
    "an",
    "at",
    "by",
    "clause",
    "column",
    "columns",
    "does",
    "end",
    "error",
    "exist",
    "for",
    "from",
    "function",
    "in",
    "incomplete",
    "input",
    "invalid",
    "is",
    "near",
    "no",
    "not",
    "of",
    "or",
    "quoted",
    "relation",
    "string",
    "such",
    "syntax",
    "table",
    "token",
    "unterminated",
];

/// `message` without what it quotes from the part of `sql` that `shown` leaves out. The database names
/// a piece of a torn value as a column, a table or a token, quoted or not.
fn without_pieces(message: &str, sql: &str, shown: &str) -> String {
    let (sql, shown) = (sql.to_lowercase(), shown.to_lowercase());
    let mut message = message.to_owned();
    if let (Some(open), Some(close)) = (message.find('"'), message.rfind('"'))
        && open < close
        && !shown.contains(&message[open + 1..close].to_lowercase())
    {
        message.replace_range(open + 1..close, MASK);
    }
    let in_word = |c: char| c.is_alphanumeric() || c == '_';
    let has = |text: &str, word: &str| text.split(|c| !in_word(c)).any(|one| one == word);
    let mut out = String::with_capacity(message.len());
    for piece in message.split_inclusive(|c| !in_word(c)) {
        let word = piece.trim_end_matches(|c| !in_word(c));
        let low = word.to_lowercase();
        // The server cuts a long name short.
        let from_sql = has(&sql, &low) || (low.len() >= 8 && sql.contains(&low));
        if from_sql
            && !word.is_empty()
            && !has(&shown, &low)
            && !WORDING.contains(&low.as_str())
            && word != "FILTERED"
        {
            out.push_str(MASK);
            out.push_str(&piece[word.len()..]);
        } else {
            out.push_str(piece);
        }
    }
    out
}

/// Whether the message is about a value, which the database writes as it reads it (`1.25e+300`, `{a,"b c"}`,
/// `07:08:09.5`) and not as it was sent. The message of a violation quotes names, and a constraint's is worth keeping.
fn quotes_in_its_own_form(error: &Error) -> bool {
    match error {
        // Class 22 of PostgreSQL, "data exception"; SQLite has one code for everything but a violation.
        Error::Database(e) => {
            e.dialect == Dialect::Sqlite || e.code.as_deref().is_some_and(|c| c.starts_with("22"))
        }
        Error::ValueOutOfRange { .. } | Error::ValueTooLong { .. } => true,
        _ => false,
    }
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
    if !hiding_is_on() || message_of(&error).is_none() {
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
            out.push(crate::types::json_text(json));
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
    fn a_message_does_not_name_a_piece_of_a_value_with_a_quote_in_it() {
        let sql = "SELECT nope FROM patients WHERE password = 'HEAD' OR Tail_x='\u{e9}+ ..END'z'";
        let known = super::super::literals::without_literals(sql, Some(Dialect::Postgres));
        for (message, shown) in [
            (
                "syntax error at or near \"\u{e9}+ ..END'z\"",
                "syntax error at or near \"[FILTERED]\"",
            ),
            (
                "column \"tail_x\" does not exist",
                "column \"[FILTERED]\" does not exist",
            ),
            (
                "column p.tail_x does not exist",
                "column p.[FILTERED] does not exist",
            ),
            ("no such column: Tail_x", "no such column: [FILTERED]"),
            (
                "relation \"patients\" does not exist",
                "relation \"patients\" does not exist",
            ),
            ("no such column: nope", "no such column: nope"),
        ] {
            assert_eq!(without_pieces(message, sql, &known), shown);
        }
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
    fn a_bare_column_of_an_insert_names_its_bind() {
        let sql = "insert into t (name, token) overriding system value values (?, ?)";
        assert_eq!(names(sql), ["name", "token"]);
        assert_eq!(names("select ?"), [""]);
        assert_eq!(names(r#"SELECT "a" FROM t WHERE ?"#), [""]);
        assert_eq!(
            names("SELECT 1 FROM t WHERE a = ?2 AND b = ?"),
            ["", "a", "b"]
        );
    }

    #[test]
    fn a_number_no_statement_has_room_for_is_no_bind() {
        assert_eq!(names("SELECT 1 FROM t WHERE a = $65536").len(), 65536);
        assert_eq!(names("SELECT 1 FROM t WHERE a = $1 AND b = $65537"), ["a"]);
    }

    /// Wherever the hidden one stands.
    #[test]
    fn a_bind_of_two_columns_goes_by_the_hidden_one() {
        hide_tokens();
        for sql in [
            r#"UPDATE "t" SET "name" = $1, "token" = $1"#,
            r#"UPDATE "t" SET "token" = $1, "name" = $1"#,
            r#"INSERT INTO "t" ("name", "token") VALUES ($1, $1)"#,
            r#"INSERT INTO "t" ("token", "name") VALUES ($1, $1), ($1, $1)"#,
            r#"SELECT 1 FROM "t" WHERE "token" = ?1 OR "name" = ?1"#,
        ] {
            assert_eq!(names(sql), ["token"], "{sql}");
        }
        assert_eq!(names("SELECT 1 FROM t WHERE b = $1 OR a = $1"), ["b"]);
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

    const SECRET: &str = "s3cret-1";

    fn hide_tokens() {
        crate::error::TEST_MASK.set(Some(Arc::new(|name| name == "token")));
    }

    fn database(dialect: Dialect, code: &str, message: &str) -> Error {
        Error::Database(crate::error::DatabaseError {
            code: Some(code.to_owned()),
            message: message.to_owned(),
            dialect,
            statement: None,
            connection_pool: None,
            binds: None,
        })
    }

    /// Every kind of error with a message.
    fn errors(message: &str) -> Vec<Error> {
        let violation = || {
            Box::new(crate::error::Violation {
                message: message.to_owned(),
                ..Default::default()
            })
        };
        let text = || message.to_owned();
        let Error::Database(expired) = database(Dialect::Postgres, "0A000", message) else {
            unreachable!()
        };
        vec![
            Error::UniqueViolation(violation()),
            Error::ForeignKeyViolation(violation()),
            Error::NotNullViolation(violation()),
            Error::CheckViolation(violation()),
            Error::ExclusionViolation(violation()),
            Error::PreparedStatementCacheExpired(expired),
            database(Dialect::Postgres, "22P02", message),
            database(Dialect::Sqlite, "1", message),
            Error::ValueOutOfRange {
                column: None,
                message: text(),
            },
            Error::ValueTooLong {
                column: None,
                message: text(),
            },
            Error::UnstorableValue {
                column: None,
                message: text(),
            },
            Error::Configuration(text()),
        ]
    }

    fn told(error: &Error) -> &str {
        message_of(error).unwrap()
    }

    #[test]
    fn every_error_loses_the_values_of_a_hidden_column() {
        let sql = r#"UPDATE "t" SET "name" = $1, "token" = $2"#;
        let text = |text: &str| Bind::Text(text.to_owned());
        let binds = [text("Ann of Aran"), text(SECRET)];
        let message = format!("no `Ann of Aran` with {SECRET}!");
        let hidden = "no `Ann of Aran` with [FILTERED]!";
        for error in errors(&message) {
            assert_eq!(told(&hide_values(error, sql, &binds)), message);
        }
        // Nothing is hidden yet, not even where no column is known.
        let unknown = [text(SECRET)];
        for error in errors(&message) {
            assert_eq!(told(&hide_values(error, "SELECT f($1)", &unknown)), message);
        }
        hide_tokens();
        for error in errors(&message) {
            assert_eq!(told(&hide_values(error, sql, &binds)), hidden);
        }
        for error in errors(&message) {
            let one = hide_value(error, "token", &text(SECRET));
            assert_eq!(told(&one), hidden);
            assert_eq!(told(&hide_value(one, "name", &text("Ann of Aran"))), hidden);
        }
        // A bind that no column is known for, and a literal, count as hidden.
        for error in errors(&message) {
            let error = hide_values(error, "SELECT f($1)", &[text(SECRET)]);
            assert!(!told(&error).contains(SECRET));
        }
        for error in errors(&message) {
            let error = hide_values(error, &format!("SELECT '{SECRET}'"), &[]);
            assert!(!told(&error).contains(SECRET));
        }
        // SQLite alone reads this as a value.
        let sql_of = format!("SELECT 1 FROM t WHERE a = \"{SECRET}\"");
        let plain = format!("no {SECRET}!");
        for (dialect, want) in [
            (Dialect::Sqlite, "no [FILTERED]!"),
            (Dialect::Postgres, &plain),
        ] {
            let error = hide_values(database(dialect, "42703", &plain), &sql_of, &[]);
            assert_eq!(told(&error), want);
        }
        // An error without a message is as it was.
        let none = hide_values(Error::RolledBack, sql, &binds);
        assert!(matches!(none, Error::RolledBack));
    }

    #[test]
    fn a_longer_value_is_hidden_before_one_it_holds() {
        hide_tokens();
        let sql = r#"SELECT 1 FROM "t" WHERE "token" IN ($1, $2)"#;
        let binds = ["secret", "secret-and-more"].map(|text| Bind::Text(text.to_owned()));
        let error = Error::Configuration("is secret-and-more".to_owned());
        assert_eq!(told(&hide_values(error, sql, &binds)), "is [FILTERED]");
    }

    /// The database writes a value it cannot read in a form of its own.
    #[test]
    fn a_value_in_the_form_of_the_database_is_hidden() {
        hide_tokens();
        let token = r#"SELECT 1 FROM "t" WHERE "token" = $1"#;
        let both = r#"SELECT 1 FROM "t" WHERE "token" = $1 AND "name" = $2"#;
        let float = [Bind::F64(1.25e300), Bind::Text("Ann".to_owned())];
        let message = "cannot read \"1.25e+300\"";
        let hidden = "cannot read \"[FILTERED]\"";
        let (pg, lite) = (Dialect::Postgres, Dialect::Sqlite);
        for (error, sql, binds, want) in [
            (database(pg, "22P02", message), token, &float[..1], hidden),
            (database(lite, "1", message), token, &float[..1], hidden),
            (
                Error::ValueOutOfRange {
                    column: None,
                    message: message.to_owned(),
                },
                token,
                &float[..1],
                hidden,
            ),
            (
                Error::ValueTooLong {
                    column: None,
                    message: message.to_owned(),
                },
                token,
                &float[..1],
                hidden,
            ),
            (
                database(pg, "22P02", message),
                "SELECT 1.25e300",
                &[][..],
                hidden,
            ),
            (database(pg, "22P02", hidden), token, &float[..1], hidden),
            // Not about a value.
            (database(pg, "42703", message), token, &float[..1], message),
            // Nothing is hidden.
            (
                database(pg, "22P02", message),
                token,
                &[Bind::Null(crate::types::LogicalType::Text)][..],
                message,
            ),
            (
                database(pg, "22P02", message),
                "SELECT 1 FROM t WHERE name = $1",
                &float[..1],
                message,
            ),
            // The value of another column, and a name of the statement.
            (
                database(pg, "22P02", "cannot read \"Ann\""),
                both,
                &float[..],
                "cannot read \"Ann\"",
            ),
            (
                database(pg, "22P02", "cannot read \"token\""),
                token,
                &float[..1],
                "cannot read \"token\"",
            ),
        ] {
            assert_eq!(
                told(&hide_values(error, sql, binds)),
                want,
                "{sql}, {binds:?}"
            );
        }
    }

    /// Without the values at hand, whatever is quoted and is no part of the SQL.
    #[test]
    fn a_quoted_text_is_hidden_where_a_bind_is() {
        let error = || Error::Configuration("no 'x9' for 'name'".to_owned());
        let sql = "SELECT 1 FROM t WHERE name <> ? AND token = ?";
        assert_eq!(told(&hide_quoted(error(), sql)), "no 'x9' for 'name'");
        assert_eq!(
            told(&hide_quoted(error(), "SELECT f(?)")),
            "no 'x9' for 'name'"
        );
        hide_tokens();
        let hidden = hide_quoted(error(), sql);
        assert_eq!(told(&hidden), "no '[FILTERED]'");
        let open = hide_quoted(error(), "SELECT 1 FROM t WHERE name = ?");
        assert_eq!(told(&open), "no 'x9' for 'name'");
        assert!(matches!(
            hide_quoted(Error::RolledBack, sql),
            Error::RolledBack
        ));
    }

    #[test]
    fn every_kind_of_value_has_the_texts_a_message_may_have() {
        let texts = |value: &Value| {
            let mut out = Vec::new();
            texts_of(value, &mut out);
            out
        };
        let at = "2031-05-06T07:08:09.25"
            .parse::<chrono::NaiveDateTime>()
            .unwrap();
        let json = serde_json::json!({"a": ["x1", 5, null, true], "b": {"c": "y2"}});
        for (value, want) in [
            (Value::Null, vec![]),
            (Value::Bool(true), vec![]),
            (Value::Bytes(vec![1]), vec![]),
            (Value::Text("a b".into()), vec!["a b"]),
            (Value::Numeric("1.50".into()), vec!["1.50"]),
            (Value::I16(-7), vec!["-7"]),
            (Value::I32(70_000), vec!["70000"]),
            (Value::I64(7_000_000_000), vec!["7000000000"]),
            (Value::F32(1.5), vec!["1.5"]),
            (Value::F64(2.5), vec!["2.5"]),
            (Value::Decimal("1.50".parse().unwrap()), vec!["1.50"]),
            (
                Value::Uuid(uuid::Uuid::nil()),
                vec!["00000000-0000-0000-0000-000000000000"],
            ),
            (Value::Date(at.date()), vec!["2031-05-06"]),
            (Value::Time(at.time()), vec!["07:08:09.250"]),
            (Value::NaiveDateTime(at), vec!["2031-05-06 07:08:09.250000"]),
            (
                Value::Timestamp(at.and_utc()),
                vec!["2031-05-06 07:08:09.250000"],
            ),
            (
                Value::Json(json.clone()),
                vec![&json.to_string(), "x1", "5", "y2"],
            ),
            (
                Value::Array(vec![Value::I16(1), Value::Null, Value::Text("z".into())]),
                vec!["1", "z"],
            ),
        ] {
            assert_eq!(texts(&value), want, "{value:?}");
        }
    }

    #[test]
    fn how_a_value_stands_decides_by_its_length() {
        for (message, value, want) in [
            // Shorter than four: between quotes only.
            ("'abc' abc 'abc abc'", "abc", "'[FILTERED]' abc 'abc abc'"),
            ("`a` \"a\"", "a", "`[FILTERED]` \"[FILTERED]\""),
            // From four: a word.
            (
                "abcd xabcd abcdx (abcd)",
                "abcd",
                "[FILTERED] xabcd abcdx ([FILTERED])",
            ),
            ("abcdefg xabcdefg", "abcdefg", "[FILTERED] xabcdefg"),
            // From eight: anywhere.
            ("xabcdefghx", "abcdefgh", "x[FILTERED]x"),
            ("éééé xéééé", "éééé", "[FILTERED] xéééé"),
            ("a '  ' b", "  ", "a '  ' b"),
            ("a '' b", "", "a '' b"),
        ] {
            assert_eq!(without(message, value), want, "{message}");
        }
    }
}
