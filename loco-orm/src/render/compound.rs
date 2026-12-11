//! Compound selects, `WITH`, and row locks for loco-orm's own writer (arch-sql-writer §2.5,
//! step S4). `OVER (..)`, frames and `FILTER` are expressions and live in `expr.rs` (S2).
//! Byte- and bind-identical to `legacy::select` (sea-query), quirks included:
//!
//! - an arm that cannot stand bare (own order, limit, offset, `WITH`, compound, or the
//!   redundant-wrapper shape) becomes `SELECT * FROM (<arm>) AS "__set<n>"`;
//! - PostgreSQL writes ` UNION (<arm>)`, SQLite ` UNION <arm>` (no parentheses);
//! - `WITH [RECURSIVE] "n" [("c", ..)] AS (<query>) , "m" AS (..) SELECT ..`: sea-query ends
//!   every CTE with `) `, so a following CTE is `) , "m"`;
//! - a lock is `Unsupported` on a compound select on both dialects, and on a derived,
//!   distinct or grouped select on PostgreSQL; SQLite renders it as nothing (SPEC §4.9).
//!
//! Error order follows legacy, which built the body (columns .. `ORDER BY`), then the lock,
//! then the `WITH` clause: the `WITH` text is written first, but its error is reported last.

use super::dialect::SqlDialect;
use super::expr::R;
use super::select::{redundant_wrapper_with, statement};
use super::sql::{Sink, SinkExt};
use crate::ast::{LockStrength, LockWait, Node, SelectAst, SetOp};
use crate::error::{Dialect, Error};

fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

/// `ast` (with `cleared`: its own set operations ignored) as an arm of a compound select.
fn arm<D: SqlDialect, S: Sink>(ast: &SelectAst, cleared: bool, n: usize, out: &mut S) -> R {
    let bare = redundant_wrapper_with(ast, cleared).is_none()
        && ast.order.is_empty()
        && ast.limit.is_none()
        && ast.offset.is_none()
        && ast.ctes.is_empty()
        && (cleared || ast.set_ops.is_empty());
    if bare {
        return statement::<D, S>(ast, cleared, out);
    }
    out.push("SELECT * FROM (");
    statement::<D, S>(ast, cleared, out)?;
    out.push(") AS \"__set");
    out.uint(n as u64);
    out.push_char('"');
    Ok(())
}

/// `UNION`/`INTERSECT`/`EXCEPT`: each arm keeps its own order and limit. `ast` is the
/// compound (its own columns are the first arm) or the compound inside a redundant wrapper.
pub(crate) fn compound<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    // SQLite has no row locks and writes none (as Rails does); PostgreSQL refuses `FOR UPDATE`
    // on a compound select.
    if ast.lock.is_some() && D::DIALECT == Dialect::Postgres {
        return Err(unsupported("row lock on a compound select", D::DIALECT));
    }
    arm::<D, S>(ast, true, 0, out)?;
    for (n, (op, other)) in ast.set_ops.iter().enumerate() {
        out.push(match op {
            SetOp::Union => " UNION ",
            SetOp::UnionAll => " UNION ALL ",
            SetOp::Intersect => " INTERSECT ",
            SetOp::Except => " EXCEPT ",
        });
        if D::DIALECT == Dialect::Postgres {
            out.push_char('(');
        }
        arm::<D, S>(other, false, n + 1, out)?;
        if D::DIALECT == Dialect::Postgres {
            out.push_char(')');
        }
    }
    Ok(())
}

/// Does the select already call its output columns `names`? The names of a compound are
/// those of its first arm; a column is called by its own name and an aliased entry by its
/// alias, anything else has no portable name.
fn names_its_columns(query: &SelectAst, names: &[&'static str]) -> bool {
    query.from.is_none()
        && query.columns.len() == names.len()
        && query
            .columns
            .iter()
            .zip(names)
            .all(|(node, name)| match node {
                Node::Column { column, .. } => column == name,
                Node::Aliased(_, alias) => alias == name,
                _ => false,
            })
}

/// `WITH [RECURSIVE] "n" [("c", ..)] AS (<query>) [, ..] ` (the trailing space is sea-query's).
pub(crate) fn with_clause<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    with_clause_of::<D, S>(&ast.ctes, out)
}

/// The same `WITH` for a list of definitions, so a `DELETE` can carry one.
pub(crate) fn with_clause_of<D: SqlDialect, S: Sink>(
    ctes: &[crate::ast::CteAst],
    out: &mut S,
) -> R {
    out.push("WITH ");
    if ctes.iter().any(|cte| cte.recursive) {
        out.push("RECURSIVE ");
    }
    for (i, cte) in ctes.iter().enumerate() {
        if i > 0 {
            out.push(", ");
        }
        if cte.text_named {
            out.push(cte.name);
        } else {
            out.ident(cte.name);
        }
        // `name (columns) AS (..)` renames the select's columns; when they already carry
        // those names the list says nothing and is left out.
        if !cte.columns.is_empty() && !names_its_columns(&cte.query, &cte.columns) {
            out.push(" (");
            out.idents(&cte.columns);
            out.push(") ");
        } else {
            out.push_char(' ');
        }
        out.push(match cte.materialized {
            Some(true) => "AS MATERIALIZED (",
            Some(false) => "AS NOT MATERIALIZED (",
            None => "AS (",
        });
        if let Some(body) = &cte.raw_body {
            out.push(body);
        } else {
            statement::<D, S>(&cte.query, false, out)?;
        }
        out.push(") ");
    }
    Ok(())
}

/// ` FOR UPDATE|NO KEY UPDATE|SHARE|KEY SHARE [OF "t"] [NOWAIT|SKIP LOCKED]`.
pub(crate) fn lock_clause<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    let Some(lock) = ast.lock else {
        return Ok(());
    };
    // SPEC §4.9: SQLite has no row locks (a write transaction locks the whole database),
    // so the clause renders as nothing, as in Rails, and `with_lock` stays portable.
    if D::DIALECT == Dialect::Sqlite {
        return Ok(());
    }
    if ast.from.is_some() || ast.distinct || !ast.group_by.is_empty() || ast.having.is_some() {
        return Err(unsupported(
            "row lock on a derived, distinct or grouped select",
            D::DIALECT,
        ));
    }
    out.push(match lock.strength {
        LockStrength::Update => " FOR UPDATE",
        LockStrength::NoKeyUpdate => " FOR NO KEY UPDATE",
        LockStrength::Share => " FOR SHARE",
        LockStrength::KeyShare => " FOR KEY SHARE",
    });
    // With joins, lock the rows of the queried table only (`FOR UPDATE OF t`): the
    // nullable side of an outer join cannot be locked.
    if !ast.joins.is_empty() {
        out.push(" OF ");
        out.ident(ast.table);
    }
    match lock.wait {
        LockWait::Wait => {}
        LockWait::Nowait => out.push(" NOWAIT"),
        LockWait::SkipLocked => out.push(" SKIP LOCKED"),
    }
    Ok(())
}
