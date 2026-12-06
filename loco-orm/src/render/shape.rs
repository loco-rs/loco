//! The rendered-SQL cache per query shape (arch-sql-writer §3, step S8).
//!
//! A *shape* is a `SelectAst` with every bind payload erased: the text of a statement is a
//! function of the shape and the dialect alone. [`shape_walk`] writes the shape as a byte tape
//! through a [`Tape`]: hashed to find the cache entry, compared against the entry's recorded
//! tape (so a hash collision can never serve wrong SQL), or recorded when the entry is made.
//!
//! What goes on the tape is exactly what changes text: node arms, names (by content), list
//! lengths (`IN` arity), the array element of an array bind, `Const` values, whether a
//! `Contains`/`StartsWith`/`EndsWith` literal or a `LIKE ... ESCAPE` character exists, frame
//! offsets, `Keyed`/`Key` numbers, annotations, and whether `LIMIT`/`OFFSET` are present.
//! Bind payloads, the kind of a plain bind (`I32` or `I64` print the same placeholder), the
//! literals themselves and the `LIMIT`/`OFFSET` values do not.
//!
//! [`shape_key`] returns `None`, and the statement is rendered afresh, for anything unusual:
//! an invalid or pending select, an `Unencodable` bind, a `LIMIT`/`OFFSET` beyond `i64`
//! (its error is deferred to the end of a full render), an `IN` list over 64 items, and a
//! payload in the select list of a select that compares select lists
//! ([`redundant_wrapper`](super::select::redundant_wrapper), `names_its_columns` compare nodes
//! with their payloads, so there the text would depend on them).
//!
//! In debug builds every hit is also rendered in full and the two statements are compared
//! (shadow render): a mismatch means a text-affecting field is missing from the tape.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;

use super::dialect::SqlDialect;
use super::select::select_into;
use super::sql::{BindsOnly, SqlBuf};
use crate::ast::{FrameBound, FrameUnit, Node, OrderAst, SelectAst, SqlText, Statement, WindowAst};
use crate::error::{Dialect, Result};
use crate::types::{Bind, LogicalType};

/// Entries kept; the whole cache is dropped when it fills.
const CAPACITY: usize = 512;
/// An `IN` list longer than this is not cached (one entry per arity would flood it).
const MAX_IN_ITEMS: usize = 64;

/// Where a shape walk goes.
trait Tape {
    fn byte(&mut self, b: u8);
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.byte(x);
        }
    }
}

/// FNV-1a over the tape.
struct Hash(u64);

impl Tape for Hash {
    #[inline]
    fn byte(&mut self, b: u8) {
        self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// The tape of a new entry.
struct Record(Vec<u8>);

impl Tape for Record {
    fn byte(&mut self, b: u8) {
        self.0.push(b);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
}

/// Compares a walk against a recorded tape, byte for byte; no allocation.
struct Check<'a> {
    expected: &'a [u8],
    at: usize,
    same: bool,
}

impl Tape for Check<'_> {
    #[inline]
    fn byte(&mut self, b: u8) {
        if self.expected.get(self.at) != Some(&b) {
            self.same = false;
        }
        self.at += 1;
    }
}

/// Why a select has no shape.
struct NoShape;

type W = std::result::Result<(), NoShape>;

fn num<T: Tape>(t: &mut T, n: u64) {
    t.bytes(&n.to_le_bytes());
}

fn name<T: Tape>(t: &mut T, s: &str) {
    num(t, s.len() as u64);
    t.bytes(s.as_bytes());
}

fn flag<T: Tape>(t: &mut T, f: bool) {
    t.byte(u8::from(f));
}

fn opt_name<T: Tape>(t: &mut T, s: Option<&str>) {
    match s {
        Some(s) => {
            t.byte(1);
            name(t, s);
        }
        None => t.byte(0),
    }
}

fn limit<T: Tape>(t: &mut T, n: Option<u64>) -> W {
    match n {
        None => t.byte(0),
        Some(n) if i64::try_from(n).is_ok() => t.byte(1),
        // Out of range: the error is deferred in a full render.
        Some(_) => return Err(NoShape),
    }
    Ok(())
}

/// The part of a bind that reaches the text: a plain placeholder is `0`; an array (or a NULL
/// array) adds `CAST(.. AS <element>[])`.
fn bind<T: Tape>(t: &mut T, b: &Bind, strict: bool) -> W {
    if strict {
        return Err(NoShape);
    }
    match b {
        Bind::Unencodable(_) => return Err(NoShape),
        Bind::Array(element, _) | Bind::Null(LogicalType::Array(element)) => {
            t.byte(1);
            t.byte(*element as u8);
        }
        _ => t.byte(0),
    }
    Ok(())
}

fn nodes<T: Tape>(t: &mut T, list: &[Node], strict: bool) -> W {
    num(t, list.len() as u64);
    list.iter().try_for_each(|n| node(t, n, strict))
}

fn opt_node<T: Tape>(t: &mut T, n: Option<&Node>, strict: bool) -> W {
    match n {
        Some(n) => {
            t.byte(1);
            node(t, n, strict)
        }
        None => {
            t.byte(0);
            Ok(())
        }
    }
}

fn boxed<T: Tape>(t: &mut T, tag: u8, parts: &[&Node], strict: bool) -> W {
    t.byte(tag);
    parts.iter().try_for_each(|n| node(t, n, strict))
}

/// A literal that is a bind payload: only whether it is empty reaches the text. In a strict
/// position (the select list of a select that compares select lists) the payload itself does.
fn literal<T: Tape>(t: &mut T, s: &str, strict: bool) -> W {
    if strict && !s.is_empty() {
        return Err(NoShape);
    }
    flag(t, s.is_empty());
    Ok(())
}

fn order<T: Tape>(t: &mut T, o: &OrderAst, strict: bool) -> W {
    node(t, &o.expr, strict)?;
    flag(t, o.desc);
    t.byte(match o.nulls {
        None => 0,
        Some(crate::ast::Nulls::First) => 1,
        Some(crate::ast::Nulls::Last) => 2,
    });
    Ok(())
}

fn bound<T: Tape>(t: &mut T, b: FrameBound) {
    match b {
        FrameBound::UnboundedPreceding => t.byte(0),
        FrameBound::Preceding(n) => {
            t.byte(1);
            num(t, u64::from(n));
        }
        FrameBound::CurrentRow => t.byte(2),
        FrameBound::Following(n) => {
            t.byte(3);
            num(t, u64::from(n));
        }
        FrameBound::UnboundedFollowing => t.byte(4),
    }
}

fn window<T: Tape>(t: &mut T, w: &WindowAst, strict: bool) -> W {
    nodes(t, &w.partition, strict)?;
    num(t, w.order.len() as u64);
    w.order.iter().try_for_each(|o| order(t, o, strict))?;
    match w.frame {
        None => t.byte(0),
        Some((unit, from, to)) => {
            t.byte(1);
            t.byte(match unit {
                FrameUnit::Rows => 0,
                FrameUnit::Range => 1,
                FrameUnit::Groups => 2,
            });
            bound(t, from);
            bound(t, to);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn node<T: Tape>(t: &mut T, n: &Node, strict: bool) -> W {
    match n {
        Node::Column { table, column } => {
            t.byte(1);
            name(t, table);
            name(t, column);
        }
        Node::Bind(b) => {
            t.byte(2);
            bind(t, b, strict)?;
        }
        Node::Const(v) => {
            t.byte(3);
            flag(t, *v);
        }
        Node::Binary(l, op, r) => {
            t.byte(4);
            t.byte(*op as u8);
            node(t, l, strict)?;
            node(t, r, strict)?;
        }
        Node::Not(a) => boxed(t, 5, &[a], strict)?,
        Node::BitNot(a) => boxed(t, 6, &[a], strict)?,
        Node::IsNull(a) => boxed(t, 7, &[a], strict)?,
        Node::IsNotNull(a) => boxed(t, 8, &[a], strict)?,
        Node::In {
            expr,
            list,
            negated,
        } => {
            if list.len() > MAX_IN_ITEMS {
                return Err(NoShape);
            }
            t.byte(9);
            flag(t, *negated);
            node(t, expr, strict)?;
            nodes(t, list, strict)?;
        }
        Node::Between { expr, low, high } => boxed(t, 10, &[expr, low, high], strict)?,
        Node::Like {
            expr,
            pattern,
            negated,
            case_insensitive,
            escape,
        } => {
            t.byte(11);
            flag(t, *negated);
            flag(t, *case_insensitive);
            // The ESCAPE character is a bind; only its presence is text.
            if strict && escape.is_some() {
                return Err(NoShape);
            }
            flag(t, escape.is_some());
            node(t, expr, strict)?;
            node(t, pattern, strict)?;
        }
        Node::StartsWith { expr, literal: l } => {
            t.byte(12);
            literal(t, l, strict)?;
            node(t, expr, strict)?;
        }
        Node::EndsWith { expr, literal: l } => {
            t.byte(13);
            literal(t, l, strict)?;
            node(t, expr, strict)?;
        }
        Node::Contains { expr, literal: l } => {
            t.byte(14);
            literal(t, l, strict)?;
            node(t, expr, strict)?;
        }
        Node::Distinct {
            left,
            right,
            negated,
        } => {
            t.byte(15);
            flag(t, *negated);
            node(t, left, strict)?;
            node(t, right, strict)?;
        }
        Node::Case {
            operand,
            arms,
            otherwise,
        } => {
            t.byte(16);
            opt_node(t, operand.as_deref(), strict)?;
            num(t, arms.len() as u64);
            for (when, then) in arms {
                node(t, when, strict)?;
                node(t, then, strict)?;
            }
            opt_node(t, otherwise.as_deref(), strict)?;
        }
        Node::Func(f, args) => {
            t.byte(17);
            t.byte(*f as u8);
            nodes(t, args, strict)?;
        }
        Node::Over { func, window: w } => {
            t.byte(18);
            node(t, func, strict)?;
            window(t, w, strict)?;
        }
        Node::Filter { aggregate, cond } => boxed(t, 19, &[aggregate, cond], strict)?,
        Node::CountStar => t.byte(20),
        Node::Keyed(a, k) => {
            t.byte(21);
            num(t, *k as u64);
            node(t, a, strict)?;
        }
        Node::Key(k) => {
            t.byte(22);
            num(t, *k as u64);
        }
        Node::Aliased(a, alias) => {
            t.byte(23);
            name(t, alias);
            node(t, a, strict)?;
        }
        Node::AliasRef(alias) => {
            t.byte(24);
            name(t, alias);
        }
        Node::Exists { query, negated } => {
            t.byte(25);
            flag(t, *negated);
            select(t, query, strict)?;
        }
        Node::Cast(a, ty) => {
            t.byte(26);
            logical(t, *ty);
            node(t, a, strict)?;
        }
        Node::Star => t.byte(27),
        Node::Scalar(q) => {
            t.byte(28);
            select(t, q, strict)?;
        }
        Node::InQuery {
            expr,
            query,
            negated,
        } => {
            t.byte(29);
            flag(t, *negated);
            node(t, expr, strict)?;
            select(t, query, strict)?;
        }
    }
    Ok(())
}

fn logical<T: Tape>(t: &mut T, ty: LogicalType) {
    match ty {
        LogicalType::Array(e) => {
            t.byte(255);
            t.byte(e as u8);
        }
        LogicalType::Bool => t.byte(0),
        LogicalType::SmallInt => t.byte(1),
        LogicalType::Integer => t.byte(2),
        LogicalType::BigInt => t.byte(3),
        LogicalType::Real => t.byte(4),
        LogicalType::Double => t.byte(5),
        LogicalType::Decimal => t.byte(6),
        LogicalType::Text => t.byte(7),
        LogicalType::Bytes => t.byte(8),
        LogicalType::Timestamp => t.byte(9),
        LogicalType::NaiveDateTime => t.byte(10),
        LogicalType::Date => t.byte(11),
        LogicalType::Time => t.byte(12),
        LogicalType::Uuid => t.byte(13),
        LogicalType::Json => t.byte(14),
    }
}

/// One select. `strict`: an enclosing select compares select lists (compound arms, a derived
/// table), so a payload in this one's select list would change the text.
fn select<T: Tape>(t: &mut T, ast: &SelectAst, strict: bool) -> W {
    if ast.invalid.is_some() || ast.pending.is_some() {
        return Err(NoShape);
    }
    let compares = strict || ast.from.is_some() || !ast.set_ops.is_empty();
    t.byte(b'S');
    name(t, ast.table);
    match &ast.from {
        Some(inner) => {
            t.byte(1);
            select(t, inner, true)?;
        }
        None => t.byte(0),
    }
    nodes(t, &ast.columns, compares)?;
    num(t, ast.joins.len() as u64);
    for j in &ast.joins {
        flag(t, j.left);
        name(t, j.table);
        opt_name(t, j.alias);
        node(t, &j.on, false)?;
    }
    opt_node(t, ast.filter.as_ref(), false)?;
    nodes(t, &ast.group_by, false)?;
    opt_node(t, ast.having.as_ref(), false)?;
    num(t, ast.order.len() as u64);
    ast.order.iter().try_for_each(|o| order(t, o, false))?;
    limit(t, ast.limit)?;
    limit(t, ast.offset)?;
    flag(t, ast.distinct);
    match ast.lock {
        None => t.byte(0),
        Some(l) => {
            t.byte(1);
            t.byte(l.strength as u8);
            t.byte(l.wait as u8);
        }
    }
    num(t, ast.set_ops.len() as u64);
    for (op, arm) in &ast.set_ops {
        t.byte(*op as u8);
        select(t, arm, true)?;
    }
    num(t, ast.ctes.len() as u64);
    for cte in &ast.ctes {
        name(t, cte.name);
        num(t, cte.columns.len() as u64);
        cte.columns.iter().for_each(|c| name(t, c));
        flag(t, cte.recursive);
        select(t, &cte.query, false)?;
    }
    flag(t, ast.tableless);
    flag(t, ast.probe);
    num(t, ast.annotations.len() as u64);
    ast.annotations.iter().for_each(|a| name(t, a));
    Ok(())
}

fn walk<T: Tape>(t: &mut T, ast: &SelectAst, dialect: Dialect) -> W {
    t.byte(match dialect {
        Dialect::Sqlite => 0,
        Dialect::Postgres => 1,
    });
    select(t, ast, false)
}

/// The cache key of a select: the hash of its shape. `None` when it must be rendered afresh.
pub(crate) fn shape_key(ast: &SelectAst, dialect: Dialect) -> Option<u64> {
    let mut h = Hash(0xcbf2_9ce4_8422_2325);
    walk(&mut h, ast, dialect).ok()?;
    Some(h.0)
}

struct Entry {
    sql: SqlText,
    tape: Box<[u8]>,
    /// Binds of the statement, to size the next `Vec`.
    binds: usize,
}

/// A key that is already a hash.
#[derive(Default)]
struct Identity(u64);

impl Hasher for Identity {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 << 8) | u64::from(b);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

type Map = HashMap<u64, Entry, BuildHasherDefault<Identity>>;

/// The shapes seen so far, with their rendered text.
pub(crate) struct ShapeCache {
    map: RwLock<Option<Map>>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl ShapeCache {
    pub(crate) const fn new() -> Self {
        Self {
            map: RwLock::new(None),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// `(hits, misses)` since the cache was made.
    #[cfg(test)]
    pub(crate) fn stats(&self) -> (u64, u64) {
        (
            self.hits.load(Ordering::Relaxed),
            self.misses.load(Ordering::Relaxed),
        )
    }

    /// The rendered select, from the cache when its shape is known. `full` renders afresh.
    pub(crate) fn select<D: SqlDialect>(
        &self,
        ast: &SelectAst,
        full: impl Fn(&SelectAst) -> Result<Statement>,
    ) -> Result<Statement> {
        let Some(key) = shape_key(ast, D::DIALECT) else {
            return full(ast);
        };
        if let Ok(guard) = self.map.read() {
            if let Some(entry) = guard.as_ref().and_then(|m| m.get(&key)) {
                let mut check = Check {
                    expected: &entry.tape,
                    at: 0,
                    same: true,
                };
                let walked = walk(&mut check, ast, D::DIALECT).is_ok();
                if walked && check.same && check.at == entry.tape.len() {
                    let mut out = BindsOnly(Vec::with_capacity(entry.binds));
                    select_into::<D, _>(ast, &mut out)?;
                    self.hits.fetch_add(1, Ordering::Relaxed);
                    let statement = Statement {
                        sql: entry.sql.clone(),
                        binds: out.0,
                        reports: ast.reports.clone(),
                        skip_cache: ast.skip_cache,
                    };
                    #[cfg(debug_assertions)]
                    shadow(ast, &statement, &full);
                    return Ok(statement);
                }
            }
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        let statement = full(ast)?;
        let mut tape = Record(Vec::new());
        if walk(&mut tape, ast, D::DIALECT).is_ok() {
            if let Ok(mut guard) = self.map.write() {
                let map = guard.get_or_insert_with(Map::default);
                if map.len() >= CAPACITY {
                    map.clear();
                }
                map.insert(
                    key,
                    Entry {
                        sql: statement.sql.clone(),
                        tape: tape.0.into_boxed_slice(),
                        binds: statement.binds.len(),
                    },
                );
            }
        }
        Ok(statement)
    }
}

static SHAPES: ShapeCache = ShapeCache::new();
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Turns the process-wide shape cache on or off (the bench compares the two).
pub(crate) fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// The rendered select: from the process-wide cache when its shape is known and the cache is on.
pub(crate) fn cached_select<D: SqlDialect>(ast: &SelectAst) -> Result<Statement> {
    if ENABLED.load(Ordering::Relaxed) {
        SHAPES.select::<D>(ast, render_full::<D>)
    } else {
        render_full::<D>(ast)
    }
}

/// Debug builds: a hit must equal a fresh render, text and binds.
#[cfg(debug_assertions)]
fn shadow(ast: &SelectAst, hit: &Statement, full: &impl Fn(&SelectAst) -> Result<Statement>) {
    let fresh = full(ast).expect("a shape that rendered once renders again");
    // `Debug`: a NaN bind is not equal to itself.
    assert_eq!(
        (&*fresh.sql, format!("{:?}", fresh.binds)),
        (&*hit.sql, format!("{:?}", hit.binds)),
        "shape cache served a statement that differs from a fresh render: a text-affecting \
         field is missing from render/shape.rs"
    );
}

/// A fresh render, never cached; what [`cached_select`] is given for a miss.
pub(crate) fn render_full<D: SqlDialect>(ast: &SelectAst) -> Result<Statement> {
    let hint = &HINTS[usize::from(D::DIALECT == Dialect::Postgres)];
    let mut out = SqlBuf::<D>::with_capacity(
        hint.sql.load(Ordering::Relaxed).max(64),
        hint.binds.load(Ordering::Relaxed).max(2),
    );
    select_into::<D, _>(ast, &mut out)?;
    if let Some(error) = out.take_deferred() {
        return Err(error);
    }
    let (sql_len, bind_len) = out.sizes();
    // Capped, so one huge statement does not size every later buffer.
    hint.sql.fetch_max(sql_len.min(4096), Ordering::Relaxed);
    hint.binds.fetch_max(bind_len.min(64), Ordering::Relaxed);
    let mut statement = out.finish();
    statement.skip_cache = ast.skip_cache;
    statement.reports.clone_from(&ast.reports);
    Ok(statement)
}

/// The largest statement rendered so far, per dialect: the next buffer starts that big.
struct Hint {
    sql: std::sync::atomic::AtomicUsize,
    binds: std::sync::atomic::AtomicUsize,
}

static HINTS: [Hint; 2] = [
    Hint {
        sql: std::sync::atomic::AtomicUsize::new(0),
        binds: std::sync::atomic::AtomicUsize::new(0),
    },
    Hint {
        sql: std::sync::atomic::AtomicUsize::new(0),
        binds: std::sync::atomic::AtomicUsize::new(0),
    },
];

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use super::*;
    use crate::ast::{BinOp, Node, SelectAst};
    use crate::render::dialect::{Postgres, Sqlite};
    use crate::render::expr::tests::Rng;
    use crate::render::select::tests::random_select;
    use crate::types::{Bind, Element};

    const BOTH: [Dialect; 2] = [Dialect::Sqlite, Dialect::Postgres];

    fn fresh(ast: &SelectAst, d: Dialect) -> Result<Statement> {
        match d {
            Dialect::Sqlite => render_full::<Sqlite>(ast),
            Dialect::Postgres => render_full::<Postgres>(ast),
        }
    }

    fn col() -> Node {
        Node::column("posts", "id")
    }

    fn with_filter(filter: Node) -> SelectAst {
        let mut ast = SelectAst::new("posts", vec![col()]);
        ast.filter = Some(filter);
        ast
    }

    fn eq(r: Node) -> Node {
        col().binary(BinOp::Eq, r)
    }

    fn b(n: i64) -> Node {
        Node::Bind(Bind::I64(n))
    }

    fn text(s: &str) -> Node {
        Node::Bind(Bind::Text(s.into()))
    }

    /// Keys of `a` and `b` are equal exactly when their text is, on `dialects`.
    fn pair(a: &SelectAst, b: &SelectAst, dialects: &[Dialect], same: bool) {
        for &d in dialects {
            let (ta, tb) = (fresh(a, d).unwrap().sql, fresh(b, d).unwrap().sql);
            let (ka, kb) = (shape_key(a, d), shape_key(b, d));
            assert!(ka.is_some() && kb.is_some(), "{d:?}: {ta} / {tb}");
            assert_eq!(ta == tb, same, "{d:?} text: {ta} / {tb}");
            assert_eq!(ka == kb, same, "{d:?} key: {ta} / {tb}");
        }
    }

    #[test]
    fn keys_differ_exactly_when_the_text_does() {
        // Bind payloads, and the kind of a plain bind, are not text.
        pair(&with_filter(eq(b(1))), &with_filter(eq(b(2))), &BOTH, true);
        pair(
            &with_filter(eq(b(1))),
            &with_filter(eq(Node::Bind(Bind::I32(7)))),
            &BOTH,
            true,
        );
        pair(
            &with_filter(eq(text("a"))),
            &with_filter(eq(text(""))),
            &BOTH,
            true,
        );
        pair(
            &with_filter(eq(Node::Bind(Bind::Null(crate::types::LogicalType::Text)))),
            &with_filter(eq(b(3))),
            &BOTH,
            true,
        );
        // IN arity (and the empty list) is text.
        let list = |n: usize| {
            with_filter(Node::In {
                expr: Box::new(col()),
                list: (0..n).map(|i| b(i as i64)).collect(),
                negated: false,
            })
        };
        pair(&list(2), &list(2), &BOTH, true);
        pair(&list(2), &list(3), &BOTH, false);
        pair(&list(0), &list(1), &BOTH, false);
        // Literal emptiness is text; the literal is not.
        for make in [
            (|l: &str| Node::Contains {
                expr: Box::new(col()),
                literal: l.into(),
            }) as fn(&str) -> Node,
            |l| Node::StartsWith {
                expr: Box::new(col()),
                literal: l.into(),
            },
            |l| Node::EndsWith {
                expr: Box::new(col()),
                literal: l.into(),
            },
        ] {
            pair(
                &with_filter(make("a")),
                &with_filter(make("longer")),
                &BOTH,
                true,
            );
            pair(
                &with_filter(make("a")),
                &with_filter(make("")),
                &BOTH,
                false,
            );
        }
        // Array kind is text (PostgreSQL only: SQLite has no arrays).
        let array =
            |e: Element, items: Vec<Bind>| with_filter(eq(Node::Bind(Bind::Array(e, items))));
        let ints = || vec![Bind::I32(1), Bind::I32(2)];
        pair(
            &array(Element::Integer, ints()),
            &array(Element::Integer, vec![Bind::I32(9)]),
            &[Dialect::Postgres],
            true,
        );
        pair(
            &array(Element::Integer, ints()),
            &array(Element::BigInt, ints()),
            &[Dialect::Postgres],
            false,
        );
        pair(
            &array(Element::Integer, ints()),
            &with_filter(eq(Node::Bind(Bind::Null(
                crate::types::LogicalType::Array(Element::Integer),
            )))),
            &[Dialect::Postgres],
            true,
        );
        pair(
            &array(Element::Integer, ints()),
            &with_filter(eq(b(1))),
            &[Dialect::Postgres],
            false,
        );
        // LIMIT and OFFSET: presence is text, the value is not.
        let page = |limit: Option<u64>, offset: Option<u64>| {
            let mut ast = with_filter(eq(b(1)));
            ast.limit = limit;
            ast.offset = offset;
            ast
        };
        pair(&page(Some(1), None), &page(Some(500), None), &BOTH, true);
        pair(
            &page(Some(1), Some(2)),
            &page(Some(9), Some(0)),
            &BOTH,
            true,
        );
        pair(&page(Some(1), None), &page(None, None), &BOTH, false);
        pair(&page(Some(1), None), &page(Some(1), Some(1)), &BOTH, false);
        pair(&page(None, Some(1)), &page(None, None), &BOTH, false);
        // ESCAPE: its presence is text, the character is not.
        let like = |escape: Option<char>| {
            with_filter(Node::Like {
                expr: Box::new(col()),
                pattern: Box::new(text("a%")),
                negated: false,
                case_insensitive: false,
                escape,
            })
        };
        pair(&like(Some('\\')), &like(Some('!')), &BOTH, true);
        pair(&like(Some('\\')), &like(None), &BOTH, false);
        // Names and constants.
        pair(
            &with_filter(eq(b(1))),
            &with_filter(col().binary(BinOp::Ne, b(1))),
            &BOTH,
            false,
        );
        pair(
            &with_filter(Node::Const(true)),
            &with_filter(Node::Const(false)),
            &BOTH,
            false,
        );
    }

    #[test]
    fn unusual_selects_have_no_key() {
        let page = |limit: u64| {
            let mut ast = with_filter(eq(b(1)));
            ast.limit = Some(limit);
            ast
        };
        assert!(shape_key(&page(10), Dialect::Postgres).is_some());
        assert!(shape_key(&page(u64::MAX), Dialect::Postgres).is_none());
        let mut invalid = with_filter(eq(b(1)));
        invalid.invalid = Some("or over different queries".into());
        assert!(shape_key(&invalid, Dialect::Sqlite).is_none());
        let mut pending = with_filter(eq(b(1)));
        pending.pending = Some("reverse_order");
        assert!(shape_key(&pending, Dialect::Sqlite).is_none());
        assert!(shape_key(
            &with_filter(eq(Node::Bind(Bind::Unencodable("x".into())))),
            Dialect::Sqlite
        )
        .is_none());
        let big = Node::In {
            expr: Box::new(col()),
            list: (0..=MAX_IN_ITEMS as i64).map(b).collect(),
            negated: false,
        };
        assert!(shape_key(&with_filter(big), Dialect::Sqlite).is_none());
        // A payload in the select list of a derived table is compared by the writer
        // (`redundant_wrapper`), so it is part of the text.
        let inner = SelectAst::new("posts", vec![b(1)]);
        assert!(shape_key(&inner.clone().wrapped("w", vec![b(1)]), Dialect::Sqlite).is_none());
        assert!(shape_key(&inner.wrapped("w", vec![col()]), Dialect::Sqlite).is_none());
    }

    #[test]
    fn a_hit_shares_the_text_and_takes_the_new_binds() {
        for d in BOTH {
            let cache = ShapeCache::new();
            let run = |ast: &SelectAst| match d {
                Dialect::Sqlite => cache.select::<Sqlite>(ast, render_full::<Sqlite>),
                Dialect::Postgres => cache.select::<Postgres>(ast, render_full::<Postgres>),
            };
            let first = run(&with_filter(eq(b(1)))).unwrap();
            let second = run(&with_filter(eq(b(2)))).unwrap();
            let other = run(&with_filter(col().binary(BinOp::Gt, b(2)))).unwrap();
            assert_eq!(cache.stats(), (1, 2));
            assert!(Arc::ptr_eq(&first.sql.shared(), &second.sql.shared()));
            assert!(!Arc::ptr_eq(&first.sql.shared(), &other.sql.shared()));
            assert_eq!(first.binds, vec![Bind::I64(1)]);
            assert_eq!(second.binds, vec![Bind::I64(2)]);
            // Reports and the cache flag come from the select, not the entry.
            let mut flagged = with_filter(eq(b(3)));
            flagged.skip_cache = true;
            assert!(run(&flagged).unwrap().skip_cache);
            assert!(!run(&with_filter(eq(b(4)))).unwrap().skip_cache);
        }
    }

    #[test]
    fn a_full_cache_starts_over_and_a_failed_render_is_not_kept() {
        let cache = ShapeCache::new();
        let run = |ast: &SelectAst| cache.select::<Postgres>(ast, render_full::<Postgres>);
        for n in 0..CAPACITY as i64 + 5 {
            let mut ast = with_filter(eq(b(1)));
            ast.table = Box::leak(format!("t{n}").into_boxed_str());
            run(&ast).unwrap();
        }
        assert_eq!(cache.stats(), (0, CAPACITY as u64 + 5));
        // An error on the walk (a bad array element) is the writer's, hit or miss.
        let bad = with_filter(eq(Node::Bind(Bind::Array(
            Element::Integer,
            vec![Bind::Bool(true), Bind::Json(1.into())],
        ))));
        assert!(run(&bad).is_err());
        assert!(run(&bad).is_err());
    }

    /// Soundness over random selects: whenever two share a key, they render the same text
    /// (and the same number of binds). The debug shadow render checks every hit besides.
    #[test]
    fn equal_keys_mean_equal_text_over_random_selects() {
        let mut rng = Rng(0x5A11_ED00_0000_0008);
        let mut seen: HashMap<u64, (String, usize)> = HashMap::new();
        let (mut keyed, mut shared, mut none) = (0usize, 0usize, 0usize);
        for _ in 0..30_000 {
            let ast = random_select(&mut rng, 2);
            for d in BOTH {
                let Some(key) = shape_key(&ast, d) else {
                    none += 1;
                    continue;
                };
                let Ok(statement) = fresh(&ast, d) else {
                    continue;
                };
                keyed += 1;
                let value = (statement.sql.to_string(), statement.binds.len());
                match seen.get(&key) {
                    Some(old) => {
                        shared += 1;
                        assert_eq!(old, &value);
                    }
                    None => {
                        seen.insert(key, value);
                    }
                }
            }
        }
        assert!(keyed > 8_000, "only {keyed} keyed");
        assert!(shared > 50, "only {shared} shared a key");
        assert!(none > 100, "only {none} without a key");
    }

    /// The cache never changes what a select renders to: random selects, each rendered
    /// three times through one cache, are equal to a fresh render (text, binds, errors).
    #[test]
    fn cached_equals_fresh_over_random_selects() {
        let cache = ShapeCache::new();
        let mut rng = Rng(0x5A11_ED00_0000_0009);
        for _ in 0..20_000 {
            let ast = random_select(&mut rng, 2);
            for d in BOTH {
                let want = fresh(&ast, d);
                for _ in 0..3 {
                    let got = match d {
                        Dialect::Sqlite => cache.select::<Sqlite>(&ast, render_full::<Sqlite>),
                        Dialect::Postgres => {
                            cache.select::<Postgres>(&ast, render_full::<Postgres>)
                        }
                    };
                    match (&want, &got) {
                        // `Debug`: a NaN bind is not equal to itself.
                        (Ok(w), Ok(g)) => assert_eq!(format!("{w:?}"), format!("{g:?}")),
                        (Err(w), Err(g)) => assert_eq!(format!("{w:?}"), format!("{g:?}")),
                        other => panic!("{other:?}"),
                    }
                }
            }
        }
        let (hits, _) = cache.stats();
        assert!(hits > 10_000, "only {hits} hits");
    }

    // ---- payload-only twins -------------------------------------------------------------

    fn bump(b: &mut Bind) {
        match b {
            Bind::Bool(v) => *v = !*v,
            Bind::I16(v) => *v = v.wrapping_add(1),
            Bind::I32(v) => *v = v.wrapping_add(1),
            Bind::I64(v) => *v = v.wrapping_add(1),
            Bind::F32(v) => *v += 1.0,
            Bind::F64(v) => *v = if v.is_nan() { 1.0 } else { *v + 1.0 },
            Bind::Text(v) => v.push('z'),
            Bind::Bytes(v) => v.push(9),
            Bind::Array(_, items) => items.iter_mut().for_each(bump),
            _ => {}
        }
    }

    fn lit(s: &mut String) {
        if !s.is_empty() {
            s.push_str("zz");
        }
    }

    fn twin_nodes(list: &mut [Node]) {
        list.iter_mut().for_each(twin_node);
    }

    /// Changes only what the shape erases: bind payloads, non-empty literals, ESCAPE characters.
    fn twin_node(n: &mut Node) {
        match n {
            Node::Bind(b) => bump(b),
            Node::StartsWith { expr, literal }
            | Node::EndsWith { expr, literal }
            | Node::Contains { expr, literal } => {
                lit(literal);
                twin_node(expr);
            }
            Node::Like {
                expr,
                pattern,
                escape,
                ..
            } => {
                if escape.is_some() {
                    *escape = Some('!');
                }
                twin_node(expr);
                twin_node(pattern);
            }
            Node::Binary(a, _, b) => {
                twin_node(a);
                twin_node(b);
            }
            Node::Not(a)
            | Node::BitNot(a)
            | Node::IsNull(a)
            | Node::IsNotNull(a)
            | Node::Keyed(a, _)
            | Node::Aliased(a, _)
            | Node::Cast(a, _) => twin_node(a),
            Node::In { expr, list, .. } => {
                twin_node(expr);
                twin_nodes(list);
            }
            Node::Between { expr, low, high } => {
                twin_node(expr);
                twin_node(low);
                twin_node(high);
            }
            Node::Distinct { left, right, .. } => {
                twin_node(left);
                twin_node(right);
            }
            Node::Case {
                operand,
                arms,
                otherwise,
            } => {
                operand.iter_mut().for_each(|o| twin_node(o));
                for (w, t) in arms {
                    twin_node(w);
                    twin_node(t);
                }
                otherwise.iter_mut().for_each(|o| twin_node(o));
            }
            Node::Func(_, args) => twin_nodes(args),
            Node::Over { func, window } => {
                twin_node(func);
                twin_nodes(&mut window.partition);
                window.order.iter_mut().for_each(|o| twin_node(&mut o.expr));
            }
            Node::Filter { aggregate, cond } => {
                twin_node(aggregate);
                twin_node(cond);
            }
            Node::Exists { query, .. } | Node::Scalar(query) => twin_select(query),
            Node::InQuery { expr, query, .. } => {
                twin_node(expr);
                twin_select(query);
            }
            Node::Column { .. }
            | Node::Const(_)
            | Node::CountStar
            | Node::Key(_)
            | Node::AliasRef(_)
            | Node::Star => {}
        }
    }

    fn twin_select(ast: &mut SelectAst) {
        if let Some(inner) = &mut ast.from {
            twin_select(inner);
        }
        twin_nodes(&mut ast.columns);
        for j in &mut ast.joins {
            twin_node(&mut j.on);
        }
        ast.filter.iter_mut().for_each(twin_node);
        twin_nodes(&mut ast.group_by);
        ast.having.iter_mut().for_each(twin_node);
        ast.order.iter_mut().for_each(|o| twin_node(&mut o.expr));
        // In range stays in range; presence is unchanged.
        ast.limit = ast.limit.map(|n| if n < 1000 { n + 1 } else { n });
        ast.offset = ast.offset.map(|n| if n < 1000 { n + 1 } else { n });
        for (_, arm) in &mut ast.set_ops {
            twin_select(arm);
        }
        for cte in &mut ast.ctes {
            twin_select(&mut cte.query);
        }
    }

    /// An AST and its payload-only twin have equal keys, and rendering the twin through a
    /// cache that holds the original gives the twin's own fresh statement (its own binds).
    #[test]
    fn payload_only_twins_share_a_key_and_text() {
        let cache = ShapeCache::new();
        let mut rng = Rng(0x5A11_ED00_0000_000A);
        let (mut keyed, mut differing) = (0usize, 0usize);
        for _ in 0..20_000 {
            let ast = random_select(&mut rng, 2);
            let mut twin = ast.clone();
            twin_select(&mut twin);
            for d in BOTH {
                let (ka, kb) = (shape_key(&ast, d), shape_key(&twin, d));
                assert_eq!(ka, kb, "{ast:?}");
                let (Ok(a), Ok(b)) = (fresh(&ast, d), fresh(&twin, d)) else {
                    continue;
                };
                keyed += usize::from(ka.is_some());
                assert_eq!(a.sql, b.sql, "{ast:?}");
                differing += usize::from(
                    a.binds
                        .iter()
                        .zip(&b.binds)
                        .any(|(x, y)| format!("{x:?}") != format!("{y:?}")),
                );
                // Through the cache: original first, then the twin (a hit), then each equals fresh.
                let run = |s: &SelectAst| match d {
                    Dialect::Sqlite => cache.select::<Sqlite>(s, render_full::<Sqlite>),
                    Dialect::Postgres => cache.select::<Postgres>(s, render_full::<Postgres>),
                };
                run(&ast).unwrap();
                let got = run(&twin).unwrap();
                assert_eq!(format!("{got:?}"), format!("{b:?}"));
            }
        }
        assert!(keyed > 5_000, "only {keyed} keyed");
        assert!(
            differing > 3_000,
            "only {differing} twins with different binds"
        );
    }
}
