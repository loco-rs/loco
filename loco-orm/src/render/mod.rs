//! Turns Loco's AST into SQL text and binds. During the SQL-writer port (D142) every entry
//! still renders through `legacy` (sea-query); `dual` compares the two when the `dual-render` feature is on.

#[cfg(not(feature = "legacy-render"))]
compile_error!(
    "loco-orm: the `legacy-render` feature is required until the SQL writer is ported (D142)"
);

pub mod ddl;
pub(crate) mod dialect;
#[cfg(any(test, feature = "dual-render"))]
mod dual;
#[cfg(feature = "legacy-render")]
mod legacy;
pub mod reflect;
pub mod reflect_table;
pub(crate) mod sql;

use crate::ast::{DeleteAst, InsertAst, SelectAst, Statement, UpdateAst};
use crate::error::{Dialect, Result};

/// Run `legacy` and, with `dual-render` (or in this crate's own tests), compare it with a second legacy rendering (sanity check
/// of the harness until a ported writer exists).
macro_rules! entry {
    ($name:literal, $dialect:expr, $ast:expr, $legacy:expr) => {{
        let ours = $legacy;
        #[cfg(any(test, feature = "dual-render"))]
        dual::check($name, $dialect, &$ast, &ours, || $legacy)?;
        ours
    }};
}

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    entry!("select", dialect, ast, legacy::select(ast, dialect))
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    entry!("insert", dialect, ast, legacy::insert(ast, dialect))
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement> {
    entry!("update", dialect, ast, legacy::update(ast, dialect))
}

/// Render a `DELETE`.
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Result<Statement> {
    entry!("delete", dialect, ast, legacy::delete(ast, dialect))
}

/// Render an `INSERT … SELECT`.
pub fn insert_select(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    entry!(
        "insert_select",
        dialect,
        (table, columns, select),
        legacy::insert_select(table, columns, select, dialect)
    )
}
