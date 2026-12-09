//! Turns Loco's AST into SQL text and binds: Loco's own SQL writer (D142), with no third-party
//! SQL builder behind it.

mod compound;
pub mod ddl;
pub(crate) mod dialect;
mod dml;
mod expr;
pub mod reflect;
pub(crate) mod select;
#[cfg(test)]
mod snap;
pub(crate) mod sql;

use crate::ast::{DeleteAst, InsertAst, SelectAst, Statement, UpdateAst, UpdateFromAst};
use crate::error::{Dialect, Result};

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    let mut statement = select::select(ast, dialect)?;
    statement.label = ast.model.map(|m| crate::ast::Label::new(m, ast.kind));
    Ok(statement)
}

/// Render a `SELECT` with literals in place of its placeholders (Rails `to_sql`).
pub fn select_inline(ast: &SelectAst, dialect: Dialect) -> Result<String> {
    select::select_inline(ast, dialect)
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    dml::insert(ast, dialect)
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement> {
    dml::update(ast, dialect)
}

/// Render an `UPDATE .. FROM` over joins.
pub fn update_from(ast: &UpdateFromAst, dialect: Dialect) -> Result<Statement> {
    dml::update_from(ast, dialect)
}

/// Render a `DELETE`.
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Result<Statement> {
    dml::delete(ast, dialect)
}

/// Render an `INSERT … SELECT`: the head and the SELECT are one writer (the SELECT may be
/// compound or carry a `WITH`; a count mismatch is a configuration error).
pub fn insert_select(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    dml::insert_select(table, columns, select, dialect)
}
