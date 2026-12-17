//! Turns Loco's AST into SQL text and binds: Loco's own SQL writer (D142), with no third-party
//! SQL builder behind it.

mod compound;
pub mod ddl;
pub(crate) mod dialect;
mod dml;
pub(crate) mod dot;
mod expr;
#[cfg(test)]
mod mut_tests;
pub mod reflect;
pub(crate) mod retry;
pub(crate) mod select;
pub(crate) use select::select_shaped;
#[cfg(test)]
mod snap;
pub(crate) mod sql;

use crate::ast::{DeleteAst, InsertAst, SelectAst, Statement, UpdateAst, UpdateFromAst};
use crate::error::{Dialect, Result};

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    let mut statement = select::select(ast, dialect)?;
    statement.label = ast
        .model
        .map(|m| read_label(m, ast.kind, retry::select(ast)));
    Ok(statement)
}

/// [`crate::ast::Label::with_retry`] without its global lock on the hot read path: each thread keeps the labels it has
/// seen (a handful per app: one per model and kind), found by the model name's address, so a read takes no mutex and
/// hashes nothing. A miss falls back to the interned, shared label.
fn read_label(
    model: &'static str,
    kind: crate::ast::StatementKind,
    retryable: bool,
) -> &'static crate::ast::Label {
    use crate::ast::Label;
    thread_local! {
        static SEEN: std::cell::RefCell<Vec<(usize, usize, &'static Label)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let key = (model.as_ptr() as usize, model.len());
    let hit = SEEN.try_with(|seen| {
        let mut seen = seen.borrow_mut();
        if let Some(l) = seen
            .iter()
            .find(|(p, n, l)| (*p, *n) == key && l.kind == kind && l.retryable == retryable)
        {
            return l.2;
        }
        let l = Label::with_retry(model, kind, retryable);
        seen.push((key.0, key.1, l));
        l
    });
    hit.unwrap_or_else(|_| Label::with_retry(model, kind, retryable))
}

/// Rails' limited-ids select (`eager_load` under a limit): `DISTINCT`, the key alone on SQLite, or
/// each order expression `AS alias_N` ahead of the key on Postgres (which requires an `ORDER BY`
/// expression in a `DISTINCT` select list). Returns the statement and the key's column position.
pub fn limited_ids(
    ast: &SelectAst,
    key: crate::ast::Node,
    dialect: Dialect,
) -> Result<(Statement, usize)> {
    use crate::ast::Node;
    const ALIASES: [&str; 8] = [
        "alias_0", "alias_1", "alias_2", "alias_3", "alias_4", "alias_5", "alias_6", "alias_7",
    ];
    let mut inner = ast.clone();
    let (columns, key_at) = if dialect == Dialect::Postgres {
        let mut columns: Vec<Node> = inner
            .order
            .iter()
            .zip(ALIASES)
            .map(|(o, a)| Node::Aliased(Box::new(distinct_column(o)), a))
            .collect();
        let at = columns.len();
        columns.push(key);
        (columns, at)
    } else {
        (vec![key], 0)
    };
    inner.columns = columns;
    inner.group_by = Vec::new();
    inner.distinct = true;
    drop_unused_left_joins(&mut inner);
    Ok((select(&inner, dialect)?, key_at))
}

/// A `LEFT JOIN` nothing else in the id select names cannot change which ids it returns, so it
/// is dropped (Rails keeps it only when a `where`, `order` or `having` reads the joined table).
/// The check is textual over the debug form, so it errs towards keeping the join.
fn drop_unused_left_joins(ast: &mut SelectAst) {
    let used = format!("{:?}{:?}{:?}", ast.filter, ast.order, ast.having);
    let mut kept: Vec<crate::ast::JoinAst> = Vec::new();
    for (at, join) in ast.joins.iter().enumerate() {
        let name = join.alias.unwrap_or(join.table);
        let plain = join.left && join.source.is_none() && !join.lateral;
        let named = format!("{name:?}");
        let by_join = ast
            .joins
            .iter()
            .enumerate()
            .any(|(i, j)| i != at && format!("{:?}", j.on).contains(&named));
        if !plain || used.contains(&named) || by_join {
            kept.push(join.clone());
        }
    }
    ast.joins = kept;
}

/// Render a `SELECT` with literals in place of its placeholders (Rails `to_sql`).
pub fn select_inline(ast: &SelectAst, dialect: Dialect) -> Result<String> {
    select::select_inline(ast, dialect)
}

/// A raw fragment's text with its binds written in place as literals and no parentheses
/// (Rails `sanitize_sql_array`).
pub fn sanitize_fragment(
    text: &str,
    binds: &[crate::types::Bind],
    dialect: Dialect,
) -> Result<String> {
    expr::sanitize_fragment(text, binds, dialect)
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    dml::insert(ast, dialect)
}

/// Render an `INSERT` the caller no longer needs: row values move into the statement.
pub(crate) fn insert_owned(ast: InsertAst, dialect: Dialect) -> Result<Statement> {
    dml::insert_owned(ast, dialect)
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

/// Render an `INSERT … SELECT … ON CONFLICT DO NOTHING`.
pub fn insert_select_ignore(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    dml::insert_select_with(table, columns, select, true, dialect)
}

/// Write each bind into `sql` as a literal where its placeholder stands (`?` on SQLite, `$n` on
/// PostgreSQL), skipping quoted text: what Rails sends with `prepared_statements: false`.
///
/// # Errors
/// A value with no literal form; the caller then sends the statement as it was.
/// The digits after a `$` placeholder as a number; the iterator stops after them.
fn dollar_number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> usize {
    let mut n = 0usize;
    while let Some(d) = chars.peek().and_then(|d| d.to_digit(10)) {
        n = n * 10 + d as usize;
        chars.next();
    }
    n
}

pub(crate) fn inline_binds(
    sql: &str,
    binds: &[crate::types::Bind],
    dialect: crate::error::Dialect,
) -> Result<String> {
    let mut out = String::with_capacity(sql.len() + 16);
    let mut quote: Option<char> = None;
    let mut chars = sql.chars().peekable();
    let mut next = 0;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => {
                quote = None;
                out.push(c);
            }
            (Some(_), c) => out.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                out.push(c);
            }
            (None, '?') if dialect == crate::error::Dialect::Sqlite => {
                let bind = binds
                    .get(next)
                    .ok_or_else(|| ddl::unsupported("a bind past the end", dialect))?;
                next += 1;
                out.push_str(&ddl::literal(bind, dialect)?);
            }
            (None, '$')
                if dialect != crate::error::Dialect::Sqlite
                    && chars.peek().is_some_and(char::is_ascii_digit) =>
            {
                let n = dollar_number(&mut chars);
                let bind = binds
                    .get(n.wrapping_sub(1))
                    .ok_or_else(|| ddl::unsupported("a bind past the end", dialect))?;
                out.push_str(&ddl::literal(bind, dialect)?);
            }
            (None, c) => out.push(c),
        }
    }
    Ok(out)
}

/// Rails `columns_for_distinct` for one order term: a raw text term has its trailing `ASC` / `DESC` and
/// `NULLS FIRST|LAST` removed (the select list of a `DISTINCT` cannot carry them).
fn distinct_column(order: &crate::ast::OrderAst) -> crate::ast::Node {
    use crate::ast::Node;
    match &order.expr {
        Node::Fragment {
            text,
            binds,
            retryable,
        } if order.bare => Node::Fragment {
            text: strip_direction(text),
            binds: binds.clone(),
            retryable: *retryable,
        },
        other => other.clone(),
    }
}

/// `text` without a trailing `NULLS FIRST|LAST` and `ASC|DESC` (case-insensitive, whitespace before each).
fn strip_direction(text: &str) -> String {
    let mut out = text.trim_end().to_owned();
    for _ in 0..2 {
        let lower = out.to_ascii_lowercase();
        let cut = ["nulls first", "nulls last", "asc", "desc"]
            .iter()
            .find_map(|tail| {
                let at = lower.len().checked_sub(tail.len())?;
                let head = &lower[..at];
                (lower.ends_with(tail) && head.ends_with(char::is_whitespace)).then_some(at)
            });
        match cut {
            Some(at) => out.truncate(out[..at].trim_end().len()),
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod label_bench {
    use super::read_label;
    use crate::ast::{Label, StatementKind};

    #[test]
    fn read_label_is_the_interned_label() {
        let a = read_label("Post", StatementKind::Load, true);
        assert!(std::ptr::eq(
            a,
            Label::with_retry("Post", StatementKind::Load, true)
        ));
        assert!(std::ptr::eq(
            a,
            read_label("Post", StatementKind::Load, true)
        ));
        assert!(!std::ptr::eq(
            a,
            read_label("Post", StatementKind::Load, false)
        ));
        assert!(!std::ptr::eq(
            a,
            read_label("Post", StatementKind::Count, true)
        ));
        assert!(!std::ptr::eq(
            a,
            read_label("User", StatementKind::Load, true)
        ));
    }

    /// `cargo test -p loco-orm --release label_bench::bench -- --ignored --nocapture`
    #[test]
    #[ignore = "benchmark"]
    fn bench() {
        use std::time::Instant;
        const N: usize = 2_000_000;
        let kinds = [
            StatementKind::Load,
            StatementKind::EagerLoad,
            StatementKind::Count,
        ];
        for threads in [1usize, 4] {
            for new in [false, true] {
                let t = Instant::now();
                std::thread::scope(|s| {
                    for _ in 0..threads {
                        s.spawn(|| {
                            let mut sink = 0usize;
                            for i in 0..N {
                                let k = kinds[i % 3];
                                let l = if new {
                                    read_label("Post", k, true)
                                } else {
                                    Label::with_retry("Post", k, true)
                                };
                                sink += l.retryable as usize;
                            }
                            std::hint::black_box(sink);
                        });
                    }
                });
                let ns = t.elapsed().as_secs_f64() * 1e9 / N as f64;
                println!(
                    "threads={threads} {} {ns:.1} ns/call (wall per call-per-thread)",
                    if new { "read_label" } else { "with_retry" }
                );
            }
        }
    }
}
