//! Collecting the statements a block ran, so they can be `EXPLAIN`ed (Rails'
//! `ExplainRegistry`). The registry is a value you create and attach to a `Db`
//! with [`Db::collect_explainable`]; there is no ambient one.

use std::sync::Mutex;

use crate::types::Value;

use super::StatementEvent;

/// A statement as the explain subscriber sees it (Rails' `sql.active_record`
/// payload).
#[derive(Clone, Debug)]
pub struct ExplainPayload<'a> {
    /// The payload name (`"SQL"`, `"SCHEMA"`, `"EXPLAIN"`, a model's load name).
    pub name: Option<&'a str>,
    /// The SQL text.
    pub sql: &'a str,
    /// The bound values.
    pub binds: &'a [Value],
    /// The statement raised.
    pub failed: bool,
}

/// Names whose statements are never collected.
pub const IGNORED_NAMES: [&str; 2] = ["SCHEMA", "EXPLAIN"];

/// The statements collected since [`ExplainRegistry::start`], each with its binds.
#[derive(Debug, Default)]
pub struct ExplainRegistry {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    collect: bool,
    queries: Vec<(String, Vec<Value>)>,
}

impl ExplainRegistry {
    /// A registry that is not collecting yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    /// Switch collecting on or off, keeping what was collected.
    pub fn set_collect(&self, on: bool) {
        self.state().collect = on;
    }

    /// Whether statements are being collected.
    #[must_use]
    pub fn is_collecting(&self) -> bool {
        self.state().collect
    }

    /// Stop collecting and forget what was collected.
    pub fn reset(&self) {
        let mut st = self.state();
        st.collect = false;
        st.queries.clear();
    }

    /// The collected `(sql, binds)` pairs, oldest first.
    #[must_use]
    pub fn queries(&self) -> Vec<(String, Vec<Value>)> {
        self.state().queries.clone()
    }

    /// Offer a finished statement: it is kept when collecting, it did not fail, its
    /// name is not [`IGNORED_NAMES`] and it is a `WITH`/`SELECT`/`UPDATE`/`DELETE`/
    /// `INSERT` (after optional whitespace and a leading `/* comment */`).
    pub fn finish(&self, payload: &ExplainPayload<'_>) {
        let mut st = self.state();
        if st.collect && !ignored(payload) {
            st.queries
                .push((payload.sql.to_owned(), payload.binds.to_vec()));
        }
    }

    pub(super) fn finish_event(&self, event: &StatementEvent<'_>) {
        self.finish(&ExplainPayload {
            name: Some("SQL"),
            sql: event.sql(),
            binds: event.binds(),
            failed: event.error().is_some(),
        });
    }
}

fn ignored(p: &ExplainPayload<'_>) -> bool {
    p.failed || p.name.is_some_and(|n| IGNORED_NAMES.contains(&n)) || !explainable(p.sql)
}

/// `\A\s*(/\*.*\*/)?\s*(with|select|update|delete|insert)\b`, case-insensitive.
#[must_use]
pub fn explainable(sql: &str) -> bool {
    let mut rest = sql.trim_start();
    if rest.starts_with("/*") {
        let line_end = rest.find('\n').unwrap_or(rest.len());
        if let Some(end) = rest[..line_end].rfind("*/") {
            rest = rest[end + 2..].trim_start();
        }
    }
    ["with", "select", "update", "delete", "insert"]
        .iter()
        .any(|k| {
            rest.len() >= k.len()
                && rest.is_char_boundary(k.len())
                && rest[..k.len()].eq_ignore_ascii_case(k)
                && !rest[k.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
}

/// One bound value of an explained statement with its name (Rails' `[["name", "honda"]]`).
#[derive(Clone, Debug, PartialEq)]
pub struct ExplainBind {
    /// The bind's name: the column or `LIMIT`; `$1`, `$2`, .. when only the position is known.
    pub name: String,
    /// The bound value.
    pub value: Value,
}

impl ExplainBind {
    /// A named bind.
    pub fn new(name: impl Into<String>, value: Value) -> Self {
        Self {
            name: name.into(),
            value,
        }
    }
}

/// A bound value as Ruby's `inspect` writes it: `1`, `"honda"`, `nil`, `true`.
fn inspect(value: &Value) -> String {
    match value {
        Value::Null => "nil".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::I16(n) => n.to_string(),
        Value::I32(n) => n.to_string(),
        Value::I64(n) => n.to_string(),
        Value::F32(n) => n.to_string(),
        Value::F64(n) => n.to_string(),
        Value::Text(t) => format!("{t:?}"),
        other => format!("{other:?}"),
    }
}

/// `[["name", value], ..]`, the binds as Rails' `exec_explain` prints them after the SQL.
#[must_use]
#[doc(hidden)]
pub fn inspect_binds(binds: &[ExplainBind]) -> String {
    let items: Vec<String> = binds
        .iter()
        .map(|b| format!("[{:?}, {}]", b.name, inspect(&b.value)))
        .collect();
    format!("[{}]", items.join(", "))
}

/// `exec_explain(queries)` (Rails `ActiveRecord::Explain`): one `EXPLAIN for: <sql> [binds]`
/// (PostgreSQL: `EXPLAIN <sql> [binds]`, the adapter's `build_explain_clause`)
/// header per statement, a newline and the plan `plan` gives for it, the entries joined by a
/// newline. A statement with no binds prints no bind list.
pub fn exec_explain(
    dialect: super::Dialect,
    queries: &[(String, Vec<ExplainBind>)],
    mut plan: impl FnMut(&str, &[ExplainBind]) -> String,
) -> String {
    queries
        .iter()
        .map(|(sql, binds)| {
            let clause = match dialect {
                super::Dialect::Sqlite => "EXPLAIN for:",
                _ => "EXPLAIN",
            };
            let mut entry = format!("{clause} {sql}");
            if !binds.is_empty() {
                entry.push(' ');
                entry.push_str(&inspect_binds(binds));
            }
            entry.push('\n');
            entry.push_str(&plan(sql, binds));
            entry
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// PostgreSQL's plan as Rails' `ExplainPrettyPrinter` writes it: the header centred over a dash
/// rule as wide as the longest line plus two, every plan line indented by one space, and an
/// `(N rows)` footer.
#[must_use]
pub fn pretty_plan(header: &str, lines: &[String]) -> String {
    let width = lines
        .iter()
        .map(|l| l.chars().count())
        .chain(std::iter::once(header.chars().count()))
        .max()
        .unwrap_or(0)
        + 2;
    // Ruby's `String#center`: the odd pad goes to the right.
    let pad = width - header.chars().count();
    let left = pad / 2;
    let mut out = format!("{}{header}\n", " ".repeat(left));
    out = format!("{}\n", out.trim_end());
    out.push_str(&"-".repeat(width));
    out.push('\n');
    for line in lines {
        out.push(' ');
        out.push_str(line);
        out.push('\n');
    }
    let label = if lines.len() == 1 { "row" } else { "rows" };
    out.push_str(&format!("({} {label})\n", lines.len()));
    out
}

#[cfg(test)]
mod pretty_tests {
    use super::pretty_plan;

    #[test]
    fn one_row() {
        // Ruby: "QUERY PLAN".center(12) is " QUERY PLAN ", stripped on the right.
        assert_eq!(
            pretty_plan("QUERY PLAN", &["x".to_owned()]),
            " QUERY PLAN\n------------\n x\n(1 row)\n"
        );
    }

    #[test]
    fn two_rows_widest_line_sets_the_rule() {
        let lines = ["Seq Scan on t".to_owned(), "  Filter: (a = 1)".to_owned()];
        assert_eq!(
            pretty_plan("QUERY PLAN", &lines),
            "    QUERY PLAN\n-------------------\n Seq Scan on t\n   Filter: (a = 1)\n(2 rows)\n"
        );
    }
}
