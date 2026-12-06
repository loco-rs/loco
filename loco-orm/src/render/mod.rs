//! Turns Loco's AST into SQL text and binds. During the SQL-writer port (D142) every entry
//! still renders through `legacy` (sea-query); `dual` compares the two when the `dual-render` feature is on.

#[cfg(not(feature = "legacy-render"))]
compile_error!(
    "loco-orm: the `legacy-render` feature is required until the SQL writer is ported (D142)"
);

pub mod ddl;
pub(crate) mod dialect;
mod compound;
mod dml;
#[cfg(any(test, feature = "dual-render"))]
mod dual;
mod expr;
#[cfg(feature = "legacy-render")]
mod legacy;
pub mod reflect;
mod select;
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

/// Compare the ported writer, rendered in `select::compat` mode (notes the way legacy writes
/// them), with legacy. Goes away with legacy at S7.
#[cfg(any(test, feature = "dual-render"))]
macro_rules! compare {
    ($name:literal, $dialect:expr, $ast:expr, $ported:expr, $legacy:expr) => {{
        match $ported {
            Ok(statement) => dual::check($name, $dialect, &$ast, &Ok(statement), || $legacy)?,
            Err(expr::W::Fail(error)) => {
                dual::check($name, $dialect, &$ast, &Err(error), || $legacy)?;
            }
            Err(expr::W::NotPorted(_)) => {}
        }
    }};
}

/// A ported writer with legacy as the fallback for what it does not port yet (and, with
/// `dual-render`, as the comparison). The six-argument form compares `$compat` (the writer with
/// notes the way legacy writes them, D166.x) instead of the result; it goes away with legacy at
/// S7, with `compare!`.
macro_rules! routed {
    ($name:literal, $dialect:expr, $ast:expr, $ported:expr, $legacy:expr) => {{
        match $ported {
            Ok(statement) => {
                let ours = Ok(statement);
                #[cfg(any(test, feature = "dual-render"))]
                dual::check($name, $dialect, &$ast, &ours, || $legacy)?;
                ours
            }
            Err(expr::W::Fail(error)) => {
                let ours = Err(error);
                #[cfg(any(test, feature = "dual-render"))]
                dual::check($name, $dialect, &$ast, &ours, || $legacy)?;
                ours
            }
            // Legacy is the result: it runs once, and there is nothing to compare.
            Err(expr::W::NotPorted(_what)) => {
                #[cfg(any(test, feature = "dual-render"))]
                dual::fallback($name, $dialect, _what);
                $legacy
            }
        }
    }};
    ($name:literal, $dialect:expr, $ast:expr, $ported:expr, $compat:expr, $legacy:expr) => {{
        match $ported {
            Ok(statement) => {
                let ours = Ok(statement);
                #[cfg(any(test, feature = "dual-render"))]
                compare!($name, $dialect, $ast, $compat, $legacy);
                ours
            }
            Err(expr::W::Fail(error)) => {
                let ours = Err(error);
                #[cfg(any(test, feature = "dual-render"))]
                compare!($name, $dialect, $ast, $compat, $legacy);
                ours
            }
            Err(expr::W::NotPorted(_what)) => {
                #[cfg(any(test, feature = "dual-render"))]
                dual::fallback($name, $dialect, _what);
                $legacy
            }
        }
    }};
}

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    routed!(
        "select",
        dialect,
        ast,
        select::select(ast, dialect),
        select::select_legacy_notes(ast, dialect),
        legacy::select(ast, dialect)
    )
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    routed!(
        "insert",
        dialect,
        ast,
        dml::insert(ast, dialect),
        legacy::insert(ast, dialect)
    )
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement> {
    routed!(
        "update",
        dialect,
        ast,
        dml::update(ast, dialect),
        legacy::update(ast, dialect)
    )
}

/// Render a `DELETE`.
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Result<Statement> {
    routed!(
        "delete",
        dialect,
        ast,
        dml::delete(ast, dialect),
        legacy::delete(ast, dialect)
    )
}

/// Render an `INSERT … SELECT`: the head and the SELECT are one writer (the SELECT may be
/// compound or carry a `WITH`; a count mismatch is the error legacy reported).
pub fn insert_select(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    routed!(
        "insert_select",
        dialect,
        &(table, columns, select),
        dml::insert_select(table, columns, select, dialect),
        dml::insert_select_legacy_notes(table, columns, select, dialect),
        legacy::insert_select(table, columns, select, dialect)
    )
}
