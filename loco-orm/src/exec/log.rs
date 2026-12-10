//! The SQL log line (Rails `ActiveRecord::LogSubscriber`, D398): one `tracing` event per
//! statement, `Book Load (0.3ms)  SELECT ... [["id", 1]]`, binary binds shown by size.

use super::instrument::StatementEvent;
use crate::ast::StatementKind;
use crate::types::Value;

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

fn tokenize(sql: &str) -> Vec<Tok> {
    let chars: Vec<char> = sql.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' | '`' => {
                let mut j = i + 1;
                let mut name = String::new();
                while j < chars.len() && chars[j] != c {
                    name.push(chars[j]);
                    j += 1;
                }
                out.push(Tok::Ident(name));
                i = j + 1;
            }
            '\'' => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] != '\'' {
                    j += 1;
                }
                out.push(Tok::Other);
                i = j + 1;
            }
            '?' => {
                out.push(Tok::Placeholder);
                i += 1;
            }
            '$' if chars.get(i + 1).is_some_and(char::is_ascii_digit) => {
                i += 1;
                while chars.get(i).is_some_and(char::is_ascii_digit) {
                    i += 1;
                }
                out.push(Tok::Placeholder);
            }
            '(' => {
                out.push(Tok::Open);
                i += 1;
            }
            ')' => {
                out.push(Tok::Close);
                i += 1;
            }
            ',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            c if c.is_alphanumeric() || c == '_' => {
                let mut j = i;
                let mut w = String::new();
                while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                    w.push(chars[j]);
                    j += 1;
                }
                out.push(Tok::Word(w.to_ascii_uppercase()));
                i = j;
            }
            _ => {
                out.push(Tok::Other);
                i += 1;
            }
        }
    }
    out
}

/// The column each bind belongs to, in bind order: `"col" = ?`, `"col" IN (?, ?)`,
/// `INSERT (cols) VALUES (?, ?)`, `LIMIT ?`; `None` where the SQL does not say.
pub(crate) fn bind_names(sql: &str) -> Vec<Option<String>> {
    let toks = tokenize(sql);
    let mut insert_cols: Vec<String> = Vec::new();
    let mut values_at = None;
    if matches!(toks.first(), Some(Tok::Word(w)) if w == "INSERT") {
        values_at = toks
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
    }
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
        let mut name = None;
        for back in toks[..i].iter().rev() {
            match back {
                Tok::Ident(n) => {
                    name = Some(n.clone());
                    break;
                }
                Tok::Word(w) if w == "LIMIT" || w == "OFFSET" => {
                    name = Some(w.clone());
                    break;
                }
                Tok::Word(w)
                    if ["IN", "NOT", "AND", "BETWEEN", "LIKE", "ILIKE"].contains(&w.as_str()) => {}
                Tok::Placeholder | Tok::Open | Tok::Comma | Tok::Other => {}
                _ => break,
            }
        }
        names.push(name);
    }
    names
}

fn show(value: &Value) -> String {
    match value {
        Value::Null => "nil".into(),
        Value::Bytes(bytes) => format!("\"<{} bytes of binary data>\"", bytes.len()),
        Value::Text(text) => format!("{text:?}"),
        other => {
            let shown = format!("{other:?}");
            // `I64(3)` → `3`; keep the payload of the variant.
            match (shown.find('('), shown.rfind(')')) {
                (Some(open), Some(close)) if close > open => shown[open + 1..close].to_string(),
                _ => shown,
            }
        }
    }
}

impl StatementEvent<'_> {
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
                    _ => show(value),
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
        line.push_str(&format!("({ms:.1}ms)  {}", self.sql()));
        let binds = self.loggable_binds();
        if !binds.is_empty() {
            line.push_str("  ");
            line.push_str(&binds);
        }
        Some(line)
    }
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
            show(&Value::Bytes(vec![0; 16])),
            "\"<16 bytes of binary data>\""
        );
        assert_eq!(show(&Value::Null), "nil");
        assert_eq!(show(&Value::Text("x".into())), "\"x\"");
    }
}
