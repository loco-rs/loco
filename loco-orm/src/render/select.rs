//! `SELECT` for loco-orm's own writer (arch-sql-writer §2.5, step S3): columns, keys,
//! aliases, `FROM` (table, derived table, tableless), joins, `WHERE`, `GROUP BY`,
//! `HAVING`, `ORDER BY`, `LIMIT`/`OFFSET`, `DISTINCT`. Compound queries, `WITH` and row
//! locks (S4) are in `compound.rs`. Byte- and bind-identical to
//! `legacy::select` (sea-query), quirks included:
//!
//! - Q3: on SQLite `OFFSET` without `LIMIT` is preceded by `LIMIT 9223372036854775807`
//!   (a bind, as every value is).
//! - Q4: `ASC` is always written; `NULLS FIRST|LAST` follows the direction.
//! - A `WHERE`/`HAVING`/`ON` condition is one expression: sea-query's chain wraps in
//!   parentheses only with two or more chained conditions, which the AST never builds,
//!   so the expression is written bare and only its own operands get `binary_expr`'s
//!   parentheses.

use super::compound::{compound, lock_clause, with_clause};
use super::dialect::{Postgres, SqlDialect, Sqlite};
use super::expr::{expr, list_w, table_ref, R, W};
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::{Node, Nulls, SelectAst, Statement};
use crate::error::{Dialect, Error};

type Out<T> = std::result::Result<T, W>;

/// The compound select inside a derived table that adds nothing to it:
/// `SELECT <cols> FROM (<cols of a> UNION <cols of b>) AS t` with no clause of its own
/// returns the rows of the compound itself, so that is what gets rendered
/// (`legacy::redundant_wrapper`). The compound writer renders `inner`.
pub(crate) fn redundant_wrapper(ast: &SelectAst) -> Option<&SelectAst> {
    redundant_wrapper_with(ast, false)
}

/// [`redundant_wrapper`] of `ast` as if its own set operations were empty (`cleared`): the
/// first arm of a compound is the select without them.
pub(crate) fn redundant_wrapper_with(ast: &SelectAst, cleared: bool) -> Option<&SelectAst> {
    let inner = ast.from.as_deref()?;
    let plain = ast.joins.is_empty()
        && ast.filter.is_none()
        && ast.group_by.is_empty()
        && ast.having.is_none()
        && ast.order.is_empty()
        && ast.limit.is_none()
        && ast.offset.is_none()
        && !ast.distinct
        && ast.lock.is_none()
        && (cleared || ast.set_ops.is_empty())
        && ast.ctes.is_empty();
    let same_columns = inner.columns == ast.columns
        && inner.table == ast.table
        && inner
            .set_ops
            .iter()
            .all(|(_, arm)| arm.columns == ast.columns);
    (plain && same_columns && !inner.set_ops.is_empty()).then_some(inner)
}

/// Rails `sanitize_as_sql_comment`: strip a comment's own delimiters, then space apart
/// any `*/` or `/*` inside.
pub(crate) fn comment_text(note: &str) -> String {
    let mut text = note.trim_start();
    if let Some(rest) = text.strip_prefix("/*") {
        let rest = rest.strip_prefix('+').unwrap_or(rest);
        text = rest.strip_prefix(' ').unwrap_or(rest);
    }
    let mut text = text.trim_end();
    if let Some(rest) = text.strip_suffix("*/") {
        text = rest.strip_suffix(' ').unwrap_or(rest);
    }
    text.replace("*/", "* /").replace("/*", "/ *")
}

thread_local! {
    static COMPAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn compat_mode() -> bool {
    COMPAT.with(std::cell::Cell::get)
}

/// Run `f` with annotations written the way legacy writes them: once, on the outermost
/// statement (`annotate_statement`), and nowhere else. This is the one place the dual-render
/// comparison (runtime and `select/tests.rs`) normalises nested notes away; the real writer
/// notes every select as Arel does, which `annotations_are_written_on_every_select` pins
/// directly. Goes away with legacy at S7.
pub(crate) fn compat<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            COMPAT.with(|c| c.set(self.0));
        }
    }
    let _reset = Reset(COMPAT.with(|c| c.replace(true)));
    f()
}

/// Write the `annotate` comments of the OUTERMOST statement (legacy's rule, kept byte for byte
/// until S7): after the select's own clauses
/// (`WHERE`, `GROUP BY`, `HAVING`), before `ORDER BY`, `LIMIT`, `OFFSET` and a row lock.
/// The statement's outermost clause keywords are found by a scan that skips quoted
/// identifiers and text and anything inside parentheses.
pub(crate) fn annotate_statement(sql: &mut String, notes: &[&str]) {
    let comments: String = notes
        .iter()
        .map(|note| format!(" /* {} */", comment_text(note)))
        .collect();
    let bytes = sql.as_bytes();
    let mut at = sql.len();
    let (mut depth, mut i) = (0usize, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
            }
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 => {
                let rest = &sql[i + 1..];
                if ["ORDER BY ", "LIMIT ", "OFFSET ", "FOR "]
                    .iter()
                    .any(|keyword| rest.starts_with(keyword))
                {
                    at = i;
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    sql.insert_str(at, &comments);
}

fn column<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
        Node::Keyed(inner, n) => {
            expr::<D, S>(inner, out)?;
            out.push(" AS \"__k");
            out.uint(*n as u64);
            out.push_char('"');
        }
        Node::Aliased(inner, name) => {
            expr::<D, S>(inner, out)?;
            out.push(" AS ");
            out.ident(name);
        }
        other => expr::<D, S>(other, out)?,
    }
    Ok(())
}

/// Writes one select (a statement, a derived table, or a subquery body).
pub(crate) fn select_into<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    statement::<D, S>(ast, false, out)
}

/// A select; with `cleared` its own set operations are ignored (the first arm of a compound).
pub(crate) fn statement<D: SqlDialect, S: Sink>(ast: &SelectAst, cleared: bool, out: &mut S) -> R {
    if let Some(message) = &ast.invalid {
        return Err(W::Fail(Error::Configuration(message.clone())));
    }
    if let Some(feature) = ast.pending {
        return Err(W::Fail(Error::Unsupported {
            feature,
            dialect: D::DIALECT,
        }));
    }
    if !cleared && !ast.set_ops.is_empty() {
        return compound::<D, S>(ast, out);
    }
    if let Some(inner) = redundant_wrapper_with(ast, cleared) {
        return compound::<D, S>(inner, out);
    }
    // Legacy built the body and the lock before the `WITH` clause, so their errors win,
    // though the `WITH` text comes first.
    let with = if ast.ctes.is_empty() {
        Ok(())
    } else {
        with_clause::<D, S>(ast, out)
    };
    body::<D, S>(ast, out)?;
    with
}

fn body<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    out.push("SELECT ");
    if ast.distinct {
        out.push("DISTINCT ");
    }
    if ast.columns.is_empty() {
        out.push_char('1');
    } else {
        list_w(out, &ast.columns, |o, c| column::<D, S>(c, o))?;
    }
    match &ast.from {
        Some(inner) => {
            out.push(" FROM (");
            select_into::<D, S>(inner, out)?;
            out.push(") AS ");
            out.ident(ast.table);
        }
        None if ast.tableless => {}
        None => {
            out.push(" FROM ");
            table_ref(out, ast.table);
        }
    }
    for join in &ast.joins {
        out.push(if join.left {
            " LEFT JOIN "
        } else {
            " INNER JOIN "
        });
        table_ref(out, join.table);
        if let Some(alias) = join.alias {
            out.push(" AS ");
            out.ident(alias);
        }
        out.push(" ON ");
        expr::<D, S>(&join.on, out)?;
    }
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        expr::<D, S>(filter, out)?;
    }
    if !ast.group_by.is_empty() {
        out.push(" GROUP BY ");
        list_w(out, &ast.group_by, |o, g| expr::<D, S>(g, o))?;
    }
    if let Some(having) = &ast.having {
        out.push(" HAVING ");
        expr::<D, S>(having, out)?;
    }
    // Arel ends every select core with its comment (`to_sql.rb:163`): nested selects, compound
    // arms and CTE bodies carry their own notes (D166.x). Compat mode leaves this to
    // `annotate_statement`.
    if !compat_mode() {
        for note in &ast.annotations {
            out.push(" /* ");
            out.push(&comment_text(note));
            out.push(" */");
        }
    }
    if !ast.order.is_empty() {
        out.push(" ORDER BY ");
        list_w(out, &ast.order, |o, order| {
            expr::<D, S>(&order.expr, o)?;
            o.push(if order.desc { " DESC" } else { " ASC" });
            match order.nulls {
                None => {}
                Some(Nulls::First) => o.push(" NULLS FIRST"),
                Some(Nulls::Last) => o.push(" NULLS LAST"),
            }
            Ok(())
        })?;
    }
    if let Some(limit) = ast.limit {
        out.push(" LIMIT ");
        out.bind_u64_deferred(limit)?;
    }
    if let Some(offset) = ast.offset {
        if ast.limit.is_none() && D::DIALECT == Dialect::Sqlite {
            // Q3: SQLite has no OFFSET without LIMIT; the largest value it accepts.
            out.push(" LIMIT ");
            out.bind_u64_deferred(i64::MAX as u64)?;
        }
        out.push(" OFFSET ");
        out.bind_u64_deferred(offset)?;
    }
    lock_clause::<D, S>(ast, out)
}

fn finish<D: SqlDialect>(ast: &SelectAst) -> Out<Statement> {
    let mut out = SqlBuf::<D>::with_capacity(160, 6);
    select_into::<D, _>(ast, &mut out)?;
    if let Some(error) = out.take_deferred() {
        return Err(W::Fail(error));
    }
    let mut statement = out.finish();
    statement.skip_cache = ast.skip_cache;
    statement.reports.clone_from(&ast.reports);
    if compat_mode() && !ast.annotations.is_empty() {
        annotate_statement(&mut statement.sql, &ast.annotations);
    }
    Ok(statement)
}

/// Render a `SELECT`.
pub(crate) fn select(ast: &SelectAst, dialect: Dialect) -> Out<Statement> {
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(ast),
        Dialect::Postgres => finish::<Postgres>(ast),
    }
}

#[cfg(test)]
pub(crate) mod tests;
