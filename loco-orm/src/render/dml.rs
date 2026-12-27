//! INSERT (multi-row, `DEFAULT VALUES`, `ON CONFLICT`), `INSERT .. SELECT`, UPDATE and DELETE
//! (with RETURNING) for loco-orm's own writer.
//! Arel-shaped text with sea-query's quirks kept; pinned by the snapshot tests.

use super::dialect::{Postgres, SqlDialect, Sqlite};
use super::expr::{condition, expr, list_w, table_ref};
use super::select::{redundant_wrapper_with, select_into};
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::{
    ConflictAction, ConflictAst, DeleteAst, InsertAst, Node, SelectAst, Statement, UpdateAst,
    UpdateFromAst,
};
use crate::error::{Dialect, Error};
use crate::types::Bind;

type Out<T> = crate::error::Result<T>;

/// ` RETURNING "a", "b"`, nothing for an empty list.
fn returning<S: Sink>(out: &mut S, columns: &[&'static str]) {
    if !columns.is_empty() {
        out.push(" RETURNING ");
        for (at, name) in columns.iter().enumerate() {
            if at > 0 {
                out.push(", ");
            }
            if *name == "*" {
                // A `select_star` model reads every column the table has.
                out.push("*");
                continue;
            }
            if let Some(column) = name.strip_prefix(crate::pg_value::MULTIRANGE_MARK) {
                // A multirange column is read as an array of ranges.
                out.push("CASE WHEN ");
                out.ident(column);
                out.push(" IS NULL THEN NULL ELSE ARRAY(SELECT unnest(");
                out.ident(column);
                out.push(")) END");
            } else {
                out.ident(name);
            }
        }
    }
}

/// Refuse a value for `column` that never became a database value, or an array holding one the
/// database would change: an array leaves here as text, which the driver cannot check.
fn storable(bind: &Bind, column: &str, dialect: Dialect) -> Out<()> {
    match bind {
        Bind::Array(..) | Bind::Unencodable(_) | Bind::Held(_) => {
            crate::driver::storable(bind, column, dialect)
        }
        _ => Ok(()),
    }
}

/// [`storable`] for the value of a `SET`.
fn storable_expr(value: &Node, column: &str, dialect: Dialect) -> Out<()> {
    match value {
        Node::Bind(bind) => storable(bind, column, dialect),
        _ => Ok(()),
    }
}

fn update_into<D: SqlDialect, S: Sink>(ast: &UpdateAst, out: &mut S) -> Out<()> {
    out.push("UPDATE ");
    table_ref(out, ast.table);
    out.push(" SET ");
    list_w(out, &ast.sets, |o, (column, value)| {
        storable_expr(value, column, D::DIALECT)?;
        o.ident(column);
        o.push(" = ");
        expr::<D, S>(value, o)
    })?;
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        condition::<D, S>(filter, out)?;
    }
    returning(out, &ast.returning);
    Ok(())
}

fn update_from_into<D: SqlDialect, S: Sink>(ast: &UpdateFromAst, out: &mut S) -> Out<()> {
    out.push("UPDATE ");
    table_ref(out, ast.table);
    out.push(if D::DIALECT == Dialect::Sqlite {
        " AS "
    } else {
        " "
    });
    out.ident(crate::ast::UPDATE_ALIAS);
    out.push(" SET ");
    list_w(out, &ast.sets, |o, (column, value)| {
        storable_expr(value, column, D::DIALECT)?;
        o.ident(column);
        o.push(" = ");
        expr::<D, S>(value, o)
    })?;
    out.push(" FROM ");
    table_ref(out, ast.table);
    for join in &ast.select.joins {
        out.push(if join.left {
            " LEFT OUTER JOIN "
        } else {
            " INNER JOIN "
        });
        table_ref(out, join.table);
        if let Some(alias) = join.alias {
            out.push(if D::DIALECT == Dialect::Sqlite {
                " AS "
            } else {
                " "
            });
            out.ident(alias);
        }
        out.push(" ON ");
        expr::<D, S>(&join.on, out)?;
    }
    for text in &ast.select.raw_joins {
        out.push(" ");
        out.push(text);
    }
    if let Some(filter) = &ast.select.filter {
        out.push(" WHERE ");
        condition::<D, S>(filter, out)?;
    }
    Ok(())
}

fn delete_into<D: SqlDialect, S: Sink>(ast: &DeleteAst, out: &mut S) -> Out<()> {
    out.push("DELETE FROM ");
    table_ref(out, ast.table);
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        condition::<D, S>(filter, out)?;
    }
    Ok(())
}

fn finish<D: SqlDialect>(f: impl Fn(&mut SqlBuf<D>) -> Out<()>) -> Out<Statement> {
    let mut out = SqlBuf::<D>::with_capacity(96, 4);
    f(&mut out)?;
    if let Some(error) = out.take_deferred() {
        return Err(error);
    }
    if out.bind_count() > D::BIND_LIMIT {
        // More variables than the driver takes: the `IN` lists become literals.
        return super::sql::within_limit::<D>(f);
    }
    Ok(out.finish())
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| update_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| update_into::<Postgres, _>(ast, o)),
    }
}

/// Render an `UPDATE .. FROM`.
pub fn update_from(ast: &UpdateFromAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| update_from_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| update_from_into::<Postgres, _>(ast, o)),
    }
}

/// Render a `DELETE`.
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| delete_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| delete_into::<Postgres, _>(ast, o)),
    }
}

/// `ON CONFLICT [(target)] [WHERE p] DO NOTHING | DO UPDATE SET .. [WHERE f]`. With no
/// target sea-query wrote `ON CONFLICT ` and then ` DO NOTHING`, two spaces.
fn on_conflict<D: SqlDialect, S: Sink>(conflict: &ConflictAst, out: &mut S) -> Out<()> {
    out.push(" ON CONFLICT ");
    if !conflict.target.is_empty() || !conflict.target_exprs.is_empty() {
        out.push_char('(');
        out.idents(&conflict.target);
        for (at, node) in conflict.target_exprs.iter().enumerate() {
            if at > 0 || !conflict.target.is_empty() {
                out.push(", ");
            }
            expr::<D, S>(node, out)?;
        }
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
                storable_expr(value, column, D::DIALECT)?;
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
        // `DEFAULT VALUES` in both dialects (sea-query needed PostgreSQL's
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
                    if let Some(column) = ast.columns.get(j) {
                        storable(bind, column, D::DIALECT)?;
                    }
                    out.bind(bind)?;
                }
                out.push_char(')');
                if row.len() != ast.columns.len() {
                    return Err(Error::Configuration(
                        "cannot build INSERT: columns and values length mismatch".into(),
                    ));
                }
            }
        }
    }
    if let Some(conflict) = &ast.conflict {
        on_conflict::<D, S>(conflict, out)?;
    }
    returning(out, &ast.returning);
    for (at, node) in ast.returning_exprs.iter().enumerate() {
        out.push(if at == 0 && ast.returning.is_empty() {
            " RETURNING "
        } else {
            ", "
        });
        expr::<D, S>(node, out)?;
    }
    Ok(())
}

/// [`insert`] for an `INSERT` the caller is done with: the row values move into the statement
/// instead of being cloned (a 1000-row `insert_all` clones no text), and the buffers are sized
/// for the rows up front. An insert with `ON CONFLICT`, expression `RETURNING` or no columns
/// takes the general path.
pub fn insert_owned(mut ast: InsertAst, dialect: Dialect) -> Out<Statement> {
    fn go<D: SqlDialect>(ast: &mut InsertAst) -> Out<Statement> {
        let width = ast.columns.len();
        let rows = std::mem::take(&mut ast.rows);
        let even = rows.all_have(width);
        // A big insert of plain values has the text of every earlier one of its shape.
        let big = rows.len() >= SHAPE_MIN_ROWS
            && even
            && !rows.binds.iter().any(super::sql::needs_normalise);
        if big
            && rows.len() * width <= D::BIND_LIMIT
            && let Some(text) = recall(D::DIALECT, ast, rows.len())
        {
            return Ok(Statement::new(text, rows.binds));
        }
        let count = rows.len();
        let mut out =
            SqlBuf::<D>::with_capacity(96 + rows.len() * (width * 7 + 4), rows.len() * width);
        out.push("INSERT INTO ");
        table_ref(&mut out, ast.table);
        out.push(" (");
        out.idents(&ast.columns);
        out.push(")");
        if !even {
            return Err(Error::Configuration(
                "cannot build INSERT: columns and values length mismatch".into(),
            ));
        }
        if !rows.is_empty() {
            out.push(" VALUES ");
            for (at, bind) in rows.binds.into_iter().enumerate() {
                out.push(match at {
                    0 => "(",
                    at if at % width == 0 => "), (",
                    _ => ", ",
                });
                if let Some(column) = ast.columns.get(at % width) {
                    storable(&bind, column, D::DIALECT)?;
                }
                out.bind_owned(bind)?;
            }
            out.push_char(')');
        }
        returning(&mut out, &ast.returning);
        if let Some(error) = out.take_deferred() {
            return Err(error);
        }
        if out.bind_count() > D::BIND_LIMIT {
            return Err(Error::Configuration(
                "cannot build INSERT: more binds than the driver takes".into(),
            ));
        }
        let statement = out.finish();
        if big {
            remember(D::DIALECT, ast, count, &statement.sql);
        }
        Ok(statement)
    }
    if ast.columns.is_empty() || ast.conflict.is_some() || !ast.returning_exprs.is_empty() {
        return insert(&ast, dialect);
    }
    match dialect {
        Dialect::Sqlite => go::<Sqlite>(&mut ast),
        Dialect::Postgres => go::<Postgres>(&mut ast),
    }
}

/// Texts of big multi-row inserts already written, newest last, by (dialect, table, columns,
/// returning, rows): 5000 placeholders are the same every time the rows have the same columns.
type Shape = (
    Dialect,
    &'static str,
    Vec<&'static str>,
    Vec<&'static str>,
    usize,
    crate::ast::SqlText,
);
static SHAPES: std::sync::RwLock<Vec<Shape>> = std::sync::RwLock::new(Vec::new());
/// Fewer rows than this are cheap to write out; the cache keeps this many shapes.
const SHAPE_MIN_ROWS: usize = 16;
const SHAPES_KEPT: usize = 8;

fn recall(d: Dialect, ast: &InsertAst, rows: usize) -> Option<crate::ast::SqlText> {
    let shapes = SHAPES.try_read().ok()?;
    let same = |s: &&Shape| {
        (s.0, s.1, s.4) == (d, ast.table, rows) && s.2 == ast.columns && s.3 == ast.returning
    };
    shapes.iter().rev().find(same).map(|s| s.5.clone())
}

fn remember(d: Dialect, ast: &InsertAst, rows: usize, text: &crate::ast::SqlText) {
    if let Ok(mut shapes) = SHAPES.try_write() {
        if shapes.len() >= SHAPES_KEPT {
            shapes.remove(0);
        }
        shapes.push((
            d,
            ast.table,
            ast.columns.clone(),
            ast.returning.clone(),
            rows,
            text.clone(),
        ));
    }
}

/// Render an `INSERT`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(|o| insert_into::<Sqlite, _>(ast, o)),
        Dialect::Postgres => finish::<Postgres>(|o| insert_into::<Postgres, _>(ast, o)),
    }
}

/// Output columns of a select as sea-query counts them (`InsertStatement::select_from`
/// compares this with the insert's columns): a compound is its first arm, wrapped in
/// `SELECT *` (one column) unless that arm stands bare.
fn select_width(ast: &SelectAst, cleared: bool) -> usize {
    let compound = |a: &SelectAst| {
        let bare = redundant_wrapper_with(a, true).is_none()
            && a.order.is_empty()
            && a.limit.is_none()
            && a.offset.is_none()
            && a.ctes.is_empty();
        if bare {
            select_width(a, true)
        } else {
            1
        }
    };
    if !cleared && !ast.set_ops.is_empty() {
        compound(ast)
    } else if let Some(inner) = redundant_wrapper_with(ast, cleared) {
        compound(inner)
    } else {
        ast.columns.len().max(1)
    }
}

/// Whether the select's text ends in its `FROM` clause.
const fn ends_in_from(select: &SelectAst) -> bool {
    select.filter.is_none()
        && select.group_by.is_empty()
        && select.having.is_none()
        && select.windows.is_empty()
        && select.order.is_empty()
        && select.limit.is_none()
        && select.offset.is_none()
}

/// `INSERT INTO "t" ("a", "b") <select>`; `schema.t` is ONE identifier here.
fn insert_select_into<D: SqlDialect, S: Sink>(
    table: &str,
    columns: &[&'static str],
    select: &SelectAst,
    ignore: bool,
    out: &mut S,
) -> Out<()> {
    out.push("INSERT INTO ");
    out.table_one(table);
    out.push(" (");
    out.idents(columns);
    out.push(") ");
    // SQLite reads an `ON` right after a `FROM` as a join's own: a `WHERE` that is always true
    // ends it. A compound has no place for one, so it is read as a table.
    let sqlite = ignore && D::DIALECT == Dialect::Sqlite;
    let compound = !select.set_ops.is_empty() || redundant_wrapper_with(select, false).is_some();
    if sqlite && compound {
        out.push("SELECT * FROM (");
        select_into::<D, S>(select, out)?;
        out.push(")");
    } else {
        select_into::<D, S>(select, out)?;
    }
    if sqlite && (compound || ends_in_from(select)) {
        out.push(" WHERE 1");
    }
    if ignore {
        out.push(" ON CONFLICT DO NOTHING");
    }
    let width = select_width(select, false);
    if columns.len() != width {
        return Err(Error::Configuration(format!(
            "cannot build INSERT … SELECT: Columns and values length mismatch: {} != {width}",
            columns.len()
        )));
    }
    Ok(())
}

/// Render an `INSERT .. SELECT` with the SELECT written by the select writer.
pub fn insert_select(
    table: &str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Out<Statement> {
    insert_select_with(table, columns, select, false, dialect)
}

/// `insert_select`, with `ON CONFLICT DO NOTHING` when `ignore`.
pub fn insert_select_with(
    table: &str,
    columns: &[&'static str],
    select: &SelectAst,
    ignore: bool,
    dialect: Dialect,
) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => {
            finish::<Sqlite>(|o| insert_select_into::<Sqlite, _>(table, columns, select, ignore, o))
        }
        Dialect::Postgres => finish::<Postgres>(|o| {
            insert_select_into::<Postgres, _>(table, columns, select, ignore, o)
        }),
    }
}
