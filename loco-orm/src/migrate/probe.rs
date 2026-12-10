//! Live reads for a migration body (Rails `column_exists?` / `index_exists?` inside
//! `change_table`, D2011).
//!
//! A migration body only records operations (§10.1), so it cannot await a query. The
//! runner records it twice instead: a discovery pass in which every probe answers
//! `false` and notes the table it asked about, then, after reading those tables from the
//! connection, a second pass in which the probes answer from what was read. A migration
//! body is already a pure function (`down` and `status` record it again), so the second
//! recording asks the same questions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use super::names::TableNames;

/// The columns and indexes of one table, as read from the connection.
#[derive(Clone, Debug, Default)]
pub(super) struct TableState {
    pub columns: BTreeSet<String>,
    pub indexes: Vec<Vec<String>>,
}

#[derive(Debug, Default)]
struct State {
    names: TableNames,
    /// `None` is the discovery pass (and every recording made without a connection).
    live: Option<BTreeMap<String, TableState>>,
    wanted: BTreeSet<String>,
}

/// The handle a `Schema` and its `TableBuilder`s share.
#[derive(Clone, Debug, Default)]
pub(super) struct Probe(Arc<Mutex<State>>);

impl Probe {
    /// The discovery pass: probes answer `false` and remember the table.
    pub(super) fn discovering(names: &TableNames) -> Self {
        Self(Arc::new(Mutex::new(State {
            names: names.clone(),
            ..State::default()
        })))
    }

    /// The second pass: probes answer from `live`, keyed by the real (affixed) table name.
    pub(super) fn answering(names: &TableNames, live: BTreeMap<String, TableState>) -> Self {
        Self(Arc::new(Mutex::new(State {
            names: names.clone(),
            live: Some(live),
            wanted: BTreeSet::new(),
        })))
    }

    /// The real names of the tables the body asked about.
    pub(super) fn wanted(&self) -> Vec<String> {
        let state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.wanted.iter().cloned().collect()
    }

    fn with_table<T>(&self, table: &str, f: impl FnOnce(Option<&TableState>) -> T) -> T {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let real = state.names.table(table);
        match &state.live {
            None => {
                state.wanted.insert(real);
                f(None)
            }
            Some(live) => f(live.get(&real)),
        }
    }

    /// The live columns of `table`; `None` while discovering or when it does not exist.
    pub(super) fn columns(&self, table: &str) -> Option<BTreeSet<String>> {
        self.with_table(table, |t| t.map(|t| t.columns.clone()))
    }

    /// The live indexes of `table`, as their column lists.
    pub(super) fn indexes(&self, table: &str) -> Option<Vec<Vec<String>>> {
        self.with_table(table, |t| t.map(|t| t.indexes.clone()))
    }
}
