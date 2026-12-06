//! Turns Loco's AST into SQL text and binds. During the SQL-writer port (D142) every entry
//! still renders through `legacy` (sea-query); `dual` compares the two when the `dual-render` feature is on.

#[cfg(not(feature = "legacy-render"))]
compile_error!(
    "loco-orm: the `legacy-render` feature is required until the SQL writer is ported (D142)"
);

pub mod ddl;
pub(crate) mod dialect;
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

/// A ported writer with legacy as the fallback for what it does not port yet (and, with
/// `dual-render`, as the comparison).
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
}

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    routed!(
        "select",
        dialect,
        ast,
        select::select(ast, dialect),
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

/// Render an `INSERT … SELECT`. The head is the new writer; the SELECT part is rendered by
/// legacy until S3 lands (the fallback is logged), then spliced in: a plain select whose
/// expression count matches `columns`. Anything else (compound, `WITH`, derived `FROM`, a
/// count mismatch that legacy reports) is legacy's whole result.
pub fn insert_select(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    insert_select_with(table, columns, select, dialect, true)
}

/// [`insert_select`] without the fallback log, so a differential test does not fill it.
#[cfg(test)]
pub(crate) fn insert_select_quiet(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    insert_select_with(table, columns, select, dialect, false)
}

fn insert_select_with(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
    log: bool,
) -> Result<Statement> {
    let plain = select.set_ops.is_empty()
        && select.from.is_none()
        && select.ctes.is_empty()
        && columns.len() == select.columns.len().max(1);
    #[cfg(any(test, feature = "dual-render"))]
    if log {
        dual::fallback(
            "insert_select",
            dialect,
            if plain {
                "select part"
            } else {
                "whole statement"
            },
        );
    }
    #[cfg(not(any(test, feature = "dual-render")))]
    let _ = log;
    if !plain {
        return legacy::insert_select(table, columns, select, dialect);
    }
    // S3: replace `legacy::select` with the new SELECT writer.
    let ours = legacy::select(select, dialect)
        .map(|rendered| dml::insert_select(table, columns, rendered, dialect));
    #[cfg(any(test, feature = "dual-render"))]
    dual::check(
        "insert_select",
        dialect,
        &(table, columns, select),
        &ours,
        || legacy::insert_select(table, columns, select, dialect),
    )?;
    ours
}
