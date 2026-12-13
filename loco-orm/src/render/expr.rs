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
use crate::types::{Bind, Element, LogicalType};
use std::fmt::Write as _;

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
            Self::Eq | Self::Ne | Self::Gt | Self::Ge | Self::Lt | Self::Le => {
                self.comparison_text()
            }
            Self::Add | Self::Sub | Self::Mul | Self::Div | Self::Mod => self.arithmetic_text(),
            Self::BitAnd | Self::BitOr | Self::Shl | Self::Shr => self.bit_text(),
            Self::And | Self::Or | Self::Not => self.logic(),
            Self::Like | Self::NotLike | Self::Escape => self.pattern(),
            Self::Is | Self::IsNot | Self::In | Self::NotIn => self.membership(),
            Self::Raw(s) => s,
        }
    }

    fn comparison_text(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "<>",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Lt => "<",
            // `text` routes only `Le` here besides the five above.
            _ => "<=",
        }
    }

    fn arithmetic_text(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            // `text` routes only `Mod` here besides the four above.
            _ => "%",
        }
    }

    fn bit_text(self) -> &'static str {
        match self {
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::Shl => "<<",
            // `text` routes only `Shr` here besides the three above.
            _ => ">>",
        }
    }

    fn logic(self) -> &'static str {
        match self {
            Self::And => "AND",
            Self::Or => "OR",
            // `text` routes only the unary `Not` here besides the two above.
            _ => "NOT",
        }
    }

    fn pattern(self) -> &'static str {
        match self {
            Self::Like => "LIKE",
            Self::NotLike => "NOT LIKE",
            // `text` routes only `Escape` here besides the two above.
            _ => "ESCAPE",
        }
    }

    fn membership(self) -> &'static str {
        match self {
            Self::Is => "IS",
            Self::IsNot => "IS NOT",
            Self::In => "IN",
            // `text` routes only `NotIn` here besides the three above.
            _ => "NOT IN",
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
        BinOp::Eq
        | BinOp::Ne
        | BinOp::Gt
        | BinOp::Ge
        | BinOp::Lt
        | BinOp::Le
        | BinOp::And
        | BinOp::Or => logic_op(op),
        BinOp::Add
        | BinOp::Sub
        | BinOp::Mul
        | BinOp::Div
        | BinOp::Mod
        | BinOp::BitAnd
        | BinOp::BitOr
        | BinOp::ShiftLeft
        | BinOp::ShiftRight => math_op(op),
        BinOp::Concat
        | BinOp::BitXor
        | BinOp::ArrayContains
        | BinOp::JsonContains
        | BinOp::ArrayOverlaps
        | BinOp::Pg(_)
        | BinOp::AnyOf
        | BinOp::AllOf => raw_op(op),
    }
}

/// Comparisons and `AND`/`OR`; `bin_op` routes exactly these here.
const fn logic_op(op: BinOp) -> Op {
    match op {
        BinOp::Eq => Op::Eq,
        BinOp::Ne => Op::Ne,
        BinOp::Gt => Op::Gt,
        BinOp::Ge => Op::Ge,
        BinOp::Lt => Op::Lt,
        BinOp::Le => Op::Le,
        BinOp::And => Op::And,
        _ => Op::Or,
    }
}

/// Arithmetic, bit operations and shifts; `bin_op` routes exactly these here.
const fn math_op(op: BinOp) -> Op {
    match op {
        BinOp::Add => Op::Add,
        BinOp::Sub => Op::Sub,
        BinOp::Mul => Op::Mul,
        BinOp::Div => Op::Div,
        BinOp::Mod => Op::Mod,
        BinOp::BitAnd => Op::BitAnd,
        BinOp::BitOr => Op::BitOr,
        BinOp::ShiftLeft => Op::Shl,
        _ => Op::Shr,
    }
}

/// Operators written as given text; `bin_op` routes exactly these here.
const fn raw_op(op: BinOp) -> Op {
    match op {
        BinOp::Concat => Op::Raw("||"),
        BinOp::BitXor => Op::Raw("#"),
        BinOp::ArrayContains | BinOp::JsonContains => Op::Raw("@>"),
        BinOp::ArrayOverlaps => Op::Raw("&&"),
        BinOp::Pg(op) => Op::Raw(op),
        // Rendered as a template, never as an operator.
        BinOp::AnyOf => Op::Raw("= ANY"),
        _ => Op::Raw("= ALL"),
    }
}

/// What `legacy::expr` builds for `node` on `D`, computed without rendering.
pub(crate) fn prec<D: SqlDialect>(node: &Node) -> Prec {
    match node {
        Node::Column { .. }
        | Node::AliasRef(_)
        | Node::Key(_)
        | Node::Cast(..)
        | Node::Row(_)
        | Node::Bind(_)
        | Node::NoRows
        | Node::Fragment { .. }
        | Node::Call(..)
        | Node::Flat(_)
        | Node::Scalar(_)
        | Node::Grouping(..) => Prec::Atom,
        Node::Const(_)
        | Node::BitNot(_)
        | Node::Between { .. }
        | Node::Over { .. }
        | Node::Filter { .. }
        | Node::Collate(..)
        | Node::CountStar
        | Node::Star
        | Node::TableStar(_)
        | Node::Regexp { .. } => Prec::Custom,
        Node::Binary(..)
        | Node::Not(_)
        | Node::IsNull(_)
        | Node::IsNotNull(_)
        | Node::In { .. }
        | Node::InQuery { .. } => operator_prec::<D>(node),
        Node::Like { .. }
        | Node::Contains { .. }
        | Node::StartsWith { .. }
        | Node::EndsWith { .. }
        | Node::Distinct { .. } => text_prec::<D>(node),
        Node::Case { .. }
        | Node::Func(..)
        | Node::Keyed(..)
        | Node::Aliased(..)
        | Node::Exists { .. } => other_prec::<D>(node),
    }
}

/// [`prec`] of the operator nodes; `prec` routes only those here (anything else is `Custom`, which
/// parenthesises).
fn operator_prec<D: SqlDialect>(node: &Node) -> Prec {
    match node {
        Node::Binary(_, BinOp::BitXor, _) if D::DIALECT == Dialect::Sqlite => Prec::Binary(Op::Sub),
        Node::Binary(_, BinOp::AnyOf | BinOp::AllOf, _) => Prec::Custom,
        Node::Binary(_, op, _) => Prec::Binary(bin_op(*op)),
        Node::Not(_) => Prec::Unary,
        Node::IsNull(_) => Prec::Binary(Op::Is),
        Node::IsNotNull(_) => Prec::Binary(Op::IsNot),
        Node::In { list, negated, .. } if !list.is_empty() => {
            Prec::Binary(if *negated { Op::NotIn } else { Op::In })
        }
        Node::InQuery { negated, .. } => Prec::Binary(if *negated { Op::NotIn } else { Op::In }),
        _ => Prec::Custom,
    }
}

/// [`prec`] of the text-matching nodes; `prec` routes only those here.
fn text_prec<D: SqlDialect>(node: &Node) -> Prec {
    match node {
        Node::Like {
            negated,
            case_insensitive,
            ..
        } if !(*case_insensitive && D::DIALECT == Dialect::Postgres) => {
            Prec::Binary(if *negated { Op::NotLike } else { Op::Like })
        }
        Node::Contains { literal, .. } if !literal.is_empty() => Prec::Binary(Op::Gt),
        Node::StartsWith { literal, .. } | Node::EndsWith { literal, .. }
            if !literal.is_empty() =>
        {
            Prec::Binary(Op::Eq)
        }
        Node::Distinct { negated, .. } if D::DIALECT == Dialect::Sqlite => {
            Prec::Binary(if *negated { Op::Is } else { Op::IsNot })
        }
        _ => Prec::Custom,
    }
}

/// [`prec`] of `CASE`, functions, aliases and `EXISTS`; `prec` routes only those here.
fn other_prec<D: SqlDialect>(node: &Node) -> Prec {
    match node {
        Node::Case { operand, .. } if operand.is_none() => Prec::Atom,
        Node::Func(func, _)
            if !matches!(
                func,
                Func::SumDistinct | Func::AvgDistinct | Func::MinDistinct | Func::MaxDistinct
            ) =>
        {
            Prec::Atom
        }
        Node::Keyed(inner, _) | Node::Aliased(inner, _) => prec::<D>(inner),
        Node::Exists { negated, .. } if !*negated => Prec::Atom,
        Node::Exists { .. } => Prec::Unary,
        _ => Prec::Custom,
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
    if pre_quoted {
        let (schema, table) = super::ddl::split_table_name(name);
        if let Some(schema) = schema {
            out.ident(&schema);
            out.push_char('.');
        }
        out.ident(&table);
        return;
    }
    // The ordinary case borrows both parts: no allocation per column.
    if let Some((schema, table)) = name.split_once('.') {
        out.ident(schema);
        out.push_char('.');
        out.ident(table);
    } else {
        out.ident(name);
    }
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

/// The text of an integer bound as an operand of arithmetic.
fn arith_literal(node: &Node) -> Option<String> {
    match node {
        Node::Bind(Bind::I16(n)) => Some(n.to_string()),
        Node::Bind(Bind::I32(n)) => Some(n.to_string()),
        Node::Bind(Bind::I64(n)) => Some(n.to_string()),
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
        window_order::<D, S>(&window.order, out)?;
        any = true;
    }
    if let Some((unit, start, end)) = window.frame {
        window_frame(unit, start, end, any, out)?;
    }
    Ok(())
}

/// `ORDER BY a ASC, b DESC NULLS LAST` inside a window.
fn window_order<D: SqlDialect, S: Sink>(order: &[crate::ast::OrderAst], out: &mut S) -> R {
    out.push("ORDER BY ");
    list_w(out, order, |o, term| {
        atom::<D, S>(&term.expr, o)?;
        o.push(if term.desc { " DESC" } else { " ASC" });
        match term.nulls {
            None => {}
            Some(Nulls::First) => o.push(" NULLS FIRST"),
            Some(Nulls::Last) => o.push(" NULLS LAST"),
        }
        Ok(())
    })
}

/// `ROWS BETWEEN a AND b` (or `ROWS a`); `lead` says a clause precedes it and needs a space.
fn window_frame<S: Sink>(
    unit: FrameUnit,
    start: FrameBound,
    end: Option<FrameBound>,
    lead: bool,
    out: &mut S,
) -> R {
    // A frame runs forwards; the databases reject one that cannot.
    if start == FrameBound::UnboundedFollowing && end.is_some()
        || end == Some(FrameBound::UnboundedPreceding)
    {
        return Err(Error::Configuration(
            "a window frame cannot start at UNBOUNDED FOLLOWING or end at UNBOUNDED PRECEDING"
                .to_string(),
        ));
    }
    if lead {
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
/// A `WHERE` / `HAVING` condition: a whole condition that is one `OR` is parenthesised, as Arel groups it
/// (`WHERE (a OR b)`); an `OR` inside an `AND` is by precedence.
pub(crate) fn condition<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    if matches!(node, Node::Binary(_, BinOp::Or, _)) {
        out.push_char('(');
        expr::<D, S>(node, out)?;
        out.push_char(')');
        Ok(())
    } else {
        expr::<D, S>(node, out)
    }
}

/// Writes one expression. Routes by node family so no function has more than a dozen arms; the
/// match is exhaustive, so a new [`Node`] variant must be placed in a family here.
pub(crate) fn expr<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
        Node::Column { .. }
        | Node::Bind(_)
        | Node::Flat(_)
        | Node::Const(_)
        | Node::NoRows
        | Node::Fragment { .. }
        | Node::CountStar
        | Node::Star
        | Node::TableStar(_)
        | Node::AliasRef(_)
        | Node::Key(_)
        | Node::Keyed(..)
        | Node::Aliased(..) => leaf_node::<D, S>(node, out),
        Node::Call(..)
        | Node::Func(..)
        | Node::Over { .. }
        | Node::Filter { .. }
        | Node::Grouping(..)
        | Node::Row(_)
        | Node::Case { .. } => call_node::<D, S>(node, out),
        Node::Exists { .. } | Node::Scalar(_) | Node::Cast(..) | Node::Collate(..) => {
            wrapped_node::<D, S>(node, out)
        }
        Node::Binary(left, op, right) => binary_node::<D, S>(left, *op, right, out),
        Node::BitNot(_)
        | Node::Not(_)
        | Node::IsNull(_)
        | Node::IsNotNull(_)
        | Node::In { .. }
        | Node::InQuery { .. }
        | Node::Between { .. } => predicate_node::<D, S>(node, out),
        Node::Like { .. }
        | Node::Regexp { .. }
        | Node::Distinct { .. }
        | Node::Contains { .. }
        | Node::StartsWith { .. }
        | Node::EndsWith { .. } => match_node::<D, S>(node, out),
    }
}

/// The error for a node handed to the wrong family function: `expr` routes exhaustively, so this
/// is not reachable from a caller.
fn misrouted() -> Error {
    Error::Configuration("internal error: expression node routed to the wrong renderer".into())
}

/// Columns, values, fragments, stars and names.
fn leaf_node<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
        Node::Column { table, column } => {
            col_ref(out, table, column);
            Ok(())
        }
        Node::Bind(bind) => bind_atom(out, bind),
        Node::Flat(inner) => expr::<D, S>(inner, out),
        Node::Const(value) => {
            out.push(if *value { "TRUE" } else { "FALSE" });
            Ok(())
        }
        Node::NoRows => {
            out.push("(1=0)");
            Ok(())
        }
        // Rails wraps an interpolated string condition in parentheses.
        Node::Fragment { text, binds, .. } => fragment(text, binds, out),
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
        _ => Err(misrouted()),
    }
}

/// Function calls, windows, groupings, row values and `CASE`.
fn call_node<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
        Node::Case {
            operand,
            arms,
            otherwise,
        } => case_node::<D, S>(operand.as_deref(), arms, otherwise.as_deref(), out),
        Node::Call(name, args) => {
            out.push(name);
            out.push_char('(');
            list_w(out, args, |o, arg| expr::<D, S>(arg, o))?;
            out.push_char(')');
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
        Node::Grouping(kind, items) => grouping_node::<D, S>(*kind, items, out),
        Node::Row(items) => {
            out.push_char('(');
            list_w(out, items, |out, item| expr::<D, S>(item, out))?;
            out.push_char(')');
            Ok(())
        }
        _ => Err(misrouted()),
    }
}

/// Subqueries, `CAST` and `COLLATE`.
fn wrapped_node<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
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
        Node::Collate(inner, collation) => collate_node::<D, S>(inner, collation, out),
        Node::Cast(inner, to) => cast_node::<D, S>(inner, to, out),
        _ => Err(misrouted()),
    }
}

/// `CASE`, simple (`CASE x WHEN ..`) or searched (`(CASE WHEN .. END)`).
fn case_node<D: SqlDialect, S: Sink>(
    operand: Option<&Node>,
    arms: &[(Node, Node)],
    otherwise: Option<&Node>,
    out: &mut S,
) -> R {
    let Some(operand) = operand else {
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
        return Ok(());
    };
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

/// `CUBE (..)`, `ROLLUP (..)` or `GROUPING SETS (..)`; PostgreSQL only.
fn grouping_node<D: SqlDialect, S: Sink>(kind: GroupingKind, items: &[Node], out: &mut S) -> R {
    let (name, open) = match kind {
        GroupingKind::Cube => ("CUBE", "CUBE ("),
        GroupingKind::Rollup => ("ROLLUP", "ROLLUP ("),
        GroupingKind::Sets => ("GROUPING SETS", "GROUPING SETS ("),
    };
    if D::DIALECT == Dialect::Sqlite {
        return Err(unsupported(name, D::DIALECT));
    }
    out.push(open);
    list_w(out, items, |out, item| expr::<D, S>(item, out))?;
    out.push_char(')');
    Ok(())
}

/// `expr COLLATE name`.
fn collate_node<D: SqlDialect, S: Sink>(inner: &Node, collation: &CollationDef, out: &mut S) -> R {
    let dialect = D::DIALECT;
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

/// `CAST(expr AS type)`.
fn cast_node<D: SqlDialect, S: Sink>(inner: &Node, to: &LogicalType, out: &mut S) -> R {
    let dialect = D::DIALECT;
    let name = match to {
        LogicalType::BigInt => "BIGINT",
        LogicalType::Integer => "INTEGER",
        LogicalType::Double => "DOUBLE PRECISION",
        LogicalType::Text => "TEXT",
        LogicalType::Bool => "BOOLEAN",
        // PostgreSQL only: a text array, so a `varchar[]` column compares with a bound
        // `text[]` (there is no `varchar[] = text[]` operator).
        LogicalType::Array(Element::Text) if dialect == Dialect::Postgres => "text[]",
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

/// The operators only PostgreSQL has, refused on SQLite.
fn binary_unsupported(op: BinOp, dialect: Dialect) -> Option<Error> {
    if dialect == Dialect::Postgres {
        return None;
    }
    match op {
        BinOp::ArrayContains | BinOp::ArrayOverlaps | BinOp::AnyOf | BinOp::AllOf => {
            Some(unsupported("array operators", dialect))
        }
        BinOp::Pg(_) => Some(unsupported("PostgreSQL value-type operators", dialect)),
        BinOp::JsonContains => Some(unsupported("jsonb containment", dialect)),
        _ => None,
    }
}

/// SQLite has no XOR operator: the bits of either side less the bits of both.
fn sqlite_xor<D: SqlDialect, S: Sink>(left: &Node, right: &Node, out: &mut S) -> R {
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

/// `left op right` where a `none` side of an `OR` is the bare `1=0` (Arel's `WhereClause#or`
/// writes `(x OR 1=0)`; the parentheses of `(1=0)` are the ones a lone string condition gets).
fn or_with_none<D: SqlDialect, S: Sink>(left: &Node, right: &Node, out: &mut S) -> R {
    let side = |n: &Node, o: &mut S| {
        if matches!(n, Node::NoRows) {
            o.push("1=0");
            Ok(())
        } else {
            expr::<D, S>(n, o)
        }
    };
    binary(
        out,
        Op::Or,
        (prec::<D>(left), |o: &mut S| side(left, o)),
        (prec::<D>(right), |o: &mut S| side(right, o)),
    )
}

/// Arithmetic in a grouped statement: an integer operand is written into the SQL, as Arel does
/// (`year / 10`), so the select list, `GROUP BY` and `ORDER BY` carry the same expression, which
/// PostgreSQL needs (`$1` and `$2` are different expressions).
fn inline_arithmetic<D: SqlDialect, S: Sink>(
    left: &Node,
    op: BinOp,
    right: &Node,
    out: &mut S,
) -> R {
    let side = |node: &Node, o: &mut S| match arith_literal(node) {
        Some(n) => {
            o.push(&n);
            Ok(())
        }
        None => expr::<D, S>(node, o),
    };
    binary(
        out,
        bin_op(op),
        (prec::<D>(left), |o: &mut S| side(left, o)),
        (prec::<D>(right), |o: &mut S| side(right, o)),
    )
}

/// `varchar[] @> text[]` has no operator: a text-array operand is compared as `text[]`, so the
/// column (a `varchar[]` from `e.string()` or a `text[]`) is cast to meet it.
fn text_array_operator<D: SqlDialect, S: Sink>(
    left: &Node,
    op: BinOp,
    right: &Node,
    out: &mut S,
) -> R {
    let cast = Node::Cast(Box::new(left.clone()), LogicalType::Array(Element::Text));
    binary(
        out,
        bin_op(op),
        (prec::<D>(&cast), |o: &mut S| expr::<D, S>(&cast, o)),
        (prec::<D>(right), |o: &mut S| expr::<D, S>(right, o)),
    )
}

/// `value = ANY(array)` / `value = ALL(array)`.
fn any_all<D: SqlDialect, S: Sink>(value: &Node, op: BinOp, array: &Node, out: &mut S) -> R {
    atom::<D, S>(value, out)?;
    out.push(if matches!(op, BinOp::AnyOf) {
        " = ANY("
    } else {
        " = ALL("
    });
    expr::<D, S>(array, out)?;
    out.push_char(')');
    Ok(())
}

/// A binary operator node, with the dialect gates and the special renderings.
fn binary_node<D: SqlDialect, S: Sink>(left: &Node, op: BinOp, right: &Node, out: &mut S) -> R {
    if let Some(error) = binary_unsupported(op, D::DIALECT) {
        return Err(error);
    }
    match op {
        BinOp::BitXor if D::DIALECT == Dialect::Sqlite => sqlite_xor::<D, S>(left, right, out),
        BinOp::AnyOf | BinOp::AllOf => any_all::<D, S>(left, op, right, out),
        BinOp::ArrayContains | BinOp::ArrayOverlaps
            if matches!(right, Node::Bind(Bind::Array(Element::Text, _))) =>
        {
            text_array_operator::<D, S>(left, op, right, out)
        }
        BinOp::Or if matches!(left, Node::NoRows) || matches!(right, Node::NoRows) => {
            or_with_none::<D, S>(left, right, out)
        }
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod
            if out.arith_inline()
                && (arith_literal(left).is_some() || arith_literal(right).is_some()) =>
        {
            inline_arithmetic::<D, S>(left, op, right, out)
        }
        _ => binary(
            out,
            bin_op(op),
            (prec::<D>(left), |o: &mut S| expr::<D, S>(left, o)),
            (prec::<D>(right), |o: &mut S| expr::<D, S>(right, o)),
        ),
    }
}

/// `NOT`, `IS NULL`, `IN` and `BETWEEN`.
fn predicate_node<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
        Node::BitNot(inner) => {
            out.push_char('~');
            atom::<D, S>(inner, out)
        }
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
        } => in_list::<D, S>(inner, list, *negated, out),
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
        _ => Err(misrouted()),
    }
}

/// `LIKE`, regexp, `IS DISTINCT FROM` and the text matches.
fn match_node<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> R {
    match node {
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
        } => regexp_node::<D, S>(inner, pattern, *negated, *case_insensitive, out),
        Node::Distinct {
            left,
            right,
            negated,
        } => distinct_node::<D, S>(left, right, *negated, out),
        // D56: these three never use LIKE, so they need no escaping and are
        // case-sensitive on both dialects.
        Node::Contains {
            expr: inner,
            literal,
        } => contains_node::<D, S>(inner, literal, out),
        Node::StartsWith {
            expr: inner,
            literal,
        } => affix_node::<D, S>(inner, literal, Affix::Starts, out),
        Node::EndsWith {
            expr: inner,
            literal,
        } => affix_node::<D, S>(inner, literal, Affix::Ends, out),
        _ => Err(misrouted()),
    }
}

/// Past this many bound values a PostgreSQL `IN` list is one array bind (`= ANY($1)`), so every
/// list length shares one statement text (and one prepared statement).
const ANY_LIST_MIN: usize = 100;

/// The values of an `IN` list as one array bind, when they are all non-null integers or all
/// text; `None` otherwise.
fn any_array(list: &[Node]) -> Option<Bind> {
    let mut items = Vec::with_capacity(list.len());
    let mut element = None;
    for node in list {
        let Node::Bind(bind) = node else { return None };
        let this = match bind {
            Bind::I64(_) => Element::BigInt,
            Bind::I32(_) => Element::Integer,
            Bind::Text(_) => Element::Text,
            _ => return None,
        };
        if *element.get_or_insert(this) != this {
            return None;
        }
        items.push(bind.clone());
    }
    Some(Bind::Array(element?, items))
}

/// `expr = ANY($n)` / `expr <> ALL($n)` over one array bind.
fn in_any<D: SqlDialect, S: Sink>(inner: &Node, array: Bind, negated: bool, out: &mut S) -> R {
    binary(
        out,
        if negated { Op::Ne } else { Op::Eq },
        (prec::<D>(inner), |o: &mut S| expr::<D, S>(inner, o)),
        (Prec::Atom, |o: &mut S| {
            o.push(if negated { "ALL(" } else { "ANY(" });
            o.bind_owned(array)?;
            o.push_char(')');
            Ok(())
        }),
    )
}

/// `expr IN (1, 2, 'a')` with the values written as literals.
fn in_literals<D: SqlDialect, S: Sink>(
    inner: &Node,
    literals: &[String],
    negated: bool,
    out: &mut S,
) -> R {
    binary(
        out,
        if negated { Op::NotIn } else { Op::In },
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
    )
}

/// `expr IN (a, b, ..)`, or `NOT IN`.
fn in_list<D: SqlDialect, S: Sink>(inner: &Node, list: &[Node], negated: bool, out: &mut S) -> R {
    if list.is_empty() {
        // `x IN ()` is not SQL; an empty list matches nothing.
        // Rails writes them without spaces or parentheses (`1=0`, `1=1`).
        out.push(if negated { "1=1" } else { "1=0" });
        return Ok(());
    }
    // A long list of one type is a single array bind: `x = ANY($1)`, `x <> ALL($1)`.
    // A list at or past the driver's variable limit keeps D262's literal rewrite.
    let wide =
        D::DIALECT == Dialect::Postgres && (ANY_LIST_MIN..D::BIND_LIMIT).contains(&list.len());
    if let Some(array) = wide
        .then(|| any_array(list))
        .flatten()
        .filter(|_| !out.inline_lists())
    {
        return in_any::<D, S>(inner, array, negated, out);
    }
    // A statement past the driver's variable limit is written again with its lists as
    // literals (D262): only integers and text, which have an exact literal form.
    let inline: Option<Vec<String>> = out
        .inline_lists()
        .then(|| list.iter().map(inline_literal).collect::<Option<Vec<_>>>())
        .flatten();
    if let Some(literals) = inline {
        return in_literals::<D, S>(inner, &literals, negated, out);
    }
    // Legacy renders the list before the operand, so its error wins.
    let head = binary(
        out,
        if negated { Op::NotIn } else { Op::In },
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

/// `expr ~ pattern` and its variants; PostgreSQL only.
fn regexp_node<D: SqlDialect, S: Sink>(
    inner: &Node,
    pattern: &Node,
    negated: bool,
    case_insensitive: bool,
    out: &mut S,
) -> R {
    // Arel's visitor raises NotImplementedError off PostgreSQL; the typed
    // layer reports `Unsupported` before anything is written.
    if D::DIALECT != Dialect::Postgres {
        return Err(Error::Unsupported {
            feature: "regexp match (~)",
            dialect: D::DIALECT,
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

/// `IS [NOT] DISTINCT FROM`; SQLite spells it `IS NOT` / `IS`.
fn distinct_node<D: SqlDialect, S: Sink>(
    left: &Node,
    right: &Node,
    negated: bool,
    out: &mut S,
) -> R {
    match D::DIALECT {
        // SQLite's `IS` and `IS NOT` compare any two values NULL-safely.
        Dialect::Sqlite => binary(
            out,
            if negated { Op::Is } else { Op::IsNot },
            (prec::<D>(left), |o: &mut S| expr::<D, S>(left, o)),
            (prec::<D>(right), |o: &mut S| expr::<D, S>(right, o)),
        ),
        Dialect::Postgres => {
            atom::<D, S>(left, out)?;
            out.push(if negated {
                " IS NOT DISTINCT FROM "
            } else {
                " IS DISTINCT FROM "
            });
            atom::<D, S>(right, out)
        }
    }
}

/// `instr(expr, 'lit') > 0` (SQLite) or `strpos(expr, 'lit') > 0`; an empty literal is `TRUE`.
fn contains_node<D: SqlDialect, S: Sink>(inner: &Node, literal: &str, out: &mut S) -> R {
    if literal.is_empty() {
        out.push("TRUE");
        return Ok(());
    }
    let name = if D::DIALECT == Dialect::Sqlite {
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

/// Which end of a text a prefix/suffix match looks at.
#[derive(Clone, Copy)]
enum Affix {
    Starts,
    Ends,
}

/// `left(expr, n) = 'lit'` (prefix) or `right(expr, n) = 'lit'` (suffix), `substr` on SQLite; an
/// empty literal is `TRUE`.
fn affix_node<D: SqlDialect, S: Sink>(inner: &Node, literal: &str, which: Affix, out: &mut S) -> R {
    if literal.is_empty() {
        out.push("TRUE");
        return Ok(());
    }
    binary(
        out,
        Op::Eq,
        (Prec::Atom, |o: &mut S| match (D::DIALECT, which) {
            (Dialect::Sqlite, Affix::Starts) => call(o, "substr", |o| {
                expr::<D, S>(inner, o)?;
                o.push(", ");
                bind_owned_atom(o, Bind::I32(1))?;
                o.push(", ");
                length_of(o, literal)
            }),
            (Dialect::Sqlite, Affix::Ends) => call(o, "substr", |o| {
                expr::<D, S>(inner, o)?;
                o.push(", ");
                binary(
                    o,
                    Op::Sub,
                    (Prec::Atom, |o: &mut S| bind_owned_atom(o, Bind::I32(0))),
                    (Prec::Atom, |o: &mut S| length_of(o, literal)),
                )
            }),
            (Dialect::Postgres, which) => call(
                o,
                if matches!(which, Affix::Starts) {
                    "left"
                } else {
                    "right"
                },
                |o| {
                    expr::<D, S>(inner, o)?;
                    o.push(", ");
                    length_of(o, literal)
                },
            ),
        }),
        (Prec::Atom, |o: &mut S| text_bind(o, literal)),
    )
}

/// The `strftime` code that reads `part` on SQLite (`%s` for the epoch).
const fn strftime_code(part: DatePart) -> &'static str {
    match part {
        DatePart::Year => "%Y",
        DatePart::Month => "%m",
        DatePart::Day => "%d",
        DatePart::Hour => "%H",
        DatePart::Minute => "%M",
        DatePart::Second => "%S",
        DatePart::DayOfWeek => "%w",
        DatePart::DayOfYear => "%j",
        _ => "%s",
    }
}

/// The field name `EXTRACT(.. FROM ..)` takes for `part` on PostgreSQL.
const fn extract_field(part: DatePart) -> &'static str {
    match part {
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
        out.push(strftime_code(part));
        out.push("', ");
        expr::<D, S>(arg, out)?;
        out.push(") AS INTEGER)");
        return Ok(());
    }
    out.push("EXTRACT(");
    out.push(extract_field(part));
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
    match D::DIALECT {
        Dialect::Sqlite => json_at_sqlite::<D, S>(kind, doc, &names, out),
        Dialect::Postgres => json_at_postgres::<D, S>(kind, doc, &names, out),
    }
}

/// A SQL string literal.
fn sql_literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// `json_extract` behind a `json_type` guard.
fn json_at_sqlite<D: SqlDialect, S: Sink>(
    kind: Func,
    doc: &Node,
    names: &[&str],
    out: &mut S,
) -> R {
    let path = sql_literal(&format!(
        "${}",
        names.iter().fold(String::new(), |mut s, k| {
            let _ = write!(s, ".\"{k}\"");
            s
        })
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
    Ok(())
}

/// `jsonb_extract_path[_text]` behind a `jsonb_typeof` guard.
fn json_at_postgres<D: SqlDialect, S: Sink>(
    kind: Func,
    doc: &Node,
    names: &[&str],
    out: &mut S,
) -> R {
    let keys = names.iter().fold(String::new(), |mut s, k| {
        let _ = write!(s, ", {}", sql_literal(k));
        s
    });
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
    match func {
        Func::Extract(part) => extract::<D, S>(part, args, out),
        Func::JsonNumberAt | Func::JsonTextAt | Func::JsonBoolAt => {
            json_at::<D, S>(func, args, out)
        }
        Func::TsSetWeight(weight) => ts_set_weight::<D, S>(weight, args, out),
        Func::MultirangeRead => multirange_read::<D, S>(args, out),
        Func::TsConfig(name) => ts_config::<D, S>(name, args, out),
        Func::DaysBetween => days_between::<D, S>(args, out),
        Func::AddDays(days) => add_days::<D, S>(days, args, out),
        Func::RoundMode(mode, digits) => {
            let x = args.first().ok_or_else(missing_argument)?;
            render_round_mode::<D, S>(mode, digits, x, out)
        }
        Func::SecondsBetween => seconds_between::<D, S>(args, out),
        Func::DateTrunc(unit) => date_trunc::<D, S>(unit, args, out),
        Func::Date => date_of::<D, S>(args, out),
        _ => named_call::<D, S>(func, args, out),
    }
}

/// The error for a function written without its first argument.
fn missing_argument() -> Error {
    Error::Configuration("function called without an argument".to_string())
}

/// `setweight(vector, 'A')`; PostgreSQL only.
fn ts_set_weight<D: SqlDialect, S: Sink>(weight: char, args: &[Node], out: &mut S) -> R {
    if D::DIALECT != Dialect::Postgres {
        return Err(unsupported("full-text search", D::DIALECT));
    }
    let vector = args.first().ok_or_else(missing_argument)?;
    out.push("setweight(");
    expr::<D, S>(vector, out)?;
    out.push(&format!(", '{weight}')"));
    Ok(())
}

/// A multirange read as an array; PostgreSQL only.
fn multirange_read<D: SqlDialect, S: Sink>(args: &[Node], out: &mut S) -> R {
    let x = args.first().ok_or_else(missing_argument)?;
    if D::DIALECT != Dialect::Postgres {
        return Err(unsupported("multirange columns", D::DIALECT));
    }
    out.push("CASE WHEN ");
    expr::<D, S>(x, out)?;
    out.push(" IS NULL THEN NULL ELSE ARRAY(SELECT unnest(");
    expr::<D, S>(x, out)?;
    out.push(")) END");
    Ok(())
}

/// `date(x, '+n day')` or `CAST(x + INTERVAL 'n day' AS DATE)`.
fn add_days<D: SqlDialect, S: Sink>(days: i32, args: &[Node], out: &mut S) -> R {
    let date = args.first().ok_or_else(missing_argument)?;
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
    Ok(())
}

/// Whole seconds between two timestamps.
fn seconds_between<D: SqlDialect, S: Sink>(args: &[Node], out: &mut S) -> R {
    let (Some(later), Some(earlier)) = (args.first(), args.get(1)) else {
        return Err(missing_argument());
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
    Ok(())
}

/// A timestamp cut to `unit`: `strftime` on SQLite, `date_trunc` on PostgreSQL.
fn date_trunc<D: SqlDialect, S: Sink>(unit: TruncUnit, args: &[Node], out: &mut S) -> R {
    let arg = args.first().ok_or_else(missing_argument)?;
    out.push(match (D::DIALECT, unit) {
        (Dialect::Sqlite, TruncUnit::Hour) => "strftime('%Y-%m-%d %H:00:00', ",
        (Dialect::Sqlite, TruncUnit::Day) => "strftime('%Y-%m-%d 00:00:00', ",
        (Dialect::Sqlite, TruncUnit::Month) => "strftime('%Y-%m-01 00:00:00', ",
        (Dialect::Sqlite, TruncUnit::Year) => "strftime('%Y-01-01 00:00:00', ",
        (Dialect::Postgres, TruncUnit::Hour) => "date_trunc('hour', ",
        (Dialect::Postgres, TruncUnit::Day) => "date_trunc('day', ",
        (Dialect::Postgres, TruncUnit::Month) => "date_trunc('month', ",
        (Dialect::Postgres, TruncUnit::Year) => "date_trunc('year', ",
    });
    expr::<D, S>(arg, out)?;
    out.push_char(')');
    Ok(())
}

/// The date part of a timestamp: `date(x)` or `CAST(x AS DATE)`.
fn date_of<D: SqlDialect, S: Sink>(args: &[Node], out: &mut S) -> R {
    let arg = args.first().ok_or_else(missing_argument)?;
    match D::DIALECT {
        Dialect::Sqlite => {
            out.push("date(");
            expr::<D, S>(arg, out)?;
            out.push_char(')');
        }
        Dialect::Postgres => {
            out.push("CAST(");
            expr::<D, S>(arg, out)?;
            out.push(" AS DATE)");
        }
    }
    Ok(())
}

/// Aggregates by name: `(name, distinct, arguments used)`.
const fn aggregate_shape(func: Func) -> Option<(&'static str, bool, usize)> {
    Some(match func {
        Func::Count => ("COUNT", false, 1),
        Func::CountDistinct => ("COUNT", true, 1),
        Func::Sum => ("SUM", false, 1),
        Func::SumDistinct => ("SUM", true, 1),
        Func::Avg => ("AVG", false, 1),
        Func::AvgDistinct => ("AVG", true, 1),
        Func::Min => ("MIN", false, 1),
        Func::MinDistinct => ("MIN", true, 1),
        Func::Max => ("MAX", false, 1),
        Func::MaxDistinct => ("MAX", true, 1),
        _ => return None,
    })
}

/// Scalar text and number functions by name: `(name, distinct, arguments used)`.
const fn scalar_shape(func: Func) -> Option<(&'static str, bool, usize)> {
    Some(match func {
        Func::Lower => ("LOWER", false, 1),
        Func::Upper => ("UPPER", false, 1),
        Func::RTrim => ("RTRIM", false, 1),
        Func::LTrim => ("LTRIM", false, 1),
        Func::Trim => ("TRIM", false, 1),
        Func::Length => ("length", false, 1),
        Func::Abs => ("ABS", false, 1),
        Func::Round => ("ROUND", false, 2),
        _ => return None,
    })
}

/// Window functions by name: `(name, distinct, arguments used)`.
const fn window_shape(func: Func) -> Option<(&'static str, bool, usize)> {
    Some(match func {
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
        _ => return None,
    })
}

/// The functions that take every argument: `(name, distinct, arguments used)`.
fn variadic_shape<D: SqlDialect>(func: Func) -> Result<(&'static str, bool, usize)> {
    Ok(match func {
        Func::Pg(name) => {
            if D::DIALECT != Dialect::Postgres {
                return Err(unsupported("PostgreSQL functions", D::DIALECT));
            }
            (name, false, usize::MAX)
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
        _ => return Err(misrouted()),
    })
}

/// `NAME([DISTINCT] arg, ..)` for the functions that are a plain call.
fn named_call<D: SqlDialect, S: Sink>(func: Func, args: &[Node], out: &mut S) -> R {
    // Legacy renders every argument, then uses the first (or all, for COALESCE) and
    // drops the rest: the dropped ones are checked for errors and written nowhere.
    let (name, distinct, used) = match aggregate_shape(func)
        .or_else(|| scalar_shape(func))
        .or_else(|| window_shape(func))
    {
        Some(shape) => shape,
        None => variadic_shape::<D>(func)?,
    };
    let used = used.min(args.len());
    if used == 0 && !matches!(func, Func::RowNumber | Func::Rank | Func::DenseRank) {
        // Every other function needs its first argument (after the others are checked).
        for arg in args {
            check::<D>(arg)?;
        }
        return Err(missing_argument());
    }
    out.push(name);
    out.push_char('(');
    if distinct {
        out.push("DISTINCT ");
    }
    let counts = matches!(func, Func::Count | Func::CountDistinct);
    list_w(out, &args[..used], |o, arg| match arg {
        // Rails counts a select value as written, `COUNT(credit_limit, firm_name)`: Arel puts
        // a SQL literal into a function unparenthesised.
        Node::Fragment { text, binds, .. } if counts => fragment_bare(text, binds, o),
        _ => expr::<D, S>(arg, o),
    })?;
    out.push_char(')');
    for arg in &args[used..] {
        check::<D>(arg)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;

/// Rails `sanitize_sql_array`: the fragment's text with each bind written in place, unparenthesised.
pub(crate) fn sanitize_fragment(text: &str, binds: &[Bind], dialect: Dialect) -> Result<String> {
    fn go<D: SqlDialect>(text: &str, binds: &[Bind]) -> Result<String> {
        let mut out = super::sql::Inline::<D>::sanitizing();
        fragment(text, binds, &mut out)?;
        let sql = out.finish()?;
        Ok(sql
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(&sql)
            .to_owned())
    }
    match dialect {
        Dialect::Sqlite => go::<super::dialect::Sqlite>(text, binds),
        Dialect::Postgres => go::<super::dialect::Postgres>(text, binds),
    }
}

/// Write a raw fragment: each `?` outside a quoted string takes the next bind.
fn fragment<S: Sink>(text: &str, binds: &[Bind], out: &mut S) -> R {
    fragment_with(text, binds, out, true)
}

/// A raw fragment as a select-list entry: written as given, no parentheses (Rails `select("title AS t")`).
pub(crate) fn fragment_bare<S: Sink>(text: &str, binds: &[Bind], out: &mut S) -> R {
    fragment_with(text, binds, out, false)
}

fn fragment_with<S: Sink>(text: &str, binds: &[Bind], out: &mut S, wrap: bool) -> R {
    let mut next = binds.iter();
    let mut quote: Option<char> = None;
    let mut chunk = String::from(if wrap { "(" } else { "" });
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
    if wrap {
        chunk.push(')');
    }
    out.push(&chunk);
    Ok(())
}
