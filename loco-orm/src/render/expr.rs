//! `Node` to SQL text (arch-sql-writer §2.3, step S2).
//!
//! Phase A: the output is byte-identical to `legacy::expr` (sea-query), quirks included.
//! In particular the parenthesisation is a port of sea-query's `binary_expr` and
//! `common_inner_expr_well_known_greater_precedence` (Q4, Q5): [`prec`] says what
//! `legacy::expr` would have built, [`needs_parens`] says whether sea-query wraps it.
//! `Exists`, `Scalar` and `InQuery` (S3) write their subquery through `select::select_into`
//! (compound, `WITH` and lock included, S4).
#![allow(dead_code)] // routed through dml.rs

use super::dialect::SqlDialect;
use super::select::select_into;
use super::sql::{Sink, SinkExt, SqlBuf};
use crate::ast::ddl::CollationDef;
use crate::ast::{
    BinOp, DatePart, FrameBound, FrameUnit, Func, GroupingKind, Node, Nulls, RoundMode, TruncUnit,
    WindowAst,
};
use crate::error::{Dialect, Error, Result};
use crate::types::{Bind, LogicalType};

pub(crate) type R = Result<()>;

/// The operator an expression renders as, for parenthesisation. Mirrors the sea-query
/// `BinOper` / `UnOper` values the legacy renderer builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    And,
    Or,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Like,
    NotLike,
    Is,
    IsNot,
    In,
    NotIn,
    Escape,
    BitAnd,
    BitOr,
    Shl,
    Shr,
    /// `BinOper::Custom`: `||`, `#`, `@>`, `&&`.
    Raw(&'static str),
    /// The unary `NOT`.
    Not,
}

impl Op {
    fn text(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Mod => "%",
            Self::Like => "LIKE",
            Self::NotLike => "NOT LIKE",
            Self::Is => "IS",
            Self::IsNot => "IS NOT",
            Self::In => "IN",
            Self::NotIn => "NOT IN",
            Self::Escape => "ESCAPE",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Raw(s) => s,
            Self::Not => "NOT",
        }
    }

    fn arithmetic(self) -> bool {
        matches!(
            self,
            Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Mod
        )
    }
    fn shift(self) -> bool {
        matches!(self, Self::Shl | Self::Shr)
    }
    fn comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Gt | Self::Ge | Self::Lt | Self::Le
        )
    }
    fn is_in(self) -> bool {
        matches!(self, Self::In | Self::NotIn)
    }
    fn like(self) -> bool {
        matches!(self, Self::Like | Self::NotLike)
    }
    fn is_is(self) -> bool {
        matches!(self, Self::Is | Self::IsNot)
    }
    fn logical(self) -> bool {
        matches!(self, Self::And | Self::Or | Self::Not)
    }
    /// sea-query's `common_well_known_left_associative` (`Mod` is never built).
    fn left_associative(self) -> bool {
        matches!(
            self,
            Self::And | Self::Or | Self::Add | Self::Sub | Self::Mul
        )
    }
}

/// The class of the sea-query `Expr` a node becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prec {
    /// Column, value, function call, `CASE`, tuple, keyword: never wrapped.
    Atom,
    /// `Expr::Custom` / `CustomWithExpr` (every template, `TRUE`, `COUNT(*)`): always wrapped.
    Custom,
    /// `Expr::Unary` (`NOT`): always wrapped.
    Unary,
    /// `Expr::Binary`.
    Binary(Op),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
    /// The operand of a unary operator.
    Operand,
}

/// `common_inner_expr_well_known_greater_precedence`: the inner expression binds tighter
/// than `outer`, so no parentheses.
fn greater_precedence(inner: Prec, outer: Op) -> bool {
    match inner {
        Prec::Atom => true,
        Prec::Custom | Prec::Unary => false,
        Prec::Binary(i) => {
            if i.arithmetic() || i.shift() {
                outer.comparison() || outer.is_in() || outer.like() || outer.logical()
            } else if i.comparison() || i.is_in() || i.like() || i.is_is() {
                outer.logical()
            } else {
                false
            }
        }
    }
}

/// Port of `binary_expr`'s parenthesis decisions (and `Expr::Unary`'s, Q5).
pub(crate) fn needs_parens(inner: Prec, outer: Op, side: Side) -> bool {
    if greater_precedence(inner, outer) {
        return false;
    }
    if let Prec::Binary(i) = inner {
        if side == Side::Left && i == outer && outer.left_associative() {
            return false;
        }
        // `a LIKE b ESCAPE c` is built as `a LIKE (b ESCAPE c)` and written without them.
        if side == Side::Right && outer.like() && i == Op::Escape {
            return false;
        }
    }
    true
}

fn bin_op(op: BinOp) -> Op {
    match op {
        BinOp::Eq => Op::Eq,
        BinOp::Ne => Op::Ne,
        BinOp::Gt => Op::Gt,
        BinOp::Ge => Op::Ge,
        BinOp::Lt => Op::Lt,
        BinOp::Le => Op::Le,
        BinOp::And => Op::And,
        BinOp::Or => Op::Or,
        BinOp::Add => Op::Add,
        BinOp::Sub => Op::Sub,
        BinOp::Mul => Op::Mul,
        BinOp::Div => Op::Div,
        BinOp::Mod => Op::Mod,
        BinOp::Concat => Op::Raw("||"),
        BinOp::BitAnd => Op::BitAnd,
        BinOp::BitOr => Op::BitOr,
        BinOp::BitXor => Op::Raw("#"),
        BinOp::ShiftLeft => Op::Shl,
        BinOp::ShiftRight => Op::Shr,
        BinOp::ArrayContains | BinOp::JsonContains => Op::Raw("@>"),
        BinOp::ArrayOverlaps => Op::Raw("&&"),
        BinOp::Pg(op) => Op::Raw(op),
        // Rendered as a template, never as an operator.
        BinOp::AnyOf => Op::Raw("= ANY"),
    }
}

/// What `legacy::expr` builds for `node` on `D`, computed without rendering.
pub(crate) fn prec<D: SqlDialect>(node: &Node) -> Prec {
    match node {
        Node::Column { .. } | Node::AliasRef(_) | Node::Key(_) | Node::Cast(..) | Node::Row(_) => {
            Prec::Atom
        }
        Node::Bind(_) | Node::NoRows | Node::Fragment { .. } => Prec::Atom,
        Node::Const(_)
        | Node::BitNot(_)
        | Node::Between { .. }
        | Node::Over { .. }
        | Node::Filter { .. }
        | Node::Collate(..)
        | Node::CountStar
        | Node::Star
        | Node::TableStar(_) => Prec::Custom,
        Node::Binary(_, BinOp::BitXor, _) if D::DIALECT == Dialect::Sqlite => Prec::Binary(Op::Sub),
        Node::Binary(_, BinOp::AnyOf, _) => Prec::Custom,
        Node::Binary(_, op, _) => Prec::Binary(bin_op(*op)),
        Node::Not(_) => Prec::Unary,
        Node::IsNull(_) => Prec::Binary(Op::Is),
        Node::IsNotNull(_) => Prec::Binary(Op::IsNot),
        Node::In { list, negated, .. } => {
            if list.is_empty() {
                Prec::Custom
            } else {
                Prec::Binary(if *negated { Op::NotIn } else { Op::In })
            }
        }
        Node::Like {
            negated,
            case_insensitive,
            ..
        } => {
            if *case_insensitive && D::DIALECT == Dialect::Postgres {
                Prec::Custom
            } else {
                Prec::Binary(if *negated { Op::NotLike } else { Op::Like })
            }
        }
        Node::Regexp { .. } => Prec::Custom,
        Node::Contains { literal, .. } => {
            if literal.is_empty() {
                Prec::Custom
            } else {
                Prec::Binary(Op::Gt)
            }
        }
        Node::StartsWith { literal, .. } | Node::EndsWith { literal, .. } => {
            if literal.is_empty() {
                Prec::Custom
            } else {
                Prec::Binary(Op::Eq)
            }
        }
        Node::Distinct { negated, .. } => match D::DIALECT {
            Dialect::Sqlite => Prec::Binary(if *negated { Op::Is } else { Op::IsNot }),
            Dialect::Postgres => Prec::Custom,
        },
        Node::Case { operand, .. } => {
            if operand.is_some() {
                Prec::Custom
            } else {
                Prec::Atom
            }
        }
        Node::Func(func, _) => match func {
            Func::SumDistinct | Func::AvgDistinct => Prec::Custom,
            _ => Prec::Atom,
        },
        Node::Keyed(inner, _) | Node::Aliased(inner, _) => prec::<D>(inner),
        Node::Exists { negated, .. } => {
            if *negated {
                Prec::Unary
            } else {
                Prec::Atom
            }
        }
        Node::Scalar(_) | Node::Grouping(..) => Prec::Atom,
        Node::InQuery { negated, .. } => Prec::Binary(if *negated { Op::NotIn } else { Op::In }),
    }
}

/// `|x| * 10^digits`.
fn scaled_abs<D: SqlDialect, S: Sink>(x: &Node, scale: &str, out: &mut S) -> R {
    out.push("(ABS(");
    expr::<D, S>(x, out)?;
    out.push(&format!(") * {scale})"));
    Ok(())
}

/// The floor of the non-negative scaled value: `ROUND(a - 0.5)` rounds half away from zero, so
/// it is exact for `a >= 1`; below 1 the answer is 0 (and `ROUND(-0.5)` would be -1).
fn scaled_floor<D: SqlDialect, S: Sink>(x: &Node, scale: &str, out: &mut S) -> R {
    out.push("CASE WHEN ");
    scaled_abs::<D, S>(x, scale, out)?;
    out.push(" < 1 THEN 0 ELSE ROUND(");
    scaled_abs::<D, S>(x, scale, out)?;
    out.push(" - 0.5) END");
    Ok(())
}

/// [`Func::RoundMode`] (D1551): rounding modes built from `ROUND` (half away from zero), `ABS`
/// and `CASE`, which both dialects share, on the magnitude and with the sign put back. Exact on
/// PostgreSQL `numeric`; on SQLite the value is a double, so a tie that is not exact in binary
/// (2.675) is not seen as a tie.
fn render_round_mode<D: SqlDialect, S: Sink>(
    mode: RoundMode,
    digits: i32,
    x: &Node,
    out: &mut S,
) -> R {
    let scale = format!("{:?}", 10f64.powi(digits));
    // The magnitude, scaled, rounded; `negative` says which sign it is for (Floor and Ceiling
    // round the magnitude up on one side only).
    let magnitude = |out: &mut S, negative: bool| -> R {
        match mode {
            RoundMode::HalfDown | RoundMode::HalfEven => tie_rounded::<D, S>(mode, x, &scale, out),
            RoundMode::TowardZero | RoundMode::Floor | RoundMode::Ceiling => {
                let up = (negative && mode == RoundMode::Floor)
                    || (!negative && mode == RoundMode::Ceiling);
                scaled_floor::<D, S>(x, &scale, out)?;
                if up {
                    out.push(" + CASE WHEN ");
                    scaled_floor::<D, S>(x, &scale, out)?;
                    out.push(" < ");
                    scaled_abs::<D, S>(x, &scale, out)?;
                    out.push(" THEN 1 ELSE 0 END");
                }
                Ok(())
            }
        }
    };
    out.push("(CASE WHEN ");
    expr::<D, S>(x, out)?;
    out.push(" < 0 THEN -(");
    magnitude(out, true)?;
    out.push(&format!(") / {scale} ELSE ("));
    magnitude(out, false)?;
    out.push(&format!(") / {scale} END)"));
    Ok(())
}

/// The magnitude rounded by half-down or half-even: a tie is `a - floor(a) = 0.5`.
fn tie_rounded<D: SqlDialect, S: Sink>(mode: RoundMode, x: &Node, scale: &str, out: &mut S) -> R {
    out.push("CASE WHEN ");
    scaled_abs::<D, S>(x, scale, out)?;
    out.push(" - (");
    scaled_floor::<D, S>(x, scale, out)?;
    out.push(") = 0.5 THEN ");
    if mode == RoundMode::HalfEven {
        out.push("2 * ROUND(");
        scaled_abs::<D, S>(x, scale, out)?;
        out.push(" / 2)");
    } else {
        out.push("(");
        scaled_floor::<D, S>(x, scale, out)?;
        out.push(")");
    }
    out.push(" ELSE ROUND(");
    scaled_abs::<D, S>(x, scale, out)?;
    out.push(") END");
    Ok(())
}

fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

/// `"t"."c"`, or `"s"."t"."c"`: the table splits at the first dot only, as legacy's `col`.
fn col_ref<S: Sink>(out: &mut S, table: &str, column: &str) {
    table_ref(out, table);
    out.push_char('.');
    out.ident(column);
}

/// A table as sea-query takes it: `schema.t` is the two parts `"schema"."t"`. Pre-quoted
/// parts stay whole (`s."a.b"` is `"s"."a.b"`), as in Rails' schema-qualified names.
pub(crate) fn table_ref<S: Sink>(out: &mut S, name: &str) {
    // Only a part that BEGINS with a quote is pre-quoted (`"a.b"`, `s."a.b"`); a quote in the
    // middle of a name (`we"ird`) is an ordinary character that `ident` doubles.
    let pre_quoted = name.starts_with('"') || name.contains(".\"");
    let (schema, table) = if pre_quoted {
        super::ddl::split_table_name(name)
    } else {
        match name.split_once('.') {
            Some((schema, table)) => (Some(schema.to_owned()), table.to_owned()),
            None => (None, name.to_owned()),
        }
    };
    if let Some(schema) = schema {
        out.ident(&schema);
        out.push_char('.');
    }
    out.ident(&table);
}

/// `a, b, c` with a writer error type of [`W`] (`SinkExt::list` carries `Error`).
pub(crate) fn list_w<S: Sink, T>(
    out: &mut S,
    items: &[T],
    mut f: impl FnMut(&mut S, &T) -> R,
) -> R {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(", ");
        }
        f(out, item)?;
    }
    Ok(())
}

/// A binary expression the way sea-query writes it.
fn binary<S: Sink>(
    out: &mut S,
    op: Op,
    left: (Prec, impl FnOnce(&mut S) -> R),
    right: (Prec, impl FnOnce(&mut S) -> R),
) -> R {
    operand(out, needs_parens(left.0, op, Side::Left), left.1)?;
    out.push_char(' ');
    out.push(op.text());
    out.push_char(' ');
    operand(out, needs_parens(right.0, op, Side::Right), right.1)
}

fn operand<S: Sink>(out: &mut S, parens: bool, f: impl FnOnce(&mut S) -> R) -> R {
    if parens {
        out.push_char('(');
    }
    f(out)?;
    if parens {
        out.push_char(')');
    }
    Ok(())
}

/// `tpl`'s `atom`: parenthesise unless the node is an atom.
fn atom<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    operand(out, prec::<D>(node) != Prec::Atom, |o| {
        expr::<D, S>(node, o)
    })
}

/// A bind as a node-less operand of a binary expression (always an atom).
fn bind_owned_atom<S: Sink>(out: &mut S, bind: Bind) -> R {
    out.bind_owned(bind)?;
    Ok(())
}

/// The literal text of a bound integer or text value, for an `IN` list too long to bind.
fn inline_literal(node: &Node) -> Option<String> {
    match node {
        Node::Bind(Bind::I16(n)) => Some(n.to_string()),
        Node::Bind(Bind::I32(n)) => Some(n.to_string()),
        Node::Bind(Bind::I64(n)) => Some(n.to_string()),
        Node::Bind(Bind::Text(t)) => Some(format!("'{}'", t.replace('\'', "''"))),
        _ => None,
    }
}

fn bind_atom<S: Sink>(out: &mut S, bind: &Bind) -> R {
    if let Bind::Row(items) = bind {
        // A composite key's value: `(?, ?)`.
        out.push_char('(');
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push(", ");
            }
            bind_atom(out, item)?;
        }
        out.push_char(')');
        return Ok(());
    }
    out.bind(bind)?;
    Ok(())
}

fn text_bind_owned<S: Sink>(out: &mut S, s: String) -> R {
    out.bind_owned(Bind::Text(s))?;
    Ok(())
}

fn text_bind<S: Sink>(out: &mut S, s: &str) -> R {
    out.bind_owned(Bind::Text(s.to_string()))?;
    Ok(())
}

/// Renders `node` into a throwaway buffer: errors still surface, nothing is written
/// (legacy renders arguments it then drops).
fn check<D: SqlDialect>(node: &Node) -> R {
    expr::<D, SqlBuf<D>>(node, &mut SqlBuf::<D>::default())
}

fn call<S: Sink>(out: &mut S, name: &str, args: impl FnOnce(&mut S) -> R) -> R {
    out.push(name);
    out.push_char('(');
    args(out)?;
    out.push_char(')');
    Ok(())
}

fn frame_bound<S: Sink>(out: &mut S, bound: FrameBound) {
    match bound {
        FrameBound::UnboundedPreceding => out.push("UNBOUNDED PRECEDING"),
        FrameBound::Preceding(n) => {
            out.uint(u64::from(n));
            out.push(" PRECEDING");
        }
        FrameBound::CurrentRow => out.push("CURRENT ROW"),
        FrameBound::Following(n) => {
            out.uint(u64::from(n));
            out.push(" FOLLOWING");
        }
        FrameBound::UnboundedFollowing => out.push("UNBOUNDED FOLLOWING"),
    }
}

fn over<D: SqlDialect, S: Sink>(func: &Node, window: &WindowAst, out: &mut S) -> R {
    expr::<D, S>(func, out)?;
    out.push(" OVER ");
    if let Some((name, quoted)) = window.named {
        if quoted {
            out.ident(name);
        } else {
            out.push(name);
        }
        return Ok(());
    }
    out.push_char('(');
    window_body::<D, S>(window, out)?;
    out.push_char(')');
    Ok(())
}

/// The inside of a window definition: `PARTITION BY .. ORDER BY .. frame`.
pub(crate) fn window_body<D: SqlDialect, S: Sink>(window: &WindowAst, out: &mut S) -> R {
    let mut any = false;
    if !window.partition.is_empty() {
        out.push("PARTITION BY ");
        list_w(out, &window.partition, |o, k| atom::<D, S>(k, o))?;
        any = true;
    }
    if !window.order.is_empty() {
        if any {
            out.push_char(' ');
        }
        out.push("ORDER BY ");
        list_w(out, &window.order, |o, term| {
            atom::<D, S>(&term.expr, o)?;
            o.push(if term.desc { " DESC" } else { " ASC" });
            match term.nulls {
                None => {}
                Some(Nulls::First) => o.push(" NULLS FIRST"),
                Some(Nulls::Last) => o.push(" NULLS LAST"),
            }
            Ok(())
        })?;
        any = true;
    }
    if let Some((unit, start, end)) = window.frame {
        // A frame runs forwards; the databases reject one that cannot.
        if start == FrameBound::UnboundedFollowing && end.is_some()
            || end == Some(FrameBound::UnboundedPreceding)
        {
            return Err(Error::Configuration(
                "a window frame cannot start at UNBOUNDED FOLLOWING or end at UNBOUNDED PRECEDING"
                    .to_string(),
            ));
        }
        if any {
            out.push_char(' ');
        }
        out.push(match unit {
            FrameUnit::Rows => "ROWS",
            FrameUnit::Range => "RANGE",
            FrameUnit::Groups => "GROUPS",
        });
        match end {
            Some(end) => {
                out.push(" BETWEEN ");
                frame_bound(out, start);
                out.push(" AND ");
                frame_bound(out, end);
            }
            None => {
                out.push_char(' ');
                frame_bound(out, start);
            }
        }
    }
    Ok(())
}

/// `LIKE` and its relatives (see legacy `like`).
fn like<D: SqlDialect, S: Sink>(
    inner: &Node,
    pattern: &Node,
    negated: bool,
    case_insensitive: bool,
    escape: Option<char>,
    out: &mut S,
) -> R {
    if case_insensitive && D::DIALECT == Dialect::Postgres {
        atom::<D, S>(inner, out)?;
        out.push(if negated { " NOT ILIKE " } else { " ILIKE " });
        atom::<D, S>(pattern, out)?;
        if let Some(c) = escape {
            out.push(" ESCAPE ");
            text_bind_owned(out, c.to_string())?;
        }
        return Ok(());
    }
    // SQLite folds both sides with `lower`; `LOWER(..)` is a function call, an atom.
    let side = |node: &Node, o: &mut S| {
        if case_insensitive {
            call(o, "LOWER", |o| expr::<D, S>(node, o))
        } else {
            expr::<D, S>(node, o)
        }
    };
    let side_prec = |node: &Node| {
        if case_insensitive {
            Prec::Atom
        } else {
            prec::<D>(node)
        }
    };
    // The right operand is `pattern`, or `pattern ESCAPE c`, which sea-query writes
    // without parentheses under a LIKE.
    binary(
        out,
        if negated { Op::NotLike } else { Op::Like },
        (side_prec(inner), |o: &mut S| side(inner, o)),
        (
            if escape.is_some() {
                Prec::Binary(Op::Escape)
            } else {
                side_prec(pattern)
            },
            |o: &mut S| match escape {
                None => side(pattern, o),
                Some(c) => binary(
                    o,
                    Op::Escape,
                    (side_prec(pattern), |o: &mut S| side(pattern, o)),
                    (Prec::Atom, |o: &mut S| text_bind_owned(o, c.to_string())),
                ),
            },
        ),
    )
}

/// The `LENGTH(?)` of a literal: `length(?)`.
fn length_of<S: Sink>(out: &mut S, literal: &str) -> R {
    call(out, "length", |o| text_bind(o, literal))
}

/// Writes one expression. One arm per `Node`.
#[allow(clippy::too_many_lines)]
pub(crate) fn expr<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    let dialect = D::DIALECT;
    match node {
        Node::Column { table, column } => {
            col_ref(out, table, column);
            Ok(())
        }
        Node::Bind(bind) => bind_atom(out, bind),
        Node::Const(value) => {
            out.push(if *value { "TRUE" } else { "FALSE" });
            Ok(())
        }
        Node::NoRows => {
            out.push("(1=0)");
            Ok(())
        }
        // Rails wraps an interpolated string condition in parentheses.
        Node::Fragment { text, binds } => fragment(text, binds, out),
        // SQLite has no XOR operator: the bits of either side less the bits of both.
        Node::Binary(left, BinOp::BitXor, right) if dialect == Dialect::Sqlite => {
            let (lp, rp) = (prec::<D>(left), prec::<D>(right));
            binary(
                out,
                Op::Sub,
                (Prec::Binary(Op::BitOr), |o: &mut S| {
                    binary(
                        o,
                        Op::BitOr,
                        (lp, |o: &mut S| expr::<D, S>(left, o)),
                        (rp, |o: &mut S| expr::<D, S>(right, o)),
                    )
                }),
                (Prec::Binary(Op::BitAnd), |o: &mut S| {
                    binary(
                        o,
                        Op::BitAnd,
                        (lp, |o: &mut S| expr::<D, S>(left, o)),
                        (rp, |o: &mut S| expr::<D, S>(right, o)),
                    )
                }),
            )
        }
        Node::BitNot(inner) => {
            out.push_char('~');
            atom::<D, S>(inner, out)
        }
        Node::Binary(_, BinOp::ArrayContains | BinOp::ArrayOverlaps | BinOp::AnyOf, _)
            if dialect != Dialect::Postgres =>
        {
            Err(unsupported("array operators", dialect))
        }
        Node::Binary(_, BinOp::Pg(_), _) if dialect != Dialect::Postgres => {
            Err(unsupported("PostgreSQL value-type operators", dialect))
        }
        Node::Binary(_, BinOp::JsonContains, _) if dialect != Dialect::Postgres => {
            Err(unsupported("jsonb containment", dialect))
        }
        Node::Binary(value, BinOp::AnyOf, array) => {
            atom::<D, S>(value, out)?;
            out.push(" = ANY(");
            expr::<D, S>(array, out)?;
            out.push_char(')');
            Ok(())
        }
        Node::Binary(left, op, right) => binary(
            out,
            bin_op(*op),
            (prec::<D>(left), |o: &mut S| expr::<D, S>(left, o)),
            (prec::<D>(right), |o: &mut S| expr::<D, S>(right, o)),
        ),
        Node::Not(inner) => {
            out.push("NOT ");
            operand(
                out,
                needs_parens(prec::<D>(inner), Op::Not, Side::Operand),
                |o| expr::<D, S>(inner, o),
            )
        }
        Node::IsNull(inner) | Node::IsNotNull(inner) => {
            let op = if matches!(node, Node::IsNull(_)) {
                Op::Is
            } else {
                Op::IsNot
            };
            binary(
                out,
                op,
                (prec::<D>(inner), |o: &mut S| expr::<D, S>(inner, o)),
                (Prec::Atom, |o: &mut S| {
                    o.push("NULL");
                    Ok(())
                }),
            )
        }
        Node::In {
            expr: inner,
            list,
            negated,
        } => {
            if list.is_empty() {
                // `x IN ()` is not SQL; an empty list matches nothing.
                out.push(if *negated { "(1 = 1)" } else { "(1 = 0)" });
                return Ok(());
            }
            // A statement past the driver's variable limit is written again with its lists as
            // literals (D262): only integers and text, which have an exact literal form.
            let inline: Option<Vec<String>> = out
                .inline_lists()
                .then(|| list.iter().map(inline_literal).collect::<Option<Vec<_>>>())
                .flatten();
            if let Some(literals) = inline {
                return binary(
                    out,
                    if *negated { Op::NotIn } else { Op::In },
                    (prec::<D>(inner), |o: &mut S| expr::<D, S>(inner, o)),
                    (Prec::Atom, |o: &mut S| {
                        o.push_char('(');
                        for (i, lit) in literals.iter().enumerate() {
                            if i > 0 {
                                o.push(", ");
                            }
                            o.push(lit);
                        }
                        o.push_char(')');
                        Ok(())
                    }),
                );
            }
            // Legacy renders the list before the operand, so its error wins.
            let head = binary(
                out,
                if *negated { Op::NotIn } else { Op::In },
                (prec::<D>(inner), |o: &mut S| expr::<D, S>(inner, o)),
                (Prec::Atom, |o: &mut S| {
                    o.push_char('(');
                    list_w(o, list, |o, item| expr::<D, S>(item, o))?;
                    o.push_char(')');
                    Ok(())
                }),
            );
            match head {
                Err(first) => {
                    for item in list {
                        check::<D>(item)?;
                    }
                    Err(first)
                }
                other => other,
            }
        }
        Node::Between {
            expr: inner,
            low,
            high,
        } => {
            atom::<D, S>(inner, out)?;
            out.push(" BETWEEN ");
            atom::<D, S>(low, out)?;
            out.push(" AND ");
            atom::<D, S>(high, out)
        }
        Node::Like {
            expr: inner,
            pattern,
            negated,
            case_insensitive,
            escape,
        } => like::<D, S>(inner, pattern, *negated, *case_insensitive, *escape, out),
        Node::Regexp {
            expr: inner,
            pattern,
            negated,
            case_insensitive,
        } => {
            // Arel's visitor raises NotImplementedError off PostgreSQL; the typed
            // layer reports `Unsupported` before anything is written.
            if dialect != Dialect::Postgres {
                return Err(Error::Unsupported {
                    feature: "regexp match (~)",
                    dialect,
                });
            }
            atom::<D, S>(inner, out)?;
            out.push(match (negated, case_insensitive) {
                (false, false) => " ~ ",
                (false, true) => " ~* ",
                (true, false) => " !~ ",
                (true, true) => " !~* ",
            });
            atom::<D, S>(pattern, out)
        }
        // D56: these three never use LIKE, so they need no escaping and are
        // case-sensitive on both dialects.
        Node::Contains {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                out.push("TRUE");
                return Ok(());
            }
            let name = if dialect == Dialect::Sqlite {
                "instr"
            } else {
                "strpos"
            };
            binary(
                out,
                Op::Gt,
                (Prec::Atom, |o: &mut S| {
                    call(o, name, |o| {
                        expr::<D, S>(inner, o)?;
                        o.push(", ");
                        text_bind(o, literal)
                    })
                }),
                (Prec::Atom, |o: &mut S| bind_owned_atom(o, Bind::I32(0))),
            )
        }
        Node::StartsWith {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                out.push("TRUE");
                return Ok(());
            }
            binary(
                out,
                Op::Eq,
                (Prec::Atom, |o: &mut S| match dialect {
                    Dialect::Sqlite => call(o, "substr", |o| {
                        expr::<D, S>(inner, o)?;
                        o.push(", ");
                        bind_owned_atom(o, Bind::I32(1))?;
                        o.push(", ");
                        length_of(o, literal)
                    }),
                    Dialect::Postgres => call(o, "left", |o| {
                        expr::<D, S>(inner, o)?;
                        o.push(", ");
                        length_of(o, literal)
                    }),
                }),
                (Prec::Atom, |o: &mut S| text_bind(o, literal)),
            )
        }
        Node::EndsWith {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                out.push("TRUE");
                return Ok(());
            }
            binary(
                out,
                Op::Eq,
                (Prec::Atom, |o: &mut S| match dialect {
                    Dialect::Sqlite => call(o, "substr", |o| {
                        expr::<D, S>(inner, o)?;
                        o.push(", ");
                        binary(
                            o,
                            Op::Sub,
                            (Prec::Atom, |o: &mut S| bind_owned_atom(o, Bind::I32(0))),
                            (Prec::Atom, |o: &mut S| length_of(o, literal)),
                        )
                    }),
                    Dialect::Postgres => call(o, "right", |o| {
                        expr::<D, S>(inner, o)?;
                        o.push(", ");
                        length_of(o, literal)
                    }),
                }),
                (Prec::Atom, |o: &mut S| text_bind(o, literal)),
            )
        }
        Node::Distinct {
            left,
            right,
            negated,
        } => match dialect {
            // SQLite's `IS` and `IS NOT` compare any two values NULL-safely.
            Dialect::Sqlite => binary(
                out,
                if *negated { Op::Is } else { Op::IsNot },
                (prec::<D>(left), |o: &mut S| expr::<D, S>(left, o)),
                (prec::<D>(right), |o: &mut S| expr::<D, S>(right, o)),
            ),
            Dialect::Postgres => {
                atom::<D, S>(left, out)?;
                out.push(if *negated {
                    " IS NOT DISTINCT FROM "
                } else {
                    " IS DISTINCT FROM "
                });
                atom::<D, S>(right, out)
            }
        },
        Node::Case {
            operand: Some(operand),
            arms,
            otherwise,
        } => {
            out.push("CASE ");
            atom::<D, S>(operand, out)?;
            for (candidate, value) in arms {
                out.push(" WHEN ");
                atom::<D, S>(candidate, out)?;
                out.push(" THEN ");
                atom::<D, S>(value, out)?;
            }
            if let Some(value) = otherwise {
                out.push(" ELSE ");
                atom::<D, S>(value, out)?;
            }
            out.push(" END");
            Ok(())
        }
        Node::Case {
            operand: None,
            arms,
            otherwise,
        } => {
            out.push("(CASE");
            for (cond, value) in arms {
                out.push(" WHEN (");
                expr::<D, S>(cond, out)?;
                out.push(") THEN ");
                expr::<D, S>(value, out)?;
            }
            if let Some(value) = otherwise {
                out.push(" ELSE ");
                expr::<D, S>(value, out)?;
            }
            out.push(" END)");
            Ok(())
        }
        Node::Func(func, args) => function::<D, S>(*func, args, out),
        Node::Over { func, window } => over::<D, S>(func, window, out),
        Node::Filter { aggregate, cond } => {
            expr::<D, S>(aggregate, out)?;
            out.push(" FILTER (WHERE ");
            expr::<D, S>(cond, out)?;
            out.push_char(')');
            Ok(())
        }
        Node::CountStar => {
            out.push("COUNT(*)");
            Ok(())
        }
        Node::Star => {
            out.push_char('*');
            Ok(())
        }
        Node::TableStar(table) => {
            out.ident(table);
            out.push(".*");
            Ok(())
        }
        Node::Grouping(kind, items) => {
            if D::DIALECT == Dialect::Sqlite {
                return Err(unsupported(
                    match kind {
                        GroupingKind::Cube => "CUBE",
                        GroupingKind::Rollup => "ROLLUP",
                        GroupingKind::Sets => "GROUPING SETS",
                    },
                    D::DIALECT,
                ));
            }
            out.push(match kind {
                GroupingKind::Cube => "CUBE (",
                GroupingKind::Rollup => "ROLLUP (",
                GroupingKind::Sets => "GROUPING SETS (",
            });
            list_w(out, items, |out, item| expr::<D, S>(item, out))?;
            out.push_char(')');
            Ok(())
        }
        Node::Row(items) => {
            out.push_char('(');
            list_w(out, items, |out, item| expr::<D, S>(item, out))?;
            out.push_char(')');
            Ok(())
        }
        Node::Keyed(inner, _) | Node::Aliased(inner, _) => expr::<D, S>(inner, out),
        Node::AliasRef(name) => {
            out.ident(name);
            Ok(())
        }
        Node::Key(n) => {
            out.push("\"__k");
            out.uint(*n as u64);
            out.push_char('"');
            Ok(())
        }
        Node::Exists { query, negated } => {
            if *negated {
                out.push("NOT ");
            }
            out.push("EXISTS(");
            select_into::<D, S>(query, out)?;
            out.push_char(')');
            Ok(())
        }
        Node::Scalar(query) => {
            out.push_char('(');
            select_into::<D, S>(query, out)?;
            out.push_char(')');
            Ok(())
        }
        Node::InQuery {
            expr: inner,
            query,
            negated,
        } => binary(
            out,
            if *negated { Op::NotIn } else { Op::In },
            (prec::<D>(inner), |o: &mut S| expr::<D, S>(inner, o)),
            (Prec::Atom, |o: &mut S| {
                o.push_char('(');
                select_into::<D, S>(query, o)?;
                o.push_char(')');
                Ok(())
            }),
        ),
        Node::Collate(inner, collation) => {
            let name = match (collation, dialect) {
                (CollationDef::Binary, Dialect::Postgres) => "\"C\"".to_owned(),
                (CollationDef::Binary, _) => "BINARY".to_owned(),
                (CollationDef::NoCase, Dialect::Postgres) => {
                    return Err(unsupported(
                        "Collation::NoCase (use lower(col) or a nondeterministic collation)",
                        dialect,
                    ));
                }
                (CollationDef::NoCase, _) => "NOCASE".to_owned(),
                (CollationDef::Named(name), _) => {
                    let mut quoted = SqlBuf::<D>::default();
                    quoted.ident(name);
                    quoted.as_sql().to_owned()
                }
            };
            operand(out, prec::<D>(inner) != Prec::Atom, |o| {
                expr::<D, S>(inner, o)
            })?;
            out.push(" COLLATE ");
            out.push(&name);
            Ok(())
        }
        Node::Cast(inner, to) => {
            let name = match to {
                LogicalType::BigInt => "BIGINT",
                LogicalType::Integer => "INTEGER",
                LogicalType::Double => "DOUBLE PRECISION",
                LogicalType::Text => "TEXT",
                // SQLite has no exact decimal storage: `REAL` is a double (about 15-17
                // significant digits), and the decode reads it back as its shortest decimal form.
                LogicalType::Decimal if dialect == Dialect::Sqlite => "REAL",
                LogicalType::Decimal => "NUMERIC",
                _ => return Err(unsupported("cast to this type", dialect)),
            };
            call(out, "CAST", |o| {
                operand(o, prec::<D>(inner) != Prec::Atom, |o| {
                    expr::<D, S>(inner, o)
                })?;
                o.push(" AS ");
                o.push(name);
                Ok(())
            })
        }
    }
}

fn extract<D: SqlDialect, S: Sink>(part: DatePart, args: &[Node], out: &mut S) -> R {
    let Some(arg) = args.first() else {
        return Err(Error::Configuration(
            "function called without an argument".to_string(),
        ));
    };
    if D::DIALECT == Dialect::Sqlite {
        // SQLite has no EXTRACT: read the field with `strftime` (D956). The text is the integer
        // field, so cast it; `Date` is the calendar date itself.
        if part == DatePart::Date {
            out.push("date(");
            expr::<D, S>(arg, out)?;
            out.push_char(')');
            return Ok(());
        }
        out.push("CAST(strftime('");
        out.push(match part {
            DatePart::Year => "%Y",
            DatePart::Month => "%m",
            DatePart::Day => "%d",
            DatePart::Hour => "%H",
            DatePart::Minute => "%M",
            DatePart::Second => "%S",
            DatePart::DayOfWeek => "%w",
            DatePart::DayOfYear => "%j",
            _ => "%s",
        });
        out.push("', ");
        expr::<D, S>(arg, out)?;
        out.push(") AS INTEGER)");
        return Ok(());
    }
    out.push("EXTRACT(");
    out.push(match part {
        DatePart::Year => "YEAR",
        DatePart::Month => "MONTH",
        DatePart::Day => "DAY",
        DatePart::Hour => "HOUR",
        DatePart::Minute => "MINUTE",
        DatePart::Second => "SECOND",
        DatePart::DayOfWeek => "DOW",
        DatePart::DayOfYear => "DOY",
        DatePart::Epoch => "EPOCH",
        DatePart::Date => "DATE",
    });
    out.push(" FROM ");
    expr::<D, S>(arg, out)?;
    out.push_char(')');
    Ok(())
}

/// A JSON number or string at a key path, NULL when the value there is of another type, so
/// `"42"` is not the number 42 on either dialect (D643). SQLite reads it with `json_extract`
/// behind a `json_type` guard; PostgreSQL with `jsonb_extract_path[_text]` behind
/// `jsonb_typeof`.
fn json_at<D: SqlDialect, S: Sink>(kind: Func, args: &[Node], out: &mut S) -> R {
    let bad = || Error::Configuration("a JSON path needs a document and text keys".to_string());
    let (doc, keys) = args.split_first().ok_or_else(bad)?;
    let mut names = Vec::with_capacity(keys.len());
    for key in keys {
        match key {
            Node::Bind(Bind::Text(k)) if !k.contains('"') => names.push(k.as_str()),
            _ => return Err(bad()),
        }
    }
    if names.is_empty() {
        return Err(bad());
    }
    let lit = |t: &str| format!("'{}'", t.replace('\'', "''"));
    match D::DIALECT {
        Dialect::Sqlite => {
            let path = lit(&format!(
                "${}",
                names
                    .iter()
                    .map(|k| format!(".\"{k}\""))
                    .collect::<String>()
            ));
            out.push("CASE WHEN json_type(");
            expr::<D, S>(doc, out)?;
            out.push(&format!(", {path}) "));
            out.push(match kind {
                Func::JsonNumberAt => "IN ('integer', 'real')",
                Func::JsonBoolAt => "IN ('true', 'false')",
                _ => "= 'text'",
            });
            out.push(" THEN json_extract(");
            expr::<D, S>(doc, out)?;
            out.push(&format!(", {path}) END"));
        }
        Dialect::Postgres => {
            let keys: String = names.iter().map(|k| format!(", {}", lit(k))).collect();
            out.push("CASE WHEN jsonb_typeof(jsonb_extract_path(");
            expr::<D, S>(doc, out)?;
            out.push(&format!(
                "{keys})) = '{}' THEN jsonb_extract_path_text(",
                match kind {
                    Func::JsonNumberAt => "number",
                    Func::JsonBoolAt => "boolean",
                    _ => "string",
                }
            ));
            expr::<D, S>(doc, out)?;
            out.push(&format!(
                "{keys}){} END",
                match kind {
                    Func::JsonNumberAt => "::float8",
                    Func::JsonBoolAt => "::boolean",
                    _ => "",
                }
            ));
        }
    }
    Ok(())
}

fn days_between<D: SqlDialect, S: Sink>(args: &[Node], out: &mut S) -> R {
    let [later, earlier] = args else {
        return Err(Error::Configuration(
            "days_between needs two arguments".to_string(),
        ));
    };
    let (open, mid, close) = match D::DIALECT {
        Dialect::Sqlite => (
            "CAST(julianday(date(",
            ")) - julianday(date(",
            ")) AS INTEGER)",
        ),
        Dialect::Postgres => ("(CAST(", " AS DATE) - CAST(", " AS DATE))"),
    };
    out.push(open);
    expr::<D, S>(later, out)?;
    out.push(mid);
    expr::<D, S>(earlier, out)?;
    out.push(close);
    Ok(())
}

/// `name(CAST(config AS regconfig), rest..)`: a full-text function that takes the text search
/// configuration first. PostgreSQL only.
fn ts_config<D: SqlDialect, S: Sink>(name: &str, args: &[Node], out: &mut S) -> R {
    if D::DIALECT != Dialect::Postgres {
        return Err(unsupported("full-text search", D::DIALECT));
    }
    let Some((config, rest)) = args.split_first() else {
        return Err(Error::Configuration(
            "function called without an argument".to_string(),
        ));
    };
    out.push(name);
    out.push("(CAST(");
    expr::<D, S>(config, out)?;
    out.push(" AS regconfig)");
    for arg in rest {
        out.push(", ");
        expr::<D, S>(arg, out)?;
    }
    out.push_char(')');
    Ok(())
}

fn function<D: SqlDialect, S: Sink>(func: Func, args: &[Node], out: &mut S) -> R {
    if let Func::Extract(part) = func {
        return extract::<D, S>(part, args, out);
    }
    if matches!(
        func,
        Func::JsonNumberAt | Func::JsonTextAt | Func::JsonBoolAt
    ) {
        return json_at::<D, S>(func, args, out);
    }
    if let Func::TsSetWeight(weight) = func {
        if D::DIALECT != Dialect::Postgres {
            return Err(unsupported("full-text search", D::DIALECT));
        }
        let Some(vector) = args.first() else {
            return Err(Error::Configuration(
                "function called without an argument".to_string(),
            ));
        };
        out.push("setweight(");
        expr::<D, S>(vector, out)?;
        out.push(&format!(", '{weight}')"));
        return Ok(());
    }
    if let Func::MultirangeRead = func {
        let Some(x) = args.first() else {
            return Err(Error::Configuration(
                "function called without an argument".to_string(),
            ));
        };
        if D::DIALECT != Dialect::Postgres {
            return Err(unsupported("multirange columns", D::DIALECT));
        }
        out.push("CASE WHEN ");
        expr::<D, S>(x, out)?;
        out.push(" IS NULL THEN NULL ELSE ARRAY(SELECT unnest(");
        expr::<D, S>(x, out)?;
        out.push(")) END");
        return Ok(());
    }
    if let Func::TsConfig(name) = func {
        return ts_config::<D, S>(name, args, out);
    }
    if let Func::DaysBetween = func {
        return days_between::<D, S>(args, out);
    }
    let missing = || Error::Configuration("function called without an argument".to_string());
    if let Func::AddDays(days) = func {
        let Some(date) = args.first() else {
            return Err(missing());
        };
        match D::DIALECT {
            Dialect::Sqlite => {
                out.push("date(");
                expr::<D, S>(date, out)?;
                out.push(&format!(", '{days:+} day')"));
            }
            Dialect::Postgres => {
                out.push("CAST(");
                expr::<D, S>(date, out)?;
                out.push(&format!(" + INTERVAL '{days} day' AS DATE)"));
            }
        }
        return Ok(());
    }
    if let Func::RoundMode(mode, digits) = func {
        let Some(x) = args.first() else {
            return Err(missing());
        };
        return render_round_mode::<D, S>(mode, digits, x, out);
    }
    if func == Func::SecondsBetween {
        let (Some(later), Some(earlier)) = (args.first(), args.get(1)) else {
            return Err(missing());
        };
        match D::DIALECT {
            Dialect::Sqlite => {
                out.push("CAST(ROUND((julianday(");
                expr::<D, S>(later, out)?;
                out.push(") - julianday(");
                expr::<D, S>(earlier, out)?;
                // Round to the millisecond first: a julian day is a double with ~40 microseconds of
                // resolution, so a whole 5 seconds comes out as 4.99996 and truncates to 4.
                out.push(")) * 86400000.0) / 1000 AS INTEGER)");
            }
            Dialect::Postgres => {
                out.push("CAST(FLOOR(EXTRACT(EPOCH FROM (");
                expr::<D, S>(later, out)?;
                out.push(" - ");
                expr::<D, S>(earlier, out)?;
                out.push("))) AS BIGINT)");
            }
        }
        return Ok(());
    }
    if let Func::DateTrunc(unit) = func {
        let Some(arg) = args.first() else {
            return Err(missing());
        };
        match D::DIALECT {
            Dialect::Sqlite => {
                out.push(match unit {
                    TruncUnit::Hour => "strftime('%Y-%m-%d %H:00:00', ",
                    TruncUnit::Day => "strftime('%Y-%m-%d 00:00:00', ",
                    TruncUnit::Month => "strftime('%Y-%m-01 00:00:00', ",
                    TruncUnit::Year => "strftime('%Y-01-01 00:00:00', ",
                });
                expr::<D, S>(arg, out)?;
                out.push_char(')');
            }
            Dialect::Postgres => {
                out.push(match unit {
                    TruncUnit::Hour => "date_trunc('hour', ",
                    TruncUnit::Day => "date_trunc('day', ",
                    TruncUnit::Month => "date_trunc('month', ",
                    TruncUnit::Year => "date_trunc('year', ",
                });
                expr::<D, S>(arg, out)?;
                out.push_char(')');
            }
        }
        return Ok(());
    }
    if func == Func::Date {
        let Some(arg) = args.first() else {
            return Err(missing());
        };
        return match D::DIALECT {
            Dialect::Sqlite => {
                out.push("date(");
                expr::<D, S>(arg, out)?;
                out.push_char(')');
                Ok(())
            }
            Dialect::Postgres => {
                out.push("CAST(");
                expr::<D, S>(arg, out)?;
                out.push(" AS DATE)");
                Ok(())
            }
        };
    }
    // Legacy renders every argument, then uses the first (or all, for COALESCE) and
    // drops the rest: the dropped ones are checked for errors and written nowhere.
    let (name, distinct, used) = match func {
        Func::Count => ("COUNT", false, 1),
        Func::CountDistinct => ("COUNT", true, 1),
        Func::Sum => ("SUM", false, 1),
        Func::SumDistinct => ("SUM", true, 1),
        Func::Avg => ("AVG", false, 1),
        Func::AvgDistinct => ("AVG", true, 1),
        Func::Min => ("MIN", false, 1),
        Func::Max => ("MAX", false, 1),
        Func::Lower => ("LOWER", false, 1),
        Func::Upper => ("UPPER", false, 1),
        Func::RTrim => ("RTRIM", false, 1),
        Func::LTrim => ("LTRIM", false, 1),
        Func::Trim => ("TRIM", false, 1),
        Func::Length => ("length", false, 1),
        Func::Abs => ("ABS", false, 1),
        Func::Round => ("ROUND", false, 2),
        Func::RowNumber => ("ROW_NUMBER", false, 0),
        Func::Rank => ("RANK", false, 0),
        Func::DenseRank => ("DENSE_RANK", false, 0),
        Func::Lag => ("LAG", false, 1),
        Func::Lead => ("LEAD", false, 1),
        Func::LagBy => ("LAG", false, 3),
        Func::LeadBy => ("LEAD", false, 3),
        Func::FirstValue => ("FIRST_VALUE", false, 1),
        Func::LastValue => ("LAST_VALUE", false, 1),
        Func::Ntile => ("NTILE", false, 1),
        Func::Pg(name) => {
            if D::DIALECT != Dialect::Postgres {
                return Err(unsupported("PostgreSQL functions", D::DIALECT));
            }
            (name, false, usize::MAX)
        }
        Func::Date
        | Func::Extract(_)
        | Func::JsonNumberAt
        | Func::JsonTextAt
        | Func::JsonBoolAt
        | Func::DateTrunc(_)
        | Func::DaysBetween
        | Func::SecondsBetween
        | Func::RoundMode(..)
        | Func::TsConfig(_)
        | Func::TsSetWeight(_)
        | Func::MultirangeRead
        | Func::AddDays(_) => {
            unreachable!("rendered above")
        }
        Func::Coalesce => ("COALESCE", false, usize::MAX),
        // SQLite's scalar `MAX(a, b)` / `MIN(a, b)` are PostgreSQL's `GREATEST` / `LEAST`.
        Func::Greatest => match D::DIALECT {
            Dialect::Sqlite => ("MAX", false, usize::MAX),
            Dialect::Postgres => ("GREATEST", false, usize::MAX),
        },
        Func::Least => match D::DIALECT {
            Dialect::Sqlite => ("MIN", false, usize::MAX),
            Dialect::Postgres => ("LEAST", false, usize::MAX),
        },
    };
    let used = used.min(args.len());
    if used == 0 && !matches!(func, Func::RowNumber | Func::Rank | Func::DenseRank) {
        // Every other function needs its first argument (after the others are checked).
        for arg in args {
            check::<D>(arg)?;
        }
        return Err(missing());
    }
    out.push(name);
    out.push_char('(');
    if distinct {
        out.push("DISTINCT ");
    }
    list_w(out, &args[..used], |o, arg| expr::<D, S>(arg, o))?;
    out.push_char(')');
    for arg in &args[used..] {
        check::<D>(arg)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;

/// Write a raw fragment: each `?` outside a quoted string takes the next bind.
fn fragment<S: Sink>(text: &str, binds: &[Bind], out: &mut S) -> R {
    let mut next = binds.iter();
    let mut quote: Option<char> = None;
    let mut chunk = String::from("(");
    for c in text.chars() {
        match (quote, c) {
            (None, '\'' | '"') => {
                quote = Some(c);
                chunk.push(c);
            }
            (Some(q), c) if c == q => {
                quote = None;
                chunk.push(c);
            }
            (None, '?') => {
                out.push(&chunk);
                chunk.clear();
                let bind = next
                    .next()
                    .ok_or_else(|| Error::Configuration(format!("too few binds for `{text}`")))?;
                out.bind(bind)?;
            }
            _ => chunk.push(c),
        }
    }
    if next.next().is_some() {
        return Err(Error::Configuration(format!("too many binds for `{text}`")));
    }
    chunk.push(')');
    out.push(&chunk);
    Ok(())
}

/// D1427: a frozen transcript of the forms the seeded generator never reaches (rounding
/// modes, date parts, JSON paths, full-text calls, fragments, dialect-only operators and
/// `IN` lists written as literals), plus targeted select tests. Re-bless with
/// `cargo test -p loco-orm --lib bless_expr_golden -- --ignored` and read the diff.
#[cfg(test)]
mod golden {
    use super::*;
    use crate::ast::{
        DeleteAst, LockAst, LockStrength, LockWait, OrderAst, SelectAst, SetOp, TruncUnit,
    };
    use crate::render::dialect::{Postgres, Sqlite};
    use crate::render::sql::SqlBuf;

    const GOLDEN: &str = include_str!("testdata/st_expr_golden.txt");

    fn c(name: &'static str) -> Node {
        Node::Column {
            table: "t",
            column: name,
        }
    }
    fn txt(s: &str) -> Node {
        Node::Bind(Bind::Text(s.to_string()))
    }
    fn int(n: i64) -> Node {
        Node::Bind(Bind::I64(n))
    }
    fn plus(a: Node, b: Node) -> Node {
        a.binary(BinOp::Add, b)
    }

    fn cases() -> Vec<(String, Node)> {
        let mut v: Vec<(String, Node)> = Vec::new();
        let mut add = |label: &str, node: Node| v.push((label.to_string(), node));
        for mode in [
            RoundMode::HalfDown,
            RoundMode::HalfEven,
            RoundMode::TowardZero,
            RoundMode::Floor,
            RoundMode::Ceiling,
        ] {
            for digits in [0, 2, -1] {
                add(
                    &format!("round {mode:?} {digits}"),
                    Node::Func(Func::RoundMode(mode, digits), vec![c("n")]),
                );
            }
        }
        add(
            "between of sum",
            Node::Between {
                expr: Box::new(plus(c("a"), c("b"))),
                low: Box::new(int(1)),
                high: Box::new(plus(c("a"), int(2))),
            },
        );
        add(
            "bitnot of sum",
            Node::BitNot(Box::new(plus(c("a"), c("b")))),
        );
        add(
            "cast of sum",
            Node::Cast(Box::new(plus(c("a"), c("b"))), LogicalType::Text),
        );
        add(
            "cast of column",
            Node::Cast(Box::new(c("a")), LogicalType::Text),
        );
        add(
            "in list",
            Node::In {
                expr: Box::new(c("a")),
                list: vec![int(1), int(2), int(3)],
                negated: false,
            },
        );
        add(
            "not in empty",
            Node::In {
                expr: Box::new(c("a")),
                list: vec![],
                negated: true,
            },
        );
        add(
            "composite key bind",
            c("a").binary(
                BinOp::Eq,
                Node::Bind(Bind::Row(vec![Bind::I64(1), Bind::I64(2), Bind::I64(3)])),
            ),
        );
        add(
            "contains",
            Node::Contains {
                expr: Box::new(c("a")),
                literal: "x".into(),
            },
        );
        add(
            "contains empty",
            Node::Contains {
                expr: Box::new(c("a")),
                literal: String::new(),
            },
        );
        add(
            "starts",
            Node::StartsWith {
                expr: Box::new(c("a")),
                literal: "x".into(),
            },
        );
        add(
            "ends",
            Node::EndsWith {
                expr: Box::new(c("a")),
                literal: "xy".into(),
            },
        );
        add(
            "array contains",
            c("a").binary(BinOp::ArrayContains, c("b")),
        );
        add(
            "array overlaps",
            c("a").binary(BinOp::ArrayOverlaps, c("b")),
        );
        add("any of", c("a").binary(BinOp::AnyOf, c("b")));
        add("pg operator", c("a").binary(BinOp::Pg("&&"), c("b")));
        add("json contains", c("a").binary(BinOp::JsonContains, c("b")));
        add(
            "regexp",
            Node::Regexp {
                expr: Box::new(c("a")),
                pattern: Box::new(txt("^a")),
                negated: false,
                case_insensitive: true,
            },
        );
        for kind in [GroupingKind::Cube, GroupingKind::Rollup, GroupingKind::Sets] {
            add(
                &format!("grouping {kind:?}"),
                Node::Grouping(kind, vec![c("a"), c("b")]),
            );
        }
        add("row", Node::Row(vec![c("a"), int(1)]));
        for part in [
            DatePart::Year,
            DatePart::Month,
            DatePart::Day,
            DatePart::Hour,
            DatePart::Minute,
            DatePart::Second,
            DatePart::DayOfWeek,
            DatePart::DayOfYear,
            DatePart::Epoch,
            DatePart::Date,
        ] {
            add(
                &format!("extract {part:?}"),
                Node::Func(Func::Extract(part), vec![c("at")]),
            );
        }
        add(
            "extract no arg",
            Node::Func(Func::Extract(DatePart::Year), vec![]),
        );
        for f in [Func::JsonNumberAt, Func::JsonTextAt, Func::JsonBoolAt] {
            add(
                &format!("json {f:?}"),
                Node::Func(f, vec![c("doc"), txt("a"), txt("b'c")]),
            );
        }
        add(
            "json quote key",
            Node::Func(Func::JsonTextAt, vec![c("doc"), txt("a\"b")]),
        );
        add("json no keys", Node::Func(Func::JsonTextAt, vec![c("doc")]));
        add(
            "json non-text key",
            Node::Func(Func::JsonTextAt, vec![c("doc"), int(1)]),
        );
        add(
            "ts_config",
            Node::Func(Func::TsConfig("to_tsvector"), vec![txt("english"), c("a")]),
        );
        add(
            "ts_config no arg",
            Node::Func(Func::TsConfig("to_tsvector"), vec![]),
        );
        add(
            "ts_setweight",
            Node::Func(Func::TsSetWeight('A'), vec![c("v")]),
        );
        add("multirange", Node::Func(Func::MultirangeRead, vec![c("m")]));
        add(
            "seconds_between",
            Node::Func(Func::SecondsBetween, vec![c("a"), c("b")]),
        );
        add(
            "seconds_between 1 arg",
            Node::Func(Func::SecondsBetween, vec![c("a")]),
        );
        add("date", Node::Func(Func::Date, vec![c("a")]));
        add("date no arg", Node::Func(Func::Date, vec![]));
        add("add_days", Node::Func(Func::AddDays(-3), vec![c("a")]));
        add(
            "days_between",
            Node::Func(Func::DaysBetween, vec![c("a"), c("b")]),
        );
        add(
            "date_trunc",
            Node::Func(Func::DateTrunc(TruncUnit::Month), vec![c("a")]),
        );
        add(
            "pg function",
            Node::Func(Func::Pg("jsonb_typeof"), vec![c("a")]),
        );
        add("count no arg", Node::Func(Func::Count, vec![]));
        add("row_number", Node::Func(Func::RowNumber, vec![]));
        add("least", Node::Func(Func::Least, vec![c("a"), c("b")]));
        add(
            "lower extra arg",
            Node::Func(Func::Lower, vec![c("a"), c("b")]),
        );
        add(
            "fragment",
            Node::Fragment {
                text: "a = ? AND b = '?' AND c = \"?\" AND d = ?".into(),
                binds: vec![Bind::I64(1), Bind::I64(2)],
            },
        );
        add(
            "fragment quote in quote",
            Node::Fragment {
                text: "a = 'it\"s ?' AND b = ?".into(),
                binds: vec![Bind::I64(7)],
            },
        );
        add(
            "fragment too few",
            Node::Fragment {
                text: "a = ?".into(),
                binds: vec![],
            },
        );
        add(
            "fragment too many",
            Node::Fragment {
                text: "a = 1".into(),
                binds: vec![Bind::I64(1)],
            },
        );
        v
    }

    fn render(dialect: Dialect, filter: Node) -> String {
        let ast = DeleteAst {
            table: "t",
            filter: Some(filter),
        };
        match crate::render::dml::delete(&ast, dialect) {
            Ok(s) => format!("{} | {:?}", &*s.sql, s.binds),
            Err(e) => format!("ERR {e}"),
        }
    }

    fn transcript() -> String {
        let mut out = String::new();
        for (label, node) in cases() {
            out.push_str(&format!("## {label}\n"));
            out.push_str(&format!(
                "sqlite: {}\n",
                render(Dialect::Sqlite, node.clone())
            ));
            out.push_str(&format!("postgres: {}\n", render(Dialect::Postgres, node)));
        }
        out
    }

    #[test]
    #[ignore = "writes the golden file"]
    fn bless_expr_golden() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/render/testdata/st_expr_golden.txt"
        );
        std::fs::write(path, transcript()).expect("write golden");
    }

    #[test]
    fn expression_text_matches_the_golden_transcript() {
        let now = transcript();
        for (n, (want, got)) in GOLDEN.lines().zip(now.lines()).enumerate() {
            assert_eq!(want, got, "line {}", n + 1);
        }
        assert_eq!(GOLDEN.lines().count(), now.lines().count());
    }

    fn many(n: usize) -> SelectAst {
        let mut s = SelectAst::new("t", vec![c("id")]);
        s.filter = Some(Node::In {
            expr: Box::new(c("id")),
            list: (0..n as i64).map(int).collect(),
            negated: false,
        });
        s
    }

    #[test]
    fn in_lists_become_literals_only_past_the_bind_limit() {
        let sqlite = <Sqlite as SqlDialect>::BIND_LIMIT;
        let at = crate::render::select::select(&many(sqlite), Dialect::Sqlite).unwrap();
        assert_eq!(at.binds.len(), sqlite);
        let past = crate::render::select::select(&many(sqlite + 1), Dialect::Sqlite).unwrap();
        assert!(past.binds.is_empty());
        assert!(past.sql.contains("IN (0, 1, 2"));
        let pg = <Postgres as SqlDialect>::BIND_LIMIT;
        let at = crate::render::select::select(&many(pg), Dialect::Postgres).unwrap();
        assert_eq!(at.binds.len(), pg);
    }

    #[test]
    fn inlined_in_list_literals_per_bind_kind() {
        let mut s = SelectAst::new("t", vec![c("id")]);
        s.filter = Some(Node::In {
            expr: Box::new(c("id")),
            list: vec![
                Node::Bind(Bind::I16(1)),
                Node::Bind(Bind::I32(-2)),
                Node::Bind(Bind::I64(3)),
                txt("it's"),
            ],
            negated: false,
        });
        let mut buf = SqlBuf::<Sqlite>::inlining();
        crate::render::select::select_into::<Sqlite, _>(&s, &mut buf).unwrap();
        let st = buf.finish();
        assert_eq!(
            &*st.sql,
            "SELECT \"t\".\"id\" FROM \"t\" WHERE \"t\".\"id\" IN (1, -2, 3, 'it''s')"
        );
        assert!(st.binds.is_empty());
        // A list holding a bind that has no literal form stays bound.
        s.filter = Some(Node::In {
            expr: Box::new(c("id")),
            list: vec![Node::Bind(Bind::I64(1)), Node::Bind(Bind::Bool(true))],
            negated: true,
        });
        let mut buf = SqlBuf::<Sqlite>::inlining();
        crate::render::select::select_into::<Sqlite, _>(&s, &mut buf).unwrap();
        assert_eq!(buf.finish().binds.len(), 2);
    }

    #[test]
    fn locked_and_skip_cache_reads_never_use_the_cache() {
        let sel = |skip: bool, lock: bool| {
            let mut s = SelectAst::new("t", vec![c("id")]);
            s.skip_cache = skip;
            if lock {
                s.lock = Some(LockAst {
                    strength: LockStrength::Update,
                    wait: LockWait::Wait,
                });
            }
            crate::render::select::select(&s, Dialect::Postgres)
                .unwrap()
                .skip_cache
        };
        assert!(!sel(false, false));
        assert!(sel(true, false));
        assert!(sel(false, true));
        assert!(sel(true, true));
    }

    #[test]
    fn optimizer_hints_are_spaced_apart() {
        let mut s = SelectAst::new("t", vec![c("id")]);
        s.optimizer_hints = vec!["A", "B", "C"];
        let sql = crate::render::select::select(&s, Dialect::Postgres)
            .unwrap()
            .sql;
        assert!(sql.starts_with("SELECT /*+ A B C */ "), "{}", &*sql);
    }

    #[test]
    fn a_wrapper_around_a_compound_renders_the_compound() {
        let mut inner = SelectAst::new("t", vec![c("id")]);
        inner
            .set_ops
            .push((SetOp::Union, SelectAst::new("t", vec![c("id")])));
        let mut outer = SelectAst::new("t", vec![c("id")]);
        outer.from = Some(Box::new(inner.clone()));
        assert!(crate::render::select::redundant_wrapper_with(&outer, false).is_some());
        let wrapped = crate::render::select::select(&outer, Dialect::Sqlite).unwrap();
        let plain = crate::render::select::select(&inner, Dialect::Sqlite).unwrap();
        assert_eq!(&*wrapped.sql, &*plain.sql);
        // A clause of its own keeps the wrapper.
        outer.order.push(OrderAst {
            expr: c("id"),
            desc: false,
            nulls: None,
        });
        assert!(crate::render::select::redundant_wrapper_with(&outer, false).is_none());
    }

    #[test]
    fn select_inline_writes_values_in_place() {
        let mut s = SelectAst::new("t", vec![c("id")]);
        s.filter = Some(c("id").binary(BinOp::Eq, int(5)));
        assert_eq!(
            crate::render::select::select_inline(&s, Dialect::Sqlite).unwrap(),
            "SELECT \"t\".\"id\" FROM \"t\" WHERE \"t\".\"id\" = 5"
        );
        assert_eq!(
            crate::render::select::select_inline(&s, Dialect::Postgres).unwrap(),
            "SELECT \"t\".\"id\" FROM \"t\" WHERE \"t\".\"id\" = 5"
        );
    }
}
