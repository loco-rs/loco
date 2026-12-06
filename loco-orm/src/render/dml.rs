//! INSERT (multi-row, `DEFAULT VALUES`, `ON CONFLICT`), `INSERT .. SELECT`, UPDATE and DELETE
//! (with RETURNING) for loco-orm's own writer (arch-sql-writer §2.5, steps S2 and S5).
//! Byte- and bind-identical to `legacy`, quirks included (Q1, Q2, Q9).
#![allow(dead_code)] // routed from mod.rs

use super::dialect::{Postgres, SqlDialect, Sqlite};
use super::expr::{expr, list_w, table_ref, W};
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::{ConflictAction, ConflictAst, DeleteAst, InsertAst, Statement, UpdateAst};
use crate::error::{Dialect, Error};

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

/// `ON CONFLICT [(target)] [WHERE p] DO NOTHING | DO UPDATE SET .. [WHERE f]`. Q1: with no
/// target sea-query wrote `ON CONFLICT ` and then ` DO NOTHING`, two spaces.
fn on_conflict<D: SqlDialect, S: Sink>(conflict: &ConflictAst, out: &mut S) -> Out<()> {
    out.push(" ON CONFLICT ");
    if !conflict.target.is_empty() {
        out.push_char('(');
        out.idents(&conflict.target);
        out.push_char(')');
    }
    if let Some(predicate) = &conflict.target_where {
        out.push(" WHERE ");
        expr::<D, S>(predicate, out)?;
    }
    match &conflict.action {
        ConflictAction::Nothing => out.push(" DO NOTHING"),
        ConflictAction::Update { sets, filter } => {
            out.push(" DO UPDATE SET ");
            list_w(out, sets, |o, (column, value)| {
                o.ident(column);
                o.push(" = ");
                expr::<D, S>(value, o)
            })?;
            if let Some(filter) = filter {
                out.push(" WHERE ");
                expr::<D, S>(filter, out)?;
            }
        }
    }
    Ok(())
}

fn insert_into<D: SqlDialect, S: Sink>(ast: &InsertAst, out: &mut S) -> Out<()> {
    out.push("INSERT INTO ");
    table_ref(out, ast.table);
    if ast.columns.is_empty() {
        // Q2: `DEFAULT VALUES` in both dialects (legacy patched PostgreSQL's
        // `VALUES (DEFAULT)`); the rows of an insert with no columns are ignored.
        out.push(" DEFAULT VALUES");
    } else {
        out.push(" (");
        out.idents(&ast.columns);
        out.push(")");
        if !ast.rows.is_empty() {
            out.push(" VALUES ");
            for (i, row) in ast.rows.iter().enumerate() {
                if i > 0 {
                    out.push(", ");
                }
                out.push_char('(');
                for (j, bind) in row.iter().enumerate() {
                    if j > 0 {
                        out.push(", ");
                    }
                    out.bind(bind)?;
                }
                out.push_char(')');
                if row.len() != ast.columns.len() {
                    return Err(W::Fail(Error::Configuration(
                        "cannot build INSERT: columns and values length mismatch".into(),
                    )));
                }
            }
        }
    }
    if let Some(conflict) = &ast.conflict {
        on_conflict::<D, S>(conflict, out)?;
    }
    returning(out, &ast.returning);
    Ok(())
}

/// Render an `INSERT`.
pub(crate) fn insert(ast: &InsertAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| insert_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| insert_into::<Postgres, _>(ast, o)),
    }
}

fn insert_select_head<D: SqlDialect>(
    table: &str,
    columns: &[&'static str],
    select_len: usize,
) -> Statement {
    let mut out = SqlBuf::<D>::with_capacity(64 + select_len, 0);
    out.push("INSERT INTO ");
    out.table_one(table); // Q9: `schema.t` is ONE identifier here
    out.push(" (");
    out.idents(columns);
    out.push(") ");
    out.finish()
}

/// `INSERT INTO "t" ("a", "b") <select>`. `select` is the rendered SELECT; its binds
/// already number from 1 and nothing precedes them, so its text is spliced as it is.
pub(crate) fn insert_select(
    table: &str,
    columns: &[&'static str],
    select: Statement,
    dialect: Dialect,
) -> Statement {
    let mut head = match dialect {
        Dialect::Sqlite => insert_select_head::<Sqlite>(table, columns, select.sql.len()),
        Dialect::Postgres => insert_select_head::<Postgres>(table, columns, select.sql.len()),
    };
    head.sql.push_str(&select.sql);
    head.binds = select.binds;
    head
}
