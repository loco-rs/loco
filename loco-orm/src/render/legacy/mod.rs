//! Turns Loco's AST into SQL text and binds. The only module that names `sea_query`
//! (SPEC §1.3).

use sea_query as sq;
#[allow(unused_imports)]
use sea_query::{QueryStatementBuilder, QueryStatementWriter};
use sq::Alias;

use crate::ast::{
    BinOp, ConflictAction, ConflictAst, DeleteAst, FrameBound, FrameUnit, Func, InsertAst,
    LockStrength, LockWait, Node, Nulls, SelectAst, SetOp, Statement, UpdateAst, WindowAst,
};
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{Bind, Element, LogicalType};

#[cfg(any(test, feature = "dual-render"))]
pub mod ddl;

const fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

pub(super) fn bind_to_value(bind: &Bind) -> Result<sq::Value> {
    Ok(match bind {
        Bind::Null(kind) => match kind {
            LogicalType::Bool => sq::Value::Bool(None),
            LogicalType::SmallInt => sq::Value::SmallInt(None),
            LogicalType::Integer => sq::Value::Int(None),
            LogicalType::BigInt => sq::Value::BigInt(None),
            LogicalType::Real => sq::Value::Float(None),
            LogicalType::Double => sq::Value::Double(None),
            LogicalType::Decimal => sq::Value::Decimal(None),
            // An array is sent as text under a cast: see `bind_expr`.
            LogicalType::Text | LogicalType::Array(_) => sq::Value::String(None),
            LogicalType::Bytes => sq::Value::Bytes(None),
            LogicalType::Timestamp => sq::Value::ChronoDateTimeUtc(None),
            LogicalType::NaiveDateTime => sq::Value::ChronoDateTime(None),
            LogicalType::Date => sq::Value::ChronoDate(None),
            LogicalType::Time => sq::Value::ChronoTime(None),
            LogicalType::Uuid => sq::Value::Uuid(None),
            LogicalType::Json => sq::Value::Json(None),
        },
        Bind::Bool(v) => sq::Value::Bool(Some(*v)),
        Bind::I16(v) => sq::Value::SmallInt(Some(*v)),
        Bind::I32(v) => sq::Value::Int(Some(*v)),
        Bind::I64(v) => sq::Value::BigInt(Some(*v)),
        Bind::F32(v) => sq::Value::Float(Some(*v)),
        Bind::F64(v) => sq::Value::Double(Some(*v)),
        Bind::Text(v) => sq::Value::String(Some(v.clone())),
        Bind::Bytes(v) => sq::Value::Bytes(Some(v.clone())),
        Bind::Timestamp(v) => sq::Value::ChronoDateTimeUtc(Some(*v)),
        Bind::NaiveDateTime(v) => sq::Value::ChronoDateTime(Some(*v)),
        Bind::Date(v) => sq::Value::ChronoDate(Some(*v)),
        Bind::Time(v) => sq::Value::ChronoTime(Some(*v)),
        Bind::Uuid(v) => sq::Value::Uuid(Some(*v)),
        Bind::Decimal(v) => sq::Value::Decimal(Some(*v)),
        Bind::Json(v) => sq::Value::Json(Some(Box::new(v.clone()))),
        Bind::Array(_, items) => sq::Value::String(Some(array_literal(items)?)),
        Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
    })
}

/// A bind as an expression. An array goes out as its text form under a cast,
/// `CAST($1 AS integer[])`, so that no sea-query array value is ever built; SQLite
/// has no arrays.
fn bind_expr(bind: &Bind, dialect: Dialect) -> Result<sq::Expr> {
    let value = sq::Expr::Value(bind_to_value(bind)?);
    let (Bind::Array(element, _) | Bind::Null(LogicalType::Array(element))) = bind else {
        return Ok(value);
    };
    if dialect != Dialect::Postgres {
        return Err(unsupported("array columns", dialect));
    }
    let name = match element {
        Element::Bool => "boolean[]",
        Element::SmallInt => "smallint[]",
        Element::Integer => "integer[]",
        Element::BigInt => "bigint[]",
        Element::Double => "double precision[]",
        Element::Text => "text[]",
        Element::Uuid => "uuid[]",
    };
    Ok(sq::Expr::FunctionCall(sq::Func::cast_as(
        value,
        Alias::new(name),
    )))
}

/// PostgreSQL's text form of an array: `{1,2}`, `{"a","b \"quoted\""}`.
fn array_literal(items: &[Bind]) -> Result<String> {
    use std::fmt::Write as _;
    let mut out = String::from("{");
    for (n, item) in items.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        // Writing to a `String` cannot fail.
        let _ = match item {
            Bind::Bool(v) => write!(out, "{}", if *v { 't' } else { 'f' }),
            Bind::I16(v) => write!(out, "{v}"),
            Bind::I32(v) => write!(out, "{v}"),
            Bind::I64(v) => write!(out, "{v}"),
            Bind::F64(v) if v.is_nan() => write!(out, "NaN"),
            Bind::F64(v) if v.is_infinite() => {
                write!(out, "{}Infinity", if *v < 0.0 { "-" } else { "" })
            }
            Bind::F64(v) => write!(out, "{v:?}"),
            Bind::Uuid(v) => write!(out, "{}", v.hyphenated()),
            Bind::Text(v) => {
                out.push('"');
                for c in v.chars() {
                    if matches!(c, '"' | '\\') {
                        out.push('\\');
                    }
                    out.push(c);
                }
                out.push('"');
                Ok(())
            }
            other => {
                return Err(Error::Configuration(format!(
                    "{other:?} cannot be an array element"
                )))
            }
        };
    }
    out.push('}');
    Ok(out)
}

pub(super) fn value_to_bind(value: sq::Value, dialect: Dialect) -> Result<Bind> {
    Ok(match value {
        sq::Value::Bool(v) => v.map_or(Bind::Null(LogicalType::Bool), Bind::Bool),
        sq::Value::SmallInt(v) => v.map_or(Bind::Null(LogicalType::SmallInt), Bind::I16),
        sq::Value::Int(v) => v.map_or(Bind::Null(LogicalType::Integer), Bind::I32),
        sq::Value::BigInt(v) => v.map_or(Bind::Null(LogicalType::BigInt), Bind::I64),
        sq::Value::BigUnsigned(v) => match v {
            None => Bind::Null(LogicalType::BigInt),
            Some(n) => Bind::I64(i64::try_from(n).map_err(|_| Error::ValueOutOfRange {
                column: None,
                message: format!("{n} does not fit a 64-bit signed integer"),
            })?),
        },
        sq::Value::Float(v) => v.map_or(Bind::Null(LogicalType::Real), Bind::F32),
        sq::Value::Double(v) => v.map_or(Bind::Null(LogicalType::Double), Bind::F64),
        sq::Value::String(v) => v.map_or(Bind::Null(LogicalType::Text), Bind::Text),
        sq::Value::Bytes(v) => v.map_or(Bind::Null(LogicalType::Bytes), Bind::Bytes),
        sq::Value::ChronoDateTimeUtc(v) => {
            v.map_or(Bind::Null(LogicalType::Timestamp), Bind::Timestamp)
        }
        sq::Value::ChronoDateTime(v) => {
            v.map_or(Bind::Null(LogicalType::NaiveDateTime), Bind::NaiveDateTime)
        }
        sq::Value::ChronoDate(v) => v.map_or(Bind::Null(LogicalType::Date), Bind::Date),
        sq::Value::ChronoTime(v) => v.map_or(Bind::Null(LogicalType::Time), Bind::Time),
        sq::Value::Uuid(v) => v.map_or(Bind::Null(LogicalType::Uuid), Bind::Uuid),
        sq::Value::Decimal(v) => v.map_or(Bind::Null(LogicalType::Decimal), Bind::Decimal),
        sq::Value::Json(v) => match v {
            None => Bind::Null(LogicalType::Json),
            Some(json) => Bind::Json(*json),
        },
        _ => return Err(unsupported("bind value type", dialect)),
    })
}

/// `TRUE` / `FALSE`: both dialects read the keywords (SQLite since 3.23).
fn constant(value: bool) -> sq::Expr {
    sq::Expr::cust(if value { "TRUE" } else { "FALSE" })
}

/// A table name as sea-query takes it: `schema.t` is the two parts `"schema"."t"`.
fn table_ref(name: &str) -> sq::TableRef {
    match name.split_once('.') {
        Some((schema, table)) => sq::IntoTableRef::into_table_ref((Alias::new(schema), Alias::new(table))),
        None => sq::IntoTableRef::into_table_ref(Alias::new(name)),
    }
}

fn col(table: &str, column: &str) -> sq::Expr {
    match table.split_once('.') {
        Some((schema, table)) => {
            sq::Expr::col((Alias::new(schema), Alias::new(table), Alias::new(column)))
        }
        None => sq::Expr::col((Alias::new(table), Alias::new(column))),
    }
}

fn binary(left: sq::Expr, op: sq::BinOper, right: sq::Expr) -> sq::Expr {
    sq::Expr::Binary(Box::new(left), op, Box::new(right))
}

fn text(value: &str) -> sq::Expr {
    sq::Expr::Value(sq::Value::String(Some(value.to_string())))
}

fn call(name: &'static str, args: Vec<sq::Expr>) -> sq::Expr {
    sq::Expr::FunctionCall(sq::Func::cust(Alias::new(name)).args(args))
}

/// Custom SQL around rendered sub-expressions: each `?` of `template` is the next of
/// `exprs`. A `?` must be followed by a space, a `)`, a `,` or the end of the
/// template, and the template must hold exactly `exprs.len()` of them (sea-query
/// indexes `exprs` by the placeholders it finds).
fn tpl(template: &str, exprs: Vec<sq::Expr>, dialect: Dialect) -> sq::Expr {
    debug_assert_eq!(template.matches('?').count(), exprs.len());
    let text = match dialect {
        Dialect::Sqlite => template.to_string(),
        Dialect::Postgres => {
            let mut out = String::with_capacity(template.len() + exprs.len());
            let mut n = 0;
            for c in template.chars() {
                if c == '?' {
                    n += 1;
                    out.push('$');
                    out.push_str(&n.to_string());
                } else {
                    out.push(c);
                }
            }
            out
        }
    };
    sq::Expr::cust_with_exprs(text, exprs)
}

/// An operand of a [`tpl`] template: anything but a column, value, function call or
/// `CASE` gets parentheses, since the template is written without knowing it.
fn atom(inner: sq::Expr, dialect: Dialect) -> sq::Expr {
    match inner {
        sq::Expr::Column(_)
        | sq::Expr::Value(_)
        | sq::Expr::FunctionCall(_)
        | sq::Expr::Case(_) => inner,
        other => tpl("(?)", vec![other], dialect),
    }
}

/// `LIKE` and its relatives. PostgreSQL has `ILIKE`; SQLite folds both sides with
/// `lower` (the driver turns `case_sensitive_like` on, so `LIKE` itself is exact).
fn like(
    mut left: sq::Expr,
    mut right: sq::Expr,
    negated: bool,
    case_insensitive: bool,
    escape: Option<char>,
    dialect: Dialect,
) -> sq::Expr {
    let escape = escape.map(|c| text(&c.to_string()));
    if case_insensitive && dialect == Dialect::Postgres {
        let (left, right) = (atom(left, dialect), atom(right, dialect));
        return match (negated, escape) {
            (false, None) => tpl("? ILIKE ?", vec![left, right], dialect),
            (true, None) => tpl("? NOT ILIKE ?", vec![left, right], dialect),
            (false, Some(c)) => tpl("? ILIKE ? ESCAPE ?", vec![left, right, c], dialect),
            (true, Some(c)) => tpl("? NOT ILIKE ? ESCAPE ?", vec![left, right, c], dialect),
        };
    }
    if case_insensitive {
        left = sq::Expr::FunctionCall(sq::Func::lower(left));
        right = sq::Expr::FunctionCall(sq::Func::lower(right));
    }
    if let Some(c) = escape {
        right = binary(right, sq::BinOper::Escape, c);
    }
    let op = if negated {
        sq::BinOper::NotLike
    } else {
        sq::BinOper::Like
    };
    binary(left, op, right)
}

fn frame_bound(bound: FrameBound) -> String {
    match bound {
        FrameBound::UnboundedPreceding => "UNBOUNDED PRECEDING".to_string(),
        FrameBound::Preceding(n) => format!("{n} PRECEDING"),
        FrameBound::CurrentRow => "CURRENT ROW".to_string(),
        FrameBound::Following(n) => format!("{n} FOLLOWING"),
        FrameBound::UnboundedFollowing => "UNBOUNDED FOLLOWING".to_string(),
    }
}

/// `func OVER (PARTITION BY … ORDER BY … frame)`. sea-query's own window support
/// hangs off the select statement, so the clause is a [`tpl`] around the rendered
/// function, partition keys and ordering terms.
fn over(func: sq::Expr, window: &WindowAst, dialect: Dialect) -> Result<sq::Expr> {
    let mut exprs = vec![func];
    let mut clauses = Vec::new();
    if !window.partition.is_empty() {
        let mut keys = Vec::with_capacity(window.partition.len());
        for key in &window.partition {
            exprs.push(atom(expr(key, dialect)?, dialect));
            keys.push("?");
        }
        clauses.push(format!("PARTITION BY {}", keys.join(", ")));
    }
    if !window.order.is_empty() {
        let mut terms = Vec::with_capacity(window.order.len());
        for term in &window.order {
            exprs.push(atom(expr(&term.expr, dialect)?, dialect));
            let direction = if term.desc { "DESC" } else { "ASC" };
            terms.push(match term.nulls {
                None => format!("? {direction}"),
                Some(Nulls::First) => format!("? {direction} NULLS FIRST"),
                Some(Nulls::Last) => format!("? {direction} NULLS LAST"),
            });
        }
        clauses.push(format!("ORDER BY {}", terms.join(", ")));
    }
    if let Some((unit, start, end)) = window.frame {
        // A frame runs forwards; the databases reject one that cannot.
        if start == FrameBound::UnboundedFollowing || end == FrameBound::UnboundedPreceding {
            return Err(Error::Configuration(
                "a window frame cannot start at UNBOUNDED FOLLOWING or end at UNBOUNDED PRECEDING"
                    .to_string(),
            ));
        }
        let unit = match unit {
            FrameUnit::Rows => "ROWS",
            FrameUnit::Range => "RANGE",
            FrameUnit::Groups => "GROUPS",
        };
        clauses.push(format!(
            "{unit} BETWEEN {} AND {}",
            frame_bound(start),
            frame_bound(end)
        ));
    }
    Ok(tpl(
        &format!("? OVER ({})", clauses.join(" ")),
        exprs,
        dialect,
    ))
}

// One arm per AST node.
#[allow(clippy::too_many_lines)]
fn expr(node: &Node, dialect: Dialect) -> Result<sq::Expr> {
    Ok(match node {
        Node::Column { table, column } => col(table, column),
        Node::Bind(bind) => bind_expr(bind, dialect)?,
        Node::Const(value) => constant(*value),
        // SQLite has no XOR operator: the bits of either side less the bits of both.
        Node::Binary(left, BinOp::BitXor, right) if dialect == Dialect::Sqlite => {
            let (left, right) = (expr(left, dialect)?, expr(right, dialect)?);
            binary(
                binary(left.clone(), sq::BinOper::BitOr, right.clone()),
                sq::BinOper::Sub,
                binary(left, sq::BinOper::BitAnd, right),
            )
        }
        Node::BitNot(inner) => tpl("~?", vec![atom(expr(inner, dialect)?, dialect)], dialect),
        Node::Binary(_, BinOp::ArrayContains | BinOp::ArrayOverlaps | BinOp::AnyOf, _)
            if dialect != Dialect::Postgres =>
        {
            return Err(unsupported("array operators", dialect));
        }
        Node::Binary(_, BinOp::JsonContains, _) if dialect != Dialect::Postgres => {
            return Err(unsupported("jsonb containment", dialect));
        }
        Node::Binary(value, BinOp::AnyOf, array) => tpl(
            "? = ANY(?)",
            vec![atom(expr(value, dialect)?, dialect), expr(array, dialect)?],
            dialect,
        ),
        Node::Binary(left, op, right) => {
            let op = match op {
                BinOp::Eq => sq::BinOper::Equal,
                BinOp::Ne => sq::BinOper::NotEqual,
                BinOp::Gt => sq::BinOper::GreaterThan,
                BinOp::Ge => sq::BinOper::GreaterThanOrEqual,
                BinOp::Lt => sq::BinOper::SmallerThan,
                BinOp::Le => sq::BinOper::SmallerThanOrEqual,
                BinOp::And => sq::BinOper::And,
                BinOp::Or => sq::BinOper::Or,
                BinOp::Add => sq::BinOper::Add,
                BinOp::Sub => sq::BinOper::Sub,
                BinOp::Mul => sq::BinOper::Mul,
                BinOp::Div => sq::BinOper::Div,
                BinOp::Concat => sq::BinOper::Custom("||"),
                BinOp::BitAnd => sq::BinOper::BitAnd,
                BinOp::BitOr => sq::BinOper::BitOr,
                BinOp::BitXor => sq::BinOper::Custom("#"),
                BinOp::ShiftLeft => sq::BinOper::LShift,
                BinOp::ShiftRight => sq::BinOper::RShift,
                BinOp::ArrayContains | BinOp::JsonContains => sq::BinOper::Custom("@>"),
                BinOp::ArrayOverlaps => sq::BinOper::Custom("&&"),
                BinOp::AnyOf => return Err(unsupported("array operators", dialect)),
            };
            binary(expr(left, dialect)?, op, expr(right, dialect)?)
        }
        Node::Not(inner) => sq::Expr::Unary(sq::UnOper::Not, Box::new(expr(inner, dialect)?)),
        Node::IsNull(inner) => binary(
            expr(inner, dialect)?,
            sq::BinOper::Is,
            sq::Expr::Keyword(sq::Keyword::Null),
        ),
        Node::IsNotNull(inner) => binary(
            expr(inner, dialect)?,
            sq::BinOper::IsNot,
            sq::Expr::Keyword(sq::Keyword::Null),
        ),
        Node::In {
            expr: inner,
            list,
            negated,
        } => {
            if list.is_empty() {
                // `x IN ()` is not SQL; an empty list matches nothing.
                return Ok(sq::Expr::cust(if *negated { "(1 = 1)" } else { "(1 = 0)" }));
            }
            let mut items = Vec::with_capacity(list.len());
            for item in list {
                items.push(expr(item, dialect)?);
            }
            binary(
                expr(inner, dialect)?,
                if *negated {
                    sq::BinOper::NotIn
                } else {
                    sq::BinOper::In
                },
                sq::Expr::Tuple(items),
            )
        }
        Node::Between {
            expr: inner,
            low,
            high,
        } => tpl(
            "? BETWEEN ? AND ?",
            vec![
                atom(expr(inner, dialect)?, dialect),
                atom(expr(low, dialect)?, dialect),
                atom(expr(high, dialect)?, dialect),
            ],
            dialect,
        ),
        Node::Like {
            expr: inner,
            pattern,
            negated,
            case_insensitive,
            escape,
        } => like(
            expr(inner, dialect)?,
            expr(pattern, dialect)?,
            *negated,
            *case_insensitive,
            *escape,
            dialect,
        ),
        // D56: these three never use LIKE, so they need no escaping and are
        // case-sensitive on both dialects.
        Node::Contains {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                return Ok(constant(true));
            }
            let name = match dialect {
                Dialect::Sqlite => "instr",
                Dialect::Postgres => "strpos",
            };
            binary(
                call(name, vec![expr(inner, dialect)?, text(literal)]),
                sq::BinOper::GreaterThan,
                sq::Expr::Value(sq::Value::Int(Some(0))),
            )
        }
        Node::StartsWith {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                return Ok(constant(true));
            }
            let head = match dialect {
                Dialect::Sqlite => call(
                    "substr",
                    vec![
                        expr(inner, dialect)?,
                        sq::Expr::Value(sq::Value::Int(Some(1))),
                        call("length", vec![text(literal)]),
                    ],
                ),
                Dialect::Postgres => call(
                    "left",
                    vec![expr(inner, dialect)?, call("length", vec![text(literal)])],
                ),
            };
            binary(head, sq::BinOper::Equal, text(literal))
        }
        Node::EndsWith {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                return Ok(constant(true));
            }
            let tail = match dialect {
                Dialect::Sqlite => call(
                    "substr",
                    vec![
                        expr(inner, dialect)?,
                        binary(
                            sq::Expr::Value(sq::Value::Int(Some(0))),
                            sq::BinOper::Sub,
                            call("length", vec![text(literal)]),
                        ),
                    ],
                ),
                Dialect::Postgres => call(
                    "right",
                    vec![expr(inner, dialect)?, call("length", vec![text(literal)])],
                ),
            };
            binary(tail, sq::BinOper::Equal, text(literal))
        }
        Node::Distinct {
            left,
            right,
            negated,
        } => {
            let (left, right) = (expr(left, dialect)?, expr(right, dialect)?);
            match (dialect, *negated) {
                // SQLite's `IS` and `IS NOT` compare any two values NULL-safely.
                (Dialect::Sqlite, false) => binary(left, sq::BinOper::IsNot, right),
                (Dialect::Sqlite, true) => binary(left, sq::BinOper::Is, right),
                (Dialect::Postgres, false) => tpl(
                    "? IS DISTINCT FROM ?",
                    vec![atom(left, dialect), atom(right, dialect)],
                    dialect,
                ),
                (Dialect::Postgres, true) => tpl(
                    "? IS NOT DISTINCT FROM ?",
                    vec![atom(left, dialect), atom(right, dialect)],
                    dialect,
                ),
            }
        }
        Node::Case {
            operand: Some(operand),
            arms,
            otherwise,
        } => {
            // sea-query's `CaseStatement` has no operand.
            let mut template = String::from("CASE ?");
            let mut parts = vec![atom(expr(operand, dialect)?, dialect)];
            for (candidate, value) in arms {
                template.push_str(" WHEN ? THEN ?");
                parts.push(atom(expr(candidate, dialect)?, dialect));
                parts.push(atom(expr(value, dialect)?, dialect));
            }
            if let Some(value) = otherwise {
                template.push_str(" ELSE ?");
                parts.push(atom(expr(value, dialect)?, dialect));
            }
            template.push_str(" END");
            tpl(&template, parts, dialect)
        }
        Node::Case {
            operand: None,
            arms,
            otherwise,
        } => {
            let mut case = sq::CaseStatement::new();
            for (cond, value) in arms {
                case = case.case(expr(cond, dialect)?, expr(value, dialect)?);
            }
            if let Some(value) = otherwise {
                case = case.finally(expr(value, dialect)?);
            }
            sq::Expr::Case(Box::new(case))
        }
        Node::Func(func, args) => {
            let mut rendered = Vec::with_capacity(args.len());
            for arg in args {
                rendered.push(expr(arg, dialect)?);
            }
            let mut args = rendered.into_iter();
            let mut first = || {
                args.next().ok_or_else(|| {
                    Error::Configuration("function called without an argument".to_string())
                })
            };
            let call = match func {
                Func::Count => sq::Func::count(first()?),
                Func::CountDistinct => sq::Func::count_distinct(first()?),
                Func::Sum => sq::Func::sum(first()?),
                // sea-query builds `DISTINCT` inside a call for `COUNT` only.
                Func::SumDistinct => {
                    return Ok(tpl("SUM(DISTINCT ?)", vec![first()?], dialect));
                }
                Func::Avg => sq::Func::avg(first()?),
                Func::AvgDistinct => {
                    return Ok(tpl("AVG(DISTINCT ?)", vec![first()?], dialect));
                }
                Func::Min => sq::Func::min(first()?),
                Func::Max => sq::Func::max(first()?),
                Func::Lower => sq::Func::lower(first()?),
                Func::Upper => sq::Func::upper(first()?),
                Func::Length => sq::Func::cust(Alias::new("length")).arg(first()?),
                Func::Abs => sq::Func::abs(first()?),
                Func::RowNumber => sq::Func::cust(Alias::new("ROW_NUMBER")),
                Func::Rank => sq::Func::cust(Alias::new("RANK")),
                Func::DenseRank => sq::Func::cust(Alias::new("DENSE_RANK")),
                Func::Lag => sq::Func::cust(Alias::new("LAG")).arg(first()?),
                Func::Lead => sq::Func::cust(Alias::new("LEAD")).arg(first()?),
                Func::Coalesce => {
                    let head = first()?;
                    let mut all = vec![head];
                    all.extend(args);
                    sq::Func::coalesce(all)
                }
            };
            sq::Expr::FunctionCall(call)
        }
        Node::Over { func, window } => over(expr(func, dialect)?, window, dialect)?,
        Node::Filter { aggregate, cond } => tpl(
            "? FILTER (WHERE ?)",
            vec![expr(aggregate, dialect)?, expr(cond, dialect)?],
            dialect,
        ),
        Node::CountStar => sq::Expr::cust("COUNT(*)"),
        Node::Star => sq::Expr::cust("*"),
        Node::Keyed(inner, _) | Node::Aliased(inner, _) => expr(inner, dialect)?,
        Node::AliasRef(name) => sq::Expr::col(Alias::new(*name)),
        Node::Key(n) => sq::Expr::col(Alias::new(format!("__k{n}"))),
        Node::Exists { query, negated } => {
            let exists = sq::Expr::exists(select_statement(query, dialect)?);
            if *negated {
                sq::Expr::Unary(sq::UnOper::Not, Box::new(exists))
            } else {
                exists
            }
        }
        Node::Cast(inner, to) => {
            let name = match to {
                LogicalType::BigInt => "BIGINT",
                LogicalType::Integer => "INTEGER",
                LogicalType::Double => "DOUBLE PRECISION",
                LogicalType::Text => "TEXT",
                _ => return Err(unsupported("cast to this type", dialect)),
            };
            sq::Expr::FunctionCall(sq::Func::cast_as(expr(inner, dialect)?, Alias::new(name)))
        }
        Node::Scalar(query) => {
            sq::Expr::SubQuery(None, Box::new(select_statement(query, dialect)?.into()))
        }
        Node::InQuery {
            expr: inner,
            query,
            negated,
        } => binary(
            expr(inner, dialect)?,
            if *negated {
                sq::BinOper::NotIn
            } else {
                sq::BinOper::In
            },
            sq::Expr::SubQuery(None, Box::new(select_statement(query, dialect)?.into())),
        ),
    })
}

/// The compound select inside a derived table that adds nothing to it:
/// `SELECT <cols> FROM (<cols of a> UNION <cols of b>) AS t` with no clause of its
/// own returns the rows of the compound itself, so that is what gets rendered.
/// This is what `Query::union` builds until the result is filtered or ordered.
fn redundant_wrapper(ast: &SelectAst) -> Option<&SelectAst> {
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
        && ast.set_ops.is_empty()
        && ast.ctes.is_empty();
    let same_columns = inner.columns == ast.columns
        && inner.table == ast.table
        && inner
            .set_ops
            .iter()
            .all(|(_, arm)| arm.columns == ast.columns);
    (plain && same_columns && !inner.set_ops.is_empty()).then_some(inner)
}

/// A select that cannot stand bare as an arm of a compound select (its own order,
/// window, `WITH` or compound) becomes `SELECT * FROM (arm) AS __set<n>`.
fn compound_arm(ast: &SelectAst, n: usize, dialect: Dialect) -> Result<sq::SelectStatement> {
    let st = select_statement(ast, dialect)?;
    let bare = redundant_wrapper(ast).is_none()
        && ast.order.is_empty()
        && ast.limit.is_none()
        && ast.offset.is_none()
        && ast.ctes.is_empty()
        && ast.set_ops.is_empty();
    if bare {
        return Ok(st);
    }
    let mut outer = sq::SelectStatement::new();
    outer
        .column(sq::Asterisk)
        .from_subquery(st, Alias::new(format!("__set{n}")));
    Ok(outer)
}

/// `UNION`/`INTERSECT`/`EXCEPT`: each arm keeps its own order and limit.
fn compound_statement(ast: &SelectAst, dialect: Dialect) -> Result<sq::SelectStatement> {
    if ast.lock.is_some() {
        return Err(unsupported("row lock on a compound select", dialect));
    }
    let mut base = ast.clone();
    let arms = std::mem::take(&mut base.set_ops);
    let mut st = compound_arm(&base, 0, dialect)?;
    for (n, (op, arm)) in arms.iter().enumerate() {
        let kind = match op {
            SetOp::Union => sq::UnionType::Distinct,
            SetOp::UnionAll => sq::UnionType::All,
            SetOp::Intersect => sq::UnionType::Intersect,
            SetOp::Except => sq::UnionType::Except,
        };
        st.union(kind, compound_arm(arm, n + 1, dialect)?);
    }
    Ok(st)
}

fn lock_clause(ast: &SelectAst, st: &mut sq::SelectStatement, dialect: Dialect) -> Result<()> {
    let Some(lock) = ast.lock else {
        return Ok(());
    };
    // SPEC §4.9: SQLite has no row locks (a write transaction locks the whole database),
    // so the clause renders as nothing, as in Rails, and `with_lock` stays portable.
    if dialect == Dialect::Sqlite {
        return Ok(());
    }
    if ast.from.is_some() || ast.distinct || !ast.group_by.is_empty() || ast.having.is_some() {
        return Err(unsupported(
            "row lock on a derived, distinct or grouped select",
            dialect,
        ));
    }
    let kind = match lock.strength {
        LockStrength::Update => sq::LockType::Update,
        LockStrength::NoKeyUpdate => sq::LockType::NoKeyUpdate,
        LockStrength::Share => sq::LockType::Share,
        LockStrength::KeyShare => sq::LockType::KeyShare,
    };
    // With joins, lock the rows of the queried table only (`FOR UPDATE OF t`): the
    // nullable side of an outer join cannot be locked.
    let tables: Vec<Alias> = if ast.joins.is_empty() {
        Vec::new()
    } else {
        vec![Alias::new(ast.table)]
    };
    match lock.wait {
        LockWait::Wait => st.lock_with_tables(kind, tables),
        LockWait::Nowait => st.lock_with_tables_behavior(kind, tables, sq::LockBehavior::Nowait),
        LockWait::SkipLocked => {
            st.lock_with_tables_behavior(kind, tables, sq::LockBehavior::SkipLocked)
        }
    };
    Ok(())
}

/// Does the select already call its output columns `names`? The names of a
/// compound are those of its first arm; a column is called by its own name and an
/// aliased entry by its alias, anything else has no portable name.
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

fn with_clause(ast: &SelectAst, st: &mut sq::SelectStatement, dialect: Dialect) -> Result<()> {
    // sea-query asserts that a WITH clause has at least one table.
    if ast.ctes.is_empty() {
        return Ok(());
    }
    let mut clause = sq::WithClause::new();
    clause.recursive(ast.ctes.iter().any(|cte| cte.recursive));
    for cte in &ast.ctes {
        let mut table = sq::CommonTableExpression::new();
        table.table_name(Alias::new(cte.name));
        // `name (columns) AS (…)` renames the select's columns; when they already
        // carry those names the list says nothing and is left out.
        if !names_its_columns(&cte.query, &cte.columns) {
            table.columns(cte.columns.iter().map(|c| Alias::new(*c)));
        }
        table.query(select_statement(&cte.query, dialect)?);
        clause.cte(table);
    }
    st.with_cte(clause);
    Ok(())
}

fn select_statement(ast: &SelectAst, dialect: Dialect) -> Result<sq::SelectStatement> {
    if let Some(message) = &ast.invalid {
        return Err(crate::error::Error::Configuration(message.clone()));
    }
    if let Some(feature) = ast.pending {
        return Err(unsupported(feature, dialect));
    }
    if !ast.set_ops.is_empty() {
        return compound_statement(ast, dialect);
    }
    if let Some(inner) = redundant_wrapper(ast) {
        return compound_statement(inner, dialect);
    }
    let mut st = sq::SelectStatement::new();
    if ast.columns.is_empty() {
        st.expr(sq::Expr::cust("1"));
    }
    for column in &ast.columns {
        match column {
            Node::Keyed(inner, n) => {
                st.expr_as(expr(inner, dialect)?, Alias::new(format!("__k{n}")));
            }
            Node::Aliased(inner, name) => {
                st.expr_as(expr(inner, dialect)?, Alias::new(*name));
            }
            other => {
                st.expr(expr(other, dialect)?);
            }
        }
    }
    match &ast.from {
        Some(inner) => {
            st.from_subquery(select_statement(inner, dialect)?, Alias::new(ast.table));
        }
        None if ast.tableless => {}
        None => {
            st.from(table_ref(ast.table));
        }
    }
    for join in &ast.joins {
        let kind = if join.left {
            sq::JoinType::LeftJoin
        } else {
            sq::JoinType::InnerJoin
        };
        let on = sq::Condition::all().add(expr(&join.on, dialect)?);
        match join.alias {
            Some(alias) => st.join_as(kind, table_ref(join.table), Alias::new(alias), on),
            None => st.join(kind, table_ref(join.table), on),
        };
    }
    if let Some(filter) = &ast.filter {
        st.and_where(expr(filter, dialect)?);
    }
    if !ast.group_by.is_empty() {
        let mut groups = Vec::with_capacity(ast.group_by.len());
        for group in &ast.group_by {
            groups.push(expr(group, dialect)?);
        }
        st.add_group_by(groups);
    }
    if let Some(having) = &ast.having {
        st.and_having(expr(having, dialect)?);
    }
    for order in &ast.order {
        let direction = if order.desc {
            sq::Order::Desc
        } else {
            sq::Order::Asc
        };
        let rendered = expr(&order.expr, dialect)?;
        match order.nulls {
            None => {
                st.order_by_expr(rendered, direction);
            }
            Some(Nulls::First) => {
                st.order_by_expr_with_nulls(rendered, direction, sq::NullOrdering::First);
            }
            Some(Nulls::Last) => {
                st.order_by_expr_with_nulls(rendered, direction, sq::NullOrdering::Last);
            }
        }
    }
    if let Some(limit) = ast.limit {
        st.limit(limit);
    }
    if let Some(offset) = ast.offset {
        if ast.limit.is_none() && dialect == Dialect::Sqlite {
            // SQLite has no OFFSET without LIMIT; -1 would need a signed literal, so
            // use the largest value it accepts.
            st.limit(i64::MAX as u64);
        }
        st.offset(offset);
    }
    if ast.distinct {
        st.distinct();
    }
    lock_clause(ast, &mut st, dialect)?;
    with_clause(ast, &mut st, dialect)?;
    Ok(st)
}

fn finish(built: (String, sq::Values), dialect: Dialect) -> Result<Statement> {
    let (sql, values) = built;
    let mut binds = Vec::with_capacity(values.0.len());
    for value in values.0 {
        binds.push(value_to_bind(value, dialect)?);
    }
    Ok(Statement {
        sql,
        binds,
        reports: Vec::new(),
        skip_cache: false,
    })
}

macro_rules! build {
    ($st:expr, $dialect:expr) => {
        match $dialect {
            Dialect::Sqlite => finish($st.build(sq::SqliteQueryBuilder), $dialect),
            Dialect::Postgres => finish($st.build(sq::PostgresQueryBuilder), $dialect),
        }
    };
}

/// Render a `SELECT`.
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement> {
    let st = select_statement(ast, dialect)?;
    let mut statement = build!(st, dialect)?;
    statement.skip_cache = ast.skip_cache;
    statement.reports.clone_from(&ast.reports);
    if !ast.annotations.is_empty() {
        annotate(&mut statement.sql, &ast.annotations);
    }
    Ok(statement)
}

/// Rails `sanitize_as_sql_comment`: strip a comment's own delimiters, then space apart
/// any `*/` or `/*` inside.
fn comment_text(note: &str) -> String {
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

/// Write the `annotate` comments where Arel puts them: after the select's own clauses
/// (`WHERE`, `GROUP BY`, `HAVING`), before `ORDER BY`, `LIMIT`, `OFFSET` and a row lock.
/// The statement's outermost clause keywords are found by a scan that skips quoted
/// identifiers and text and anything inside parentheses.
fn annotate(sql: &mut String, notes: &[&str]) {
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

fn returning(columns: &[&'static str]) -> sq::ReturningClause {
    sq::Query::returning().columns(columns.iter().map(|c| Alias::new(*c)))
}

fn on_conflict(conflict: &ConflictAst, dialect: Dialect) -> Result<sq::OnConflict> {
    let mut on = if conflict.target.is_empty() {
        sq::OnConflict::new()
    } else {
        sq::OnConflict::columns(conflict.target.iter().map(|c| Alias::new(*c)))
    };
    if let Some(predicate) = &conflict.target_where {
        on.target_and_where(expr(predicate, dialect)?);
    }
    match &conflict.action {
        ConflictAction::Nothing => {
            on.do_nothing();
        }
        ConflictAction::Update { sets, filter } => {
            let mut values = Vec::with_capacity(sets.len());
            for (column, value) in sets {
                values.push((Alias::new(*column), expr(value, dialect)?));
            }
            on.values(values);
            if let Some(filter) = filter {
                on.action_and_where(expr(filter, dialect)?);
            }
        }
    }
    Ok(on)
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    let mut st = sq::InsertStatement::new();
    st.into_table(table_ref(ast.table));
    if ast.columns.is_empty() {
        st.or_default_values();
    } else {
        st.columns(ast.columns.iter().map(|c| Alias::new(*c)));
        for row in &ast.rows {
            let mut values = Vec::with_capacity(row.len());
            for bind in row {
                values.push(bind_expr(bind, dialect)?);
            }
            st.values(values)
                .map_err(|e| Error::Configuration(format!("cannot build INSERT: {e}")))?;
        }
    }
    if let Some(conflict) = &ast.conflict {
        st.on_conflict(on_conflict(conflict, dialect)?);
    }
    if !ast.returning.is_empty() {
        st.returning(returning(&ast.returning));
    }
    let mut statement = build!(st, dialect)?;
    if ast.columns.is_empty() && dialect == Dialect::Postgres {
        // sea-query writes `VALUES (DEFAULT)`, which sets only the first column to its
        // default; `DEFAULT VALUES` is the statement, and what SQLite already gets.
        statement.sql = statement
            .sql
            .replacen("\" VALUES (DEFAULT)", "\" DEFAULT VALUES", 1);
    }
    Ok(statement)
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement> {
    let mut st = sq::UpdateStatement::new();
    st.table(table_ref(ast.table));
    for (column, value) in &ast.sets {
        st.value(Alias::new(*column), expr(value, dialect)?);
    }
    if let Some(filter) = &ast.filter {
        st.and_where(expr(filter, dialect)?);
    }
    if !ast.returning.is_empty() {
        st.returning(returning(&ast.returning));
    }
    build!(st, dialect)
}

/// Render a `DELETE`.
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Result<Statement> {
    let mut st = sq::DeleteStatement::new();
    st.from_table(table_ref(ast.table));
    if let Some(filter) = &ast.filter {
        st.and_where(expr(filter, dialect)?);
    }
    build!(st, dialect)
}

mod insert_select;
pub use insert_select::insert_select;

#[cfg(test)]
mod tests {
    use super::{delete, insert, select, update};
    use crate::ast::{
        BinOp, CteAst, DeleteAst, InsertAst, JoinAst, LockAst, LockStrength, LockWait, Node,
        SelectAst, UpdateAst,
    };
    use crate::error::{Dialect, Error};
    use crate::types::Bind;

    fn column(table: &'static str, column: &'static str) -> Node {
        Node::Column { table, column }
    }

    fn id_is(n: i64) -> Node {
        Node::Binary(
            Box::new(column("posts", "id")),
            BinOp::Eq,
            Box::new(Node::Bind(Bind::I64(n))),
        )
    }

    fn sql(result: crate::error::Result<crate::ast::Statement>) -> String {
        match result {
            Ok(statement) => statement.sql,
            Err(error) => format!("error: {error}"),
        }
    }

    /// The sea-query APIs whose builders reach a `panic!`/`unimplemented!` (see
    /// `PANIC_AUDIT.md`) must never be named by the renderer.
    #[test]
    fn renderer_avoids_panicking_builder_apis() {
        let source = include_str!("mod.rs");
        let body = source.split("#[cfg(test)]").next().unwrap_or(source);
        for forbidden in [
            "cond_where",
            "or_where",
            "SubQueryOper",
            "PgFunction",
            "JoinOn",
            "FullOuterJoin",
            "TableCreateStatement",
            "TableAlterStatement",
            "IndexCreateStatement",
            "ForeignKey",
            "from_values",
            "Value::Array",
            "TableRef::SubQuery",
            "search(",
            "cycle(",
        ] {
            assert!(
                !body.contains(forbidden),
                "render/legacy/mod.rs names `{forbidden}`"
            );
        }

        // render/legacy/ddl.rs drives sea-query's schema builders (PANIC_AUDIT.md, U4).
        let source = include_str!("ddl.rs");
        let ddl = source.split("#[cfg(test)]").next().unwrap_or(source);
        for forbidden in [
            "cond_where",
            "or_where",
            "SubQueryOper",
            "PgFunction",
            "JoinOn",
            "from_values",
            "Value::Array",
            "TableRef",
            "search(",
            "cycle(",
            // alter options SQLite panics on; ddl.rs writes these as text
            "modify_column",
            ".add_foreign_key(",
            "drop_foreign_key",
            ".drop_constraint(",
            // standalone index / FK statements and their table-ref panics
            "Index::drop",
            "ForeignKey::drop",
            "IndexColumn",
            ".index(",
            "IndexCreateStatement",
            "truncate",
            "partition",
            "auto_increment",
            ".as_(",
        ] {
            assert!(
                !ddl.contains(forbidden),
                "render/legacy/ddl.rs names `{forbidden}`"
            );
        }
        // The only sea-query index is the primary key inside `CREATE TABLE` ...
        assert_eq!(
            ddl.matches("Index::create()").count(),
            1,
            "render/legacy/ddl.rs builds a standalone sea-query index"
        );
        // ... only `ColumnType::Custom` (no dialect-specific type panics) ...
        assert_eq!(
            ddl.matches("ColumnType::").count(),
            ddl.matches("ColumnType::custom(").count(),
            "render/legacy/ddl.rs builds a non-custom sea-query ColumnType"
        );
        // ... and every `ALTER TABLE` carries exactly one option (SQLite panics on 0 or >1).
        for (at, _) in ddl.match_indices("alter(table)") {
            let rest = &ddl[at + "alter(table)".len()..];
            let option = [".add_column(", ".drop_column(", ".rename_column("]
                .iter()
                .filter(|o| rest.starts_with(**o))
                .count();
            assert_eq!(
                option, 1,
                "render/legacy/ddl.rs: `alter(table)` without one option"
            );
            let line = rest.split('\n').next().unwrap_or(rest);
            let chained = [".add_column(", ".drop_column(", ".rename_column("]
                .iter()
                .map(|o| line.matches(o).count())
                .sum::<usize>();
            assert_eq!(
                chained, 1,
                "render/legacy/ddl.rs: `alter(table)` with several options"
            );
        }
    }

    #[test]
    fn insert_update_delete_render_on_both_dialects() {
        let ins = InsertAst {
            table: "posts",
            columns: vec!["title"],
            rows: vec![vec![Bind::Text("hi".into())]],
            conflict: None,
            returning: vec!["id", "title"],
        };
        let empty = InsertAst {
            table: "posts",
            columns: vec![],
            rows: vec![],
            conflict: None,
            returning: vec!["id"],
        };
        let many = InsertAst {
            table: "posts",
            columns: vec!["title", "views"],
            rows: vec![
                vec![Bind::Text("a".into()), Bind::I64(1)],
                vec![Bind::Text("b".into()), Bind::I64(2)],
            ],
            conflict: Some(crate::ast::ConflictAst::ignore()),
            returning: vec![],
        };
        for (dialect, expected) in [
            (
                Dialect::Sqlite,
                r#"INSERT INTO "posts" ("title", "views") VALUES (?, ?), (?, ?) ON CONFLICT  DO NOTHING"#,
            ),
            (
                Dialect::Postgres,
                r#"INSERT INTO "posts" ("title", "views") VALUES ($1, $2), ($3, $4) ON CONFLICT  DO NOTHING"#,
            ),
        ] {
            assert_eq!(sql(insert(&many, dialect)), expected);
        }
        let upd = UpdateAst {
            table: "posts",
            sets: vec![("title", Node::Bind(Bind::Text("x".into())))],
            filter: Some(id_is(1)),
            returning: vec!["id"],
        };
        let del = DeleteAst {
            table: "posts",
            filter: Some(id_is(2)),
        };
        for (dialect, expected) in [
            (
                Dialect::Sqlite,
                [
                    r#"INSERT INTO "posts" ("title") VALUES (?) RETURNING "id", "title""#,
                    r#"INSERT INTO "posts" DEFAULT VALUES RETURNING "id""#,
                    r#"UPDATE "posts" SET "title" = ? WHERE "posts"."id" = ? RETURNING "id""#,
                    r#"DELETE FROM "posts" WHERE "posts"."id" = ?"#,
                ],
            ),
            (
                Dialect::Postgres,
                [
                    r#"INSERT INTO "posts" ("title") VALUES ($1) RETURNING "id", "title""#,
                    r#"INSERT INTO "posts" DEFAULT VALUES RETURNING "id""#,
                    r#"UPDATE "posts" SET "title" = $1 WHERE "posts"."id" = $2 RETURNING "id""#,
                    r#"DELETE FROM "posts" WHERE "posts"."id" = $1"#,
                ],
            ),
        ] {
            assert_eq!(sql(insert(&ins, dialect)), expected[0]);
            assert_eq!(sql(insert(&empty, dialect)), expected[1]);
            assert_eq!(sql(update(&upd, dialect)), expected[2]);
            assert_eq!(sql(delete(&del, dialect)), expected[3]);
        }
    }

    fn locked(mut ast: SelectAst) -> SelectAst {
        ast.lock = Some(LockAst {
            strength: LockStrength::Update,
            wait: LockWait::SkipLocked,
        });
        ast
    }

    #[test]
    fn row_locks_are_a_capability_check() {
        let plain = locked(SelectAst::new("posts", vec![column("posts", "id")]));
        // SQLite locks the whole database for a write transaction, so the clause renders as nothing (D85).
        assert_eq!(
            sql(select(&plain, Dialect::Sqlite)),
            r#"SELECT "posts"."id" FROM "posts""#
        );
        assert_eq!(
            sql(select(&plain, Dialect::Postgres)),
            r#"SELECT "posts"."id" FROM "posts" FOR UPDATE SKIP LOCKED"#
        );
        let mut joined = SelectAst::new("posts", vec![column("posts", "id")]);
        joined.joins.push(JoinAst {
            left: false,
            table: "users",
            alias: None,
            on: Node::Const(true),
        });
        assert!(
            sql(select(&locked(joined), Dialect::Postgres)).contains(r#"FOR UPDATE OF "posts""#)
        );
        let mut grouped = SelectAst::new("posts", vec![column("posts", "id")]);
        grouped.distinct = true;
        assert!(matches!(
            select(&locked(grouped), Dialect::Postgres),
            Err(Error::Unsupported { .. })
        ));
        let mut compound = SelectAst::new("posts", vec![column("posts", "id")]);
        compound.set_ops.push((
            crate::ast::SetOp::Union,
            SelectAst::new("posts", vec![column("posts", "id")]),
        ));
        assert!(matches!(
            select(&locked(compound), Dialect::Postgres),
            Err(Error::Unsupported { .. })
        ));
    }

    #[test]
    fn empty_with_clause_is_never_built() {
        // sea-query asserts on an empty WITH; render only adds one for a non-empty list.
        let ast = SelectAst::new("posts", vec![column("posts", "id")]);
        assert!(ast.ctes.is_empty());
        assert_eq!(
            sql(select(&ast, Dialect::Sqlite)),
            r#"SELECT "posts"."id" FROM "posts""#
        );
        let mut with = SelectAst::new("posts", vec![column("posts", "id")]);
        with.ctes.push(CteAst {
            name: "posts",
            columns: vec!["id"],
            query: SelectAst::new("posts_src", vec![column("posts_src", "id")]),
            recursive: false,
        });
        assert!(sql(select(&with, Dialect::Postgres)).starts_with(r#"WITH "posts" AS"#));
    }
}
