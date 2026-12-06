//! DELETE and UPDATE (with RETURNING) for loco-orm's own writer (arch-sql-writer §2.5,
//! step S2). INSERT stays on legacy until S5. Byte- and bind-identical to `legacy`.
#![allow(dead_code)] // routed from mod.rs

use super::dialect::{Postgres, SqlDialect, Sqlite};
use super::expr::{expr, list_w, table_ref, W};
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::{DeleteAst, Statement, UpdateAst};
use crate::error::Dialect;

type Out<T> = std::result::Result<T, W>;

/// ` RETURNING "a", "b"`, nothing for an empty list.
fn returning<S: Sink>(out: &mut S, columns: &[&'static str]) {
    if !columns.is_empty() {
        out.push(" RETURNING ");
        out.idents(columns);
    }
}

fn update_into<D: SqlDialect, S: Sink>(ast: &UpdateAst, out: &mut S) -> Out<()> {
    out.push("UPDATE ");
    table_ref(out, ast.table);
    out.push(" SET ");
    list_w(out, &ast.sets, |o, (column, value)| {
        o.ident(column);
        o.push(" = ");
        expr::<D, S>(value, o)
    })?;
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        expr::<D, S>(filter, out)?;
    }
    returning(out, &ast.returning);
    Ok(())
}

fn delete_into<D: SqlDialect, S: Sink>(ast: &DeleteAst, out: &mut S) -> Out<()> {
    out.push("DELETE FROM ");
    table_ref(out, ast.table);
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        expr::<D, S>(filter, out)?;
    }
    Ok(())
}

fn finish<D: SqlDialect>(f: impl FnOnce(&mut SqlBuf<D>) -> Out<()>) -> Out<Statement> {
    let mut out = SqlBuf::<D>::with_capacity(96, 4);
    f(&mut out)?;
    Ok(out.finish())
}

/// Render an `UPDATE`.
pub(crate) fn update(ast: &UpdateAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| update_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| update_into::<Postgres, _>(ast, o)),
    }
}

/// Render a `DELETE`.
pub(crate) fn delete(ast: &DeleteAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| delete_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| delete_into::<Postgres, _>(ast, o)),
    }
}
