//! `SELECT` for loco-orm's own writer: columns, keys,
//! aliases, `FROM` (table, derived table, tableless), joins, `WHERE`, `GROUP BY`,
//! `HAVING`, `ORDER BY`, `LIMIT`/`OFFSET`, `DISTINCT`. Compound queries, `WITH` and row
//! locks are in `compound.rs`. Byte- and bind-identical to
//! what sea-query wrote, quirks included:
//!
//! - On SQLite `OFFSET` without `LIMIT` is preceded by `LIMIT 9223372036854775807`
//!   (a bind, as every value is).
//! - `ASC` is always written; `NULLS FIRST|LAST` follows the direction.
//! - A `WHERE`/`HAVING`/`ON` condition is one expression: sea-query's chain wraps in
//!   parentheses only with two or more chained conditions, which the AST never builds,
//!   so the expression is written bare and only its own operands get `binary_expr`'s
//!   parentheses.

use super::compound::{compound, lock_clause, with_clause};
use super::dialect::{Postgres, SqlDialect, Sqlite};
use super::expr::{condition, expr, list_w, table_ref, window_body, R};
use super::sql::{Repeats, Sink, SinkExt, SqlBuf};
use crate::ast::{Node, Nulls, SelectAst, Statement};
use crate::error::{Dialect, Error};
use crate::types::Bind;
use std::sync::atomic::{AtomicUsize, Ordering};

type Out<T> = crate::error::Result<T>;

/// The compound select inside a derived table that adds nothing to it:
/// `SELECT <cols> FROM (<cols of a> UNION <cols of b>) AS t` with no clause of its own
/// returns the rows of the compound itself, so that is what gets rendered
/// (the redundant wrapper). The compound writer renders `inner`.
///
/// This is [`redundant_wrapper_with`] of `ast` as if its own set operations were empty (`cleared`): the
/// first arm of a compound is the select without them.
/// Whether the select adds nothing to its inner select but the columns: no joins, conditions,
/// grouping, order, limit, distinct, lock or `WITH`.
const fn bare_wrapper(ast: &SelectAst) -> bool {
    ast.joins.is_empty()
        && ast.raw_joins.is_empty()
        && ast.filter.is_none()
        && ast.group_by.is_empty()
        && ast.having.is_none()
        && ast.order.is_empty()
        && ast.limit.is_none()
        && ast.offset.is_none()
        && !ast.distinct
        && ast.lock.is_none()
        && ast.ctes.is_empty()
}

pub fn redundant_wrapper_with(ast: &SelectAst, cleared: bool) -> Option<&SelectAst> {
    let inner = ast.from.as_deref()?;
    let plain = bare_wrapper(ast) && (cleared || ast.set_ops.is_empty());
    let same_columns = inner.columns == ast.columns
        && inner.table == ast.table
        && inner
            .set_ops
            .iter()
            .all(|(_, arm)| arm.columns == ast.columns);
    (plain && same_columns && !inner.set_ops.is_empty()).then_some(inner)
}

/// Rails `sanitize_as_sql_comment` (also `QueryLogs.escape_sql_comment`): remove a leading
/// `/*` with an optional `+` and one whitespace, and a trailing `*/` with one whitespace
/// before it and any after (`\A\s*/\*\+?\s?|\s?\*/\s*\Z`), then space apart any `*/` or
/// `/*` inside.
pub fn comment_text(note: &str) -> String {
    if note.contains('\0') {
        // A NUL would end the statement there; it means nothing in a comment. It goes first, so
        // that what it kept apart (`*`, NUL, `/`) is spaced like the rest.
        return comment_text(&note.replace('\0', ""));
    }
    let mut text = note;
    let lead = text.trim_start();
    if let Some(rest) = lead.strip_prefix("/*") {
        let rest = rest.strip_prefix('+').unwrap_or(rest);
        text = match rest.chars().next() {
            Some(c) if c.is_whitespace() => &rest[c.len_utf8()..],
            _ => rest,
        };
    }
    let tail = text.trim_end();
    if let Some(rest) = tail.strip_suffix("*/") {
        text = match rest.chars().next_back() {
            Some(c) if c.is_whitespace() => &rest[..rest.len() - c.len_utf8()],
            _ => rest,
        };
    }
    text.replace("*/", "* /").replace("/*", "/ *")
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
            if let Node::Fragment { text, binds, .. } = &**inner {
                crate::render::expr::fragment_bare(text, binds, out)?;
            } else {
                expr::<D, S>(inner, out)?;
            }
            out.push(" AS ");
            out.ident(name);
        }
        Node::Fragment { text, binds, .. } => crate::render::expr::fragment_bare(text, binds, out)?,
        other => expr::<D, S>(other, out)?,
    }
    Ok(())
}

/// Writes one select (a statement, a derived table, or a subquery body).
pub fn select_into<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    statement::<D, S>(ast, false, out)
}

/// A select; with `cleared` its own set operations are ignored (the first arm of a compound).
pub fn statement<D: SqlDialect, S: Sink>(ast: &SelectAst, cleared: bool, out: &mut S) -> R {
    // A grouped statement writes integer arithmetic operands into the SQL, so the select list,
    // `GROUP BY`, `HAVING` and `ORDER BY` carry the same expression.
    let inline = !ast.group_by.is_empty();
    let before = out.set_arith_inline(inline || out.arith_inline());
    let result = statement_body::<D, S>(ast, cleared, out);
    out.set_arith_inline(before);
    result
}

fn statement_body<D: SqlDialect, S: Sink>(ast: &SelectAst, cleared: bool, out: &mut S) -> R {
    if let Some(message) = &ast.invalid {
        return Err(Error::Configuration(message.clone()));
    }
    if ast.alias.is_some() {
        return match ast.under_alias() {
            Some(aliased) => statement::<D, S>(&aliased, cleared, out),
            None => Err(Error::Unsupported {
                feature: "a table alias over a subquery or other expression",
                dialect: D::DIALECT,
            }),
        };
    }
    if let Some(order) = &ast.irreversible_text {
        return Err(Error::IrreversibleOrderText {
            order: order.clone(),
        });
    }
    if let Some(model) = ast.irreversible {
        return Err(Error::IrreversibleOrder { model });
    }
    if let Some(feature) = ast.pending {
        return Err(Error::Unsupported {
            feature,
            dialect: D::DIALECT,
        });
    }
    // Its links are statements of their own: a reader sends them first. Written without them it
    // would read the rows of every owner.
    if ast.disabled.is_some() {
        return Err(Error::Unsupported {
            feature: "a `disable_joins` relation inside another statement (read its `ids` first)",
            dialect: D::DIALECT,
        });
    }
    if !cleared && !ast.set_ops.is_empty() {
        return compound::<D, S>(ast, out);
    }
    if let Some(inner) = redundant_wrapper_with(ast, cleared) {
        return compound::<D, S>(inner, out);
    }
    // sea-query built the body and the lock before the `WITH` clause, so their errors win,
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
    let repeats = D::DIALECT == Dialect::Postgres
        && (!ast.group_by.is_empty() || ast.distinct || !ast.distinct_on.is_empty());
    let outer = out.set_repeats(if repeats {
        Repeats::first()
    } else {
        Repeats::default()
    });
    let written = clauses::<D, S>(ast, repeats, out);
    out.set_repeats(outer);
    written
}

/// `clause` with the binds of the clauses before it ([`Repeats`]), kept for the next when `keep`.
fn repeating<S: Sink>(on: bool, keep: bool, out: &mut S, clause: impl FnOnce(&mut S) -> R) -> R {
    if !on {
        return clause(out);
    }
    let before = out.set_repeats(Repeats::default());
    out.set_repeats(before.next(keep));
    let written = clause(out);
    let after = out.set_repeats(Repeats::default());
    out.set_repeats(after.pause());
    written
}

fn clauses<D: SqlDialect, S: Sink>(ast: &SelectAst, repeats: bool, out: &mut S) -> R {
    select_list::<D, S>(ast, out)?;
    if repeats {
        let list = out.set_repeats(Repeats::default());
        out.set_repeats(list.pause());
    }
    from_clause::<D, S>(ast, out)?;
    join_clauses::<D, S>(ast, out)?;
    filter_clauses::<D, S>(ast, repeats, out)?;
    repeating(repeats, false, out, |o| order_clause::<D, S>(ast, o))?;
    limit_clause::<D, S>(ast, out)
}

/// Arel writes the hints between `SELECT` and the quantifier: `SELECT /*+ H */ DISTINCT ..`.
fn optimizer_hints<S: Sink>(hints: &[&str], out: &mut S) {
    out.push("/*+ ");
    for (at, hint) in hints.iter().enumerate() {
        if at > 0 {
            out.push(" ");
        }
        out.push(&comment_text(hint));
    }
    out.push(" */ ");
}

/// `SELECT [hints] [DISTINCT] columns`.
fn select_list<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    let bare = ast.bare && ast.optimizer_hints.is_empty() && !ast.distinct;
    out.push(if bare { "SELECT" } else { "SELECT " });
    if S::WRITES_SQL && !ast.optimizer_hints.is_empty() {
        optimizer_hints(&ast.optimizer_hints, out);
    }
    if !ast.distinct_on.is_empty() {
        if D::DIALECT != Dialect::Postgres {
            return Err(Error::Unsupported {
                feature: "DISTINCT ON",
                dialect: D::DIALECT,
            });
        }
        out.push("DISTINCT ON (");
        list_w(out, &ast.distinct_on, |o, n| expr::<D, S>(n, o))?;
        out.push(") ");
    } else if ast.distinct {
        out.push("DISTINCT ");
    }
    if bare {
        return Ok(());
    }
    column_list::<D, S>(ast, out)
}

/// The select list: the columns, `1` for a bare existence read, or the aliased eager columns.
fn column_list<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    if ast.columns.is_empty() {
        out.push(if ast.probe { "1 AS one" } else { "1" });
        Ok(())
    } else if ast.kind == crate::ast::StatementKind::EagerLoad {
        eager_columns::<D, S>(ast, out)
    } else {
        named(&ast.columns, "select")?;
        list_w(out, &ast.columns, |o, c| column::<D, S>(c, o))
    }
}

/// Refuse a blank text among `nodes`: it reads as no value, and the caller was promised one.
fn named(nodes: &[Node], what: &str) -> R {
    if nodes.iter().any(Node::is_blank) {
        return Err(Error::Configuration(format!(
            "`{what}(..)` was given a blank text, which names nothing to {what}"
        )));
    }
    Ok(())
}

/// ` FROM ..`: a derived table, an aliased table, raw text or the table.
fn from_clause<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    match &ast.from {
        Some(inner) => {
            out.push(" FROM (");
            select_into::<D, S>(inner, out)?;
            out.push(") AS ");
            out.ident(ast.table);
        }
        None if ast.from_table.is_some() => {
            out.push(" FROM ");
            table_ref(out, ast.from_table.unwrap_or_default());
            // Arel's PostgreSQL visitor writes a table alias without `AS` (`FROM "t" "a"`).
            out.push(if D::DIALECT == Dialect::Postgres {
                " "
            } else {
                " AS "
            });
            out.ident(ast.table);
        }
        None if ast.from_raw.is_some() => {
            out.push(" FROM ");
            out.push(ast.from_raw.as_deref().unwrap_or_default());
        }
        None if ast.tableless => {}
        None => {
            out.push(" FROM ");
            table_ref(out, ast.table);
        }
    }
    Ok(())
}

/// The joins and the raw join text.
fn join_clauses<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    for join in &ast.joins {
        out.push(if join.full {
            " FULL OUTER JOIN "
        } else if join.right {
            " RIGHT OUTER JOIN "
        } else if join.left {
            " LEFT OUTER JOIN "
        } else {
            " INNER JOIN "
        });
        if let Some(inner) = &join.source {
            if join.lateral {
                out.push("LATERAL ");
            }
            out.push("(");
            select_into::<D, S>(inner, out)?;
            out.push(")");
        } else {
            table_ref(out, join.table);
        }
        if let Some(alias) = join.alias {
            out.push(" AS ");
            out.ident(alias);
        }
        out.push(" ON ");
        expr::<D, S>(&join.on, out)?;
    }
    for text in &ast.raw_joins {
        out.push(" ");
        out.push(text);
    }
    Ok(())
}

/// `WHERE`, `GROUP BY`, `HAVING`, `WINDOW` and the annotations.
fn filter_clauses<D: SqlDialect, S: Sink>(ast: &SelectAst, repeats: bool, out: &mut S) -> R {
    if let Some(filter) = &ast.filter {
        out.push(" WHERE ");
        condition::<D, S>(filter, out)?;
    }
    if !ast.group_by.is_empty() {
        out.push(" GROUP BY ");
        named(&ast.group_by, "group")?;
        repeating(repeats, true, out, |o| {
            list_w(o, &ast.group_by, |o, g| expr::<D, S>(g, o))
        })?;
    }
    if let Some(having) = &ast.having {
        out.push(" HAVING ");
        repeating(repeats, false, out, |o| condition::<D, S>(having, o))?;
    }
    if !ast.windows.is_empty() {
        out.push(" WINDOW ");
        list_w(out, &ast.windows, |o, (name, window)| {
            o.ident(name);
            o.push(" AS (");
            window_body::<D, S>(window, o)?;
            o.push_char(')');
            Ok(())
        })?;
    }
    // Arel ends every select core with its comment (`to_sql.rb:163`): nested selects, compound
    // arms and CTE bodies carry their own notes.
    if S::WRITES_SQL {
        for note in &ast.annotations {
            out.push(" /* ");
            out.push(&comment_text(note));
            out.push(" */");
        }
    }
    Ok(())
}

/// `ORDER BY`, with `DISTINCT ON` expressions first.
fn order_clause<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    let on = &ast.distinct_on;
    let led = ast.order.len() >= on.len() && ast.order.iter().zip(on).all(|(o, n)| &o.expr == n);
    let order: std::borrow::Cow<'_, [crate::ast::OrderAst]> = if on.is_empty() || led {
        std::borrow::Cow::Borrowed(&ast.order[..])
    } else {
        // `DISTINCT ON` must lead the ORDER BY: put its expressions first.
        let mut all: Vec<crate::ast::OrderAst> = on
            .iter()
            .map(|n| crate::ast::OrderAst {
                expr: n.clone(),
                desc: false,
                nulls: None,
                bare: false,
            })
            .collect();
        all.extend(ast.order.iter().cloned());
        std::borrow::Cow::Owned(all)
    };
    if !order.is_empty() {
        out.push(" ORDER BY ");
        list_w(out, &order, |o, order| {
            if let Node::Fragment { text, binds, .. } = &order.expr {
                // Rails writes an `Arel.sql` term as given, with no parentheses.
                crate::render::expr::fragment_bare(text, binds, o)?;
            } else {
                expr::<D, S>(&order.expr, o)?;
            }
            if order.bare {
                return Ok(());
            }
            o.push(if order.desc { " DESC" } else { " ASC" });
            match order.nulls {
                None => {}
                Some(Nulls::First) => o.push(" NULLS FIRST"),
                Some(Nulls::Last) => o.push(" NULLS LAST"),
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// `LIMIT`, `OFFSET` and the lock clause.
fn limit_clause<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    if let Some(limit) = ast.limit {
        out.push(" LIMIT ");
        out.bind_u64_deferred(limit)?;
    }
    if let Some(offset) = ast.offset {
        if ast.limit.is_none() && D::DIALECT == Dialect::Sqlite {
            // SQLite has no OFFSET without LIMIT; the largest value it accepts.
            out.push(" LIMIT ");
            out.bind_u64_deferred(i64::MAX as u64)?;
        }
        out.push(" OFFSET ");
        out.bind_u64_deferred(offset)?;
    }
    lock_clause::<D, S>(ast, out)
}

/// The largest statement rendered so far, per dialect (capped): the next buffer starts that
/// big, so a statement is written without regrowing. Capped, so one huge statement does not
/// size every later buffer.
struct Hint {
    sql: AtomicUsize,
    binds: AtomicUsize,
}

const HINT_SQL_CAP: usize = 4096;
const HINT_BINDS_CAP: usize = 64;

static HINTS: [Hint; 2] = [
    Hint {
        sql: AtomicUsize::new(0),
        binds: AtomicUsize::new(0),
    },
    Hint {
        sql: AtomicUsize::new(0),
        binds: AtomicUsize::new(0),
    },
];

fn finish<D: SqlDialect>(ast: &SelectAst) -> Out<Statement> {
    let hint = &HINTS[usize::from(D::DIALECT == Dialect::Postgres)];
    let mut out = SqlBuf::<D>::with_capacity(
        hint.sql.load(Ordering::Relaxed).max(64),
        hint.binds.load(Ordering::Relaxed),
    );
    select_into::<D, _>(ast, &mut out)?;
    if let Some(error) = out.take_deferred() {
        return Err(error);
    }
    let (sql_len, bind_len) = out.sizes();
    // Read first: every thread renders, and only a longer statement has something to write.
    for (kept, now) in [
        (&hint.sql, sql_len.min(HINT_SQL_CAP)),
        (&hint.binds, bind_len.min(HINT_BINDS_CAP)),
    ] {
        if kept.load(Ordering::Relaxed) < now {
            kept.fetch_max(now, Ordering::Relaxed);
        }
    }
    let mut statement = if out.bind_count() > D::BIND_LIMIT {
        // More variables than the driver takes: the `IN` lists become literals.
        super::sql::within_limit::<D>(|again| select_into::<D, _>(ast, again))?
    } else {
        out.finish()
    };
    // A locked read never comes from the query cache, even where the dialect writes no lock clause.
    statement.skip_cache = ast.skip_cache || ast.lock.is_some();
    statement.locked = ast.lock.is_some();
    statement.reports.clone_from(&ast.reports);
    Ok(statement)
}

/// Render a `SELECT` with its values written in place as literals (Rails `to_sql`).
pub fn select_inline(ast: &SelectAst, dialect: Dialect) -> Out<String> {
    fn go<D: SqlDialect>(ast: &SelectAst) -> Out<String> {
        let mut out = super::sql::Inline::<D>::new();
        select_into::<D, _>(ast, &mut out)?;
        out.finish()
    }
    match dialect {
        Dialect::Sqlite => go::<Sqlite>(ast),
        Dialect::Postgres => go::<Postgres>(ast),
    }
}

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Out<Statement> {
    // Only the statement's own select is an association read; inside another query (`IN (..)`,
    // `UNION`) the association loads nothing.
    if let Some((model, association, target)) = ast.strict_violation {
        return Err(Error::StrictLoading {
            model,
            association,
            target,
        });
    }
    match dialect {
        Dialect::Sqlite => finish::<Sqlite>(ast),
        Dialect::Postgres => finish::<Postgres>(ast),
    }
}

/// The statement for a select that filters on one column against one value, from the text rendered
/// for the same select with another value: only that bind differs, so the text is shared and the
/// bind swapped in. Anything else renders as usual (`None`: the caller renders).
#[allow(clippy::similar_names, reason = "names kept as written")]
pub fn select_shaped(ast: &mut SelectAst, dialect: Dialect) -> Out<Statement> {
    use std::sync::{OnceLock, RwLock};
    type Shapes =
        RwLock<crate::error::fx::FxHashMap<(Dialect, &'static str, &'static str, u8), Vec<Shape>>>;
    struct Shape {
        ast: SelectAst,
        // `None`: this select's text depends on the value; it renders each time.
        text: Option<(Statement, usize)>,
    }
    static SHAPES: OnceLock<Shapes> = OnceLock::new();
    const PER_COLUMN: usize = 8;

    let Some(Node::Binary(left, _, right)) = &mut ast.filter else {
        return super::select(ast, dialect);
    };
    let (Node::Column { table, column }, Node::Bind(bind)) = (&**left, &mut **right) else {
        return super::select(ast, dialect);
    };
    let (table, column) = (*table, *column);
    let (kind, probe) = match bind {
        Bind::I64(_) => (0u8, Bind::I64(i64::MIN + 0x5eed)),
        Bind::I32(_) => (1, Bind::I32(i32::MIN + 0x5eed)),
        Bind::Text(_) => (2, Bind::Text("\u{0}loco-shape".to_owned())),
        _ => return super::select(ast, dialect),
    };
    if *bind == probe {
        return super::select(ast, dialect);
    }
    let mark = probe.clone();
    let value = std::mem::replace(bind, probe);
    let key = (dialect, table, column, kind);
    let shapes = SHAPES.get_or_init(Default::default);
    let hit = shapes.read().ok().and_then(|map| {
        map.get(&key)?
            .iter()
            .find(|shape| shape.ast == *ast)
            .map(|shape| shape.text.clone())
    });
    let restore = |ast: &mut SelectAst, value: Bind| {
        if let Some(Node::Binary(_, _, right)) = &mut ast.filter
            && let Node::Bind(bind) = &mut **right
        {
            *bind = value;
        }
    };
    match hit {
        Some(Some((mut statement, at))) => {
            statement.binds[at] = value;
            Ok(statement)
        }
        Some(None) => {
            restore(ast, value);
            super::select(ast, dialect)
        }
        None => {
            let template = super::select(ast, dialect);
            let shaped = template.as_ref().ok().and_then(|statement| {
                let plain = statement.is_plain();
                let mut at = statement
                    .binds
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| **b == mark);
                let first = at.next()?.0;
                (plain && at.next().is_none()).then(|| (statement.clone(), first))
            });
            if let Ok(mut map) = shapes.write() {
                let bucket = map.entry(key).or_default();
                if bucket.len() < PER_COLUMN {
                    bucket.push(Shape {
                        ast: ast.clone(),
                        text: shaped,
                    });
                }
            }
            restore(ast, value);
            super::select(ast, dialect)
        }
    }
}

#[cfg(test)]
pub mod tests;

/// The select list of an `eager_load` statement: every column after the leading projection is aliased as Rails does,
/// `tN_rM` (`N` the index of its table in the list, `M` its position in that table).
fn eager_columns<D: SqlDialect, S: Sink>(ast: &SelectAst, out: &mut S) -> R {
    let mut table: Option<&'static str> = None;
    let (mut t, mut r) = (0usize, 0usize);
    for (i, node) in ast.columns.iter().enumerate() {
        if i > 0 {
            out.push(", ");
        }
        column::<D, S>(node, out)?;
        if i < ast.eager_lead {
            continue;
        }
        // The "this table has a row" marker of a left join (`"t"."id" IS NOT NULL`) is not a column Rails
        // reads: it keeps its own name and takes no `tN_rM`.
        let Some(own) = column_table(node) else {
            continue;
        };
        match table {
            None => table = Some(own),
            Some(prev) if prev != own => {
                table = Some(own);
                t += 1;
                r = 0;
            }
            Some(_) => {}
        }
        out.push(" AS ");
        out.ident(&format!("t{t}_r{r}"));
        r += 1;
    }
    Ok(())
}

/// The table a select-list column reads, looking through the casts a column read may be wrapped in.
fn column_table(node: &Node) -> Option<&'static str> {
    match node {
        Node::Column { table, .. } => Some(table),
        Node::Cast(inner, _) | Node::Aliased(inner, _) | Node::Keyed(inner, _) => {
            column_table(inner)
        }
        _ => None,
    }
}
