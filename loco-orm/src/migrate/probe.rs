//! Live reads for a migration body (Rails `column_exists?` / `index_exists?` inside
//! `change_table`).
//!
//! A migration body only records operations, so it cannot await a query. The
//! runner records it twice instead: a discovery pass in which every probe answers
//! `false` and notes the table it asked about, then, after reading those tables from the
//! connection, a second pass in which the probes answer from what was read. A migration
//! body is already a pure function (`down` and `status` record it again), so the second
//! recording asks the same questions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::ast::ddl::{ForeignKeyDef, IndexDef};

use super::catalog::index_name;
use super::names::TableNames;
use super::reflect::DbIndex;

/// The columns, indexes, foreign keys and check constraints of one table, as read from
/// the connection.
#[derive(Clone, Debug, Default)]
pub(super) struct TableState {
    pub columns: BTreeSet<String>,
    pub indexes: Vec<DbIndex>,
    pub foreign_keys: Vec<ForeignKeyDef>,
    pub checks: Vec<String>,
}

impl TableState {
    /// Whether `with` says yes to an index on exactly these columns.
    pub(super) fn index_on(&self, columns: &[String], with: impl Fn(&DbIndex) -> bool) -> bool {
        let mut indexes = self.indexes.iter();
        indexes.any(|index| index.columns == columns && with(index))
    }
}

/// The index a migration records, as the database will report it.
fn made(index: &IndexDef) -> DbIndex {
    DbIndex {
        name: index.name.clone(),
        table: index.table.clone(),
        columns: index.columns.clone(),
        expressions: index.expression.iter().cloned().collect(),
        unique: index.unique,
        where_clause: index.where_.clone(),
        comment: index.comment.clone(),
        using: index.using.clone(),
        desc: index.desc.clone(),
        order: index.order_text.clone(),
        opclass: index.opclass.clone(),
        nulls_not_distinct: index.nulls_not_distinct,
        include: index.include.clone(),
        valid: true,
    }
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
    /// The live schema's state of `table`, or `None` while the answer is not known yet.
    pub(super) fn state(&self, table: &str) -> Option<TableState> {
        Some(TableState {
            columns: self.columns(table)?,
            indexes: self.indexes(table)?,
            foreign_keys: self.foreign_keys(table)?,
            checks: self.checks(table)?,
        })
    }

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
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .wanted
            .iter()
            .cloned()
            .collect()
    }

    #[allow(
        clippy::significant_drop_tightening,
        reason = "`f` borrows the state, so the lock stays held"
    )]
    fn with_table<T>(&self, table: &str, f: impl FnOnce(Option<&TableState>) -> T) -> T {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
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

    /// The real (affixed) name of `table`.
    pub(super) fn real(&self, table: &str) -> String {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .names
            .table(table)
    }

    /// The live foreign keys of `table`.
    pub(super) fn foreign_keys(&self, table: &str) -> Option<Vec<ForeignKeyDef>> {
        self.with_table(table, |t| t.map(|t| t.foreign_keys.clone()))
    }

    /// The live check constraint names of `table`.
    pub(super) fn checks(&self, table: &str) -> Option<Vec<String>> {
        self.with_table(table, |t| t.map(|t| t.checks.clone()))
    }

    /// The live indexes of `table`.
    pub(super) fn indexes(&self, table: &str) -> Option<Vec<DbIndex>> {
        self.with_table(table, |t| t.map(|t| t.indexes.clone()))
    }
}

/// What `ops` (a migration's operations so far, names not yet affixed) do to `table`,
/// starting from `seed`, the live table (`None`: there is none). Only the effects a probe
/// can ask about: the table existing, its columns and its indexes. Operations
/// restricted to one dialect are skipped, since the dialect is not known while recording.
pub(super) fn effect(
    table: &str,
    seed: impl Fn(&str) -> Option<TableState>,
    ops: &[super::schema::Op],
) -> Option<TableState> {
    fold(table, &seed, ops)
}

fn fold(
    table: &str,
    seed: &dyn Fn(&str) -> Option<TableState>,
    ops: &[super::schema::Op],
) -> Option<TableState> {
    let mut state = seed(table);
    for (at, op) in ops.iter().enumerate() {
        if op.only.is_some() {
            continue;
        }
        for step in &op.steps {
            step_effect(table, seed, &ops[..at], step, &mut state);
        }
    }
    state
}

fn step_effect(
    table: &str,
    seed: &dyn Fn(&str) -> Option<TableState>,
    before: &[super::schema::Op],
    step: &crate::migrate::DdlOp,
    state: &mut Option<TableState>,
) {
    use crate::migrate::DdlOp as D;
    match step {
        D::CreateTable { .. }
        | D::DropTable { .. }
        | D::DropTableCascade { .. }
        | D::RenameTable { .. } => table_effect(table, seed, before, step, state),
        D::AddColumn { .. } | D::RemoveColumn { .. } | D::RenameColumn { .. } => {
            if let Some(s) = state {
                column_effect(table, step, s);
            }
        }
        D::AddIndex(_)
        | D::RemoveIndex(_)
        | D::RenameIndex { .. }
        | D::RenameIndexTo { .. }
        | D::AddCheck { .. }
        | D::RemoveCheck { .. } => {
            if let Some(s) = state {
                index_effect(table, step, s);
            }
        }
        D::AddForeignKey(_) | D::RemoveForeignKey(_) => {
            if let Some(s) = state {
                foreign_key_effect(table, step, s);
            }
        }
        D::Bulk { ops, .. } => {
            for inner in ops {
                step_effect(table, seed, before, inner, state);
            }
        }
        _ => {}
    }
}

/// `step_effect` for the operations that create, drop or rename a table.
fn table_effect(
    table: &str,
    seed: &dyn Fn(&str) -> Option<TableState>,
    before: &[super::schema::Op],
    step: &crate::migrate::DdlOp,
    state: &mut Option<TableState>,
) {
    use crate::migrate::DdlOp as D;
    match step {
        D::CreateTable { def, indexes, cond } if def.name == table => {
            if !(cond.skip && state.is_some()) {
                *state = Some(TableState {
                    columns: def.columns.iter().map(|c| c.name.clone()).collect(),
                    indexes: indexes.iter().map(made).collect(),
                    foreign_keys: def.foreign_keys.clone(),
                    checks: def.checks.iter().map(|c| c.name.clone()).collect(),
                });
            }
        }
        D::DropTable { name, .. } | D::DropTableCascade { name } if name == table => *state = None,
        D::RenameTable { from, to } if from == table => {
            let _ = to;
            *state = None;
        }
        D::RenameTable { from, to } if to == table => *state = fold(from, seed, before),
        _ => {}
    }
}

/// `step_effect` for the column operations, on a table that exists.
fn column_effect(table: &str, step: &crate::migrate::DdlOp, s: &mut TableState) {
    use crate::migrate::DdlOp as D;
    match step {
        D::AddColumn {
            table: t, column, ..
        } if t == table => {
            s.columns.insert(column.name.clone());
        }
        D::RemoveColumn { table: t, name, .. } if t == table => {
            s.columns.remove(name);
            s.indexes.retain(|index| !index.columns.contains(name));
            s.foreign_keys.retain(|k| !k.columns.contains(name));
        }
        D::RenameColumn { table: t, from, to } if t == table => {
            if s.columns.remove(from) {
                s.columns.insert(to.clone());
            }
            for index in &mut s.indexes {
                // A derived name follows the column.
                let derived = index.name == index_name(table, &index.columns, None);
                for column in index.columns.iter_mut().filter(|c| *c == from) {
                    column.clone_from(to);
                }
                if derived {
                    index.name = index_name(table, &index.columns, None);
                }
            }
        }
        _ => {}
    }
}

/// `step_effect` for the index and check operations, on a table that exists.
fn index_effect(table: &str, step: &crate::migrate::DdlOp, s: &mut TableState) {
    use crate::migrate::DdlOp as D;
    match step {
        D::AddIndex(i) if i.table == table => {
            s.indexes.push(made(i));
        }
        D::RemoveIndex(i) if i.table == table => {
            let named = s.indexes.iter().position(|held| held.name == i.name);
            let on = |held: &DbIndex| !i.named && held.columns == i.columns;
            if let Some(at) = named.or_else(|| s.indexes.iter().position(on)) {
                s.indexes.remove(at);
            }
        }
        D::RenameIndex { from, to } if to.table == table => {
            if let Some(held) = s.indexes.iter_mut().find(|held| held.name == *from) {
                held.name.clone_from(&to.name);
            }
        }
        D::RenameIndexTo { table: t, from, to } if t == table => {
            if let Some(held) = s.indexes.iter_mut().find(|held| held.name == *from) {
                held.name.clone_from(to);
            }
        }
        D::AddCheck { table: t, check } if t == table => {
            s.checks.push(check.name.clone());
        }
        D::RemoveCheck { table: t, check } if t == table => {
            s.checks.retain(|n| *n != check.name);
        }
        _ => {}
    }
}

/// `step_effect` for the foreign key operations, on a table that exists.
fn foreign_key_effect(table: &str, step: &crate::migrate::DdlOp, s: &mut TableState) {
    use crate::migrate::DdlOp as D;
    match step {
        D::AddForeignKey(f) if f.table == table => {
            s.foreign_keys.push(f.clone());
        }
        D::RemoveForeignKey(f) if f.table == table => {
            let at = super::catalog::find_foreign_key(&s.foreign_keys, f);
            if let Some(at) = at {
                s.foreign_keys.remove(at);
            }
        }
        _ => {}
    }
}
