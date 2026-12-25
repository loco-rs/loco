//! The select list of an ordered read, in the table's own column order.
//!
//! `#[model]` puts the columns it adds itself (`belongs_to` keys, counters, timestamps) after the
//! struct's fields, and a column added by a later migration stands last in the table wherever its
//! field is. PostgreSQL hands a sort the stored row as it is when the list names the table's columns
//! in the table's order, and builds a new row for every row it reads when it does not. So an ordered
//! read of whole records names them in that order, and [`Row`] maps the positions back.
//!
//! The order comes with the first answer: PostgreSQL says which column of which table each value is
//! from. It is kept per pool. A table changed since then costs speed only: the values are read with
//! the same map their list was written with.

use std::sync::Arc;

use crate::ast::{Node, SelectAst, StatementKind};
use crate::driver::Row;
use crate::error::Dialect;
use crate::exec::{Executor, Hooks};

/// For each column of the list as built, its position in the list as sent; empty when they agree.
pub(crate) type Positions = Arc<[usize]>;

/// How the list of one read was written.
pub(crate) enum Listed {
    /// As built.
    Built,
    /// As built; the first row will tell the table's order.
    Unknown(Arc<Hooks>, Key),
    /// In the table's order.
    Table(Positions),
}

/// The model and the table a list was built for.
pub(crate) type Key = (&'static str, &'static str);

/// Write the select list in the table's order, where that helps and the order is known.
pub(crate) fn in_table_order<E: Executor>(ast: &mut SelectAst, db: &E) -> Listed {
    if db.dialect() != Dialect::Postgres || !sorts_whole_rows(ast) {
        return Listed::Built;
    }
    let (Some(hooks), Some(model)) = (db.__hooks(), ast.model) else {
        return Listed::Built;
    };
    let key = (model, ast.table);
    let Some(positions) = hooks.column_positions(key) else {
        return Listed::Unknown(Arc::clone(hooks), key);
    };
    if positions.len() != ast.columns.len() {
        return Listed::Built;
    }
    let mut list: Vec<_> = positions
        .iter()
        .copied()
        .zip(std::mem::take(&mut ast.columns))
        .collect();
    list.sort_unstable_by_key(|(position, _)| *position);
    ast.columns = list.into_iter().map(|(_, column)| column).collect();
    Listed::Table(positions)
}

/// An ordered read of plain columns of one table, in which nothing counts on their positions
/// (`UNION` does, and an order written as text may: `ORDER BY 1`).
fn sorts_whole_rows(ast: &SelectAst) -> bool {
    ast.kind == StatementKind::Load
        && !ast.order.is_empty()
        && ast.columns.len() > 1
        && ast.set_ops.is_empty()
        && ast.from.is_none()
        && ast
            .order
            .iter()
            .all(|term| !matches!(term.expr, Node::Fragment { .. } | Node::Bind(_)))
        && ast
            .columns
            .iter()
            .all(|column| matches!(column, Node::Column { table, .. } if *table == ast.table))
}

impl Listed {
    /// The row with its positions mapped back to the list as built.
    pub(crate) fn row(&mut self, row: Row) -> Row {
        match self {
            Self::Built => row,
            Self::Table(positions) => row.listed(Arc::clone(positions)),
            Self::Unknown(hooks, key) => {
                if let Some(numbers) = row.table_column_numbers() {
                    hooks.keep_column_positions(*key, positions(&numbers));
                }
                *self = Self::Built;
                row
            }
        }
    }

    /// [`Listed::row`] for every row of an answer.
    pub(crate) fn rows(mut self, rows: Vec<Row>) -> Vec<Row> {
        if matches!(self, Self::Built) {
            return rows;
        }
        rows.into_iter().map(|row| self.row(row)).collect()
    }
}

/// The position of each column once the list is sorted by the table's column `numbers`; empty when
/// it is sorted already, or names a column twice.
fn positions(numbers: &[i16]) -> Positions {
    let mut seen = std::collections::HashSet::new();
    if numbers.is_sorted() || !numbers.iter().all(|number| seen.insert(number)) {
        return Arc::default();
    }
    numbers
        .iter()
        .map(|number| numbers.iter().filter(|other| *other < number).count())
        .collect()
}
