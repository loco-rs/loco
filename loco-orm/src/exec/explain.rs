//! Collecting the statements a block ran, so they can be `EXPLAIN`ed (Rails'
//! `ExplainRegistry`). The registry is a value you create and attach to a `Db`
//! with [`Db::collect_explainable`]; there is no ambient one.

use std::sync::{Arc, Mutex};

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
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    /// Start collecting.
    pub fn start(&self) {
        self.state().collect = true;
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
    ["with", "select", "update", "delete", "insert"].iter().any(|k| {
        rest.len() >= k.len()
            && rest.is_char_boundary(k.len())
            && rest[..k.len()].eq_ignore_ascii_case(k)
            && !rest[k.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}
