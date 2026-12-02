//! Turns Loco's AST into SQL text and binds. The only module that names `sea_query`
//! (SPEC §1.3).

use sea_query as sq;
#[allow(unused_imports)]
use sea_query::{QueryStatementBuilder, QueryStatementWriter};
use sq::Alias;

use crate::ast::{BinOp, DeleteAst, Func, InsertAst, Node, Nulls, SelectAst, Statement, UpdateAst};
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{Bind, LogicalType};

pub mod ddl;

const fn unsupported(feature: &'static str, dialect: Dialect) -> Error {
    Error::Unsupported { feature, dialect }
}

fn bind_to_value(bind: &Bind) -> Result<sq::Value> {
    Ok(match bind {
        Bind::Null(kind) => match kind {
            LogicalType::Bool => sq::Value::Bool(None),
            LogicalType::SmallInt => sq::Value::SmallInt(None),
            LogicalType::Integer => sq::Value::Int(None),
            LogicalType::BigInt => sq::Value::BigInt(None),
            LogicalType::Real => sq::Value::Float(None),
            LogicalType::Double => sq::Value::Double(None),
            LogicalType::Decimal => sq::Value::Decimal(None),
            LogicalType::Text => sq::Value::String(None),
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
        Bind::Unencodable(message) => return Err(Error::Configuration(message.clone())),
    })
}

fn value_to_bind(value: sq::Value, dialect: Dialect) -> Result<Bind> {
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

fn col(table: &str, column: &str) -> sq::Expr {
    sq::Expr::col((Alias::new(table), Alias::new(column)))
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

// One arm per AST node.
#[allow(clippy::too_many_lines)]
fn expr(node: &Node, dialect: Dialect) -> Result<sq::Expr> {
    Ok(match node {
        Node::Column { table, column } => col(table, column),
        Node::Bind(bind) => sq::Expr::Value(bind_to_value(bind)?),
        Node::Const(true) => sq::Expr::cust("(1 = 1)"),
        Node::Const(false) => sq::Expr::cust("(1 = 0)"),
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
        } => binary(
            binary(
                expr(inner, dialect)?,
                sq::BinOper::GreaterThanOrEqual,
                expr(low, dialect)?,
            ),
            sq::BinOper::And,
            binary(
                expr(inner, dialect)?,
                sq::BinOper::SmallerThanOrEqual,
                expr(high, dialect)?,
            ),
        ),
        Node::Like {
            expr: inner,
            pattern,
            negated,
            case_insensitive,
        } => {
            let mut left = expr(inner, dialect)?;
            let mut right = expr(pattern, dialect)?;
            if *case_insensitive {
                left = sq::Expr::FunctionCall(sq::Func::lower(left));
                right = sq::Expr::FunctionCall(sq::Func::lower(right));
            }
            binary(
                left,
                if *negated {
                    sq::BinOper::NotLike
                } else {
                    sq::BinOper::Like
                },
                right,
            )
        }
        // D56: these three never use LIKE, so they need no escaping and are
        // case-sensitive on both dialects.
        Node::Contains {
            expr: inner,
            literal,
        } => {
            if literal.is_empty() {
                return Ok(sq::Expr::cust("(1 = 1)"));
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
                return Ok(sq::Expr::cust("(1 = 1)"));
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
                return Ok(sq::Expr::cust("(1 = 1)"));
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
                Func::Avg => sq::Func::avg(first()?),
                Func::Min => sq::Func::min(first()?),
                Func::Max => sq::Func::max(first()?),
                Func::Lower => sq::Func::lower(first()?),
                Func::Upper => sq::Func::upper(first()?),
                Func::Length => sq::Func::cust(Alias::new("length")).arg(first()?),
                Func::Abs => sq::Func::abs(first()?),
                Func::Coalesce => {
                    let head = first()?;
                    let mut all = vec![head];
                    all.extend(args);
                    sq::Func::coalesce(all)
                }
            };
            sq::Expr::FunctionCall(call)
        }
        Node::CountStar => sq::Expr::cust("COUNT(*)"),
        Node::Keyed(inner, _) => expr(inner, dialect)?,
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
    })
}

fn select_statement(ast: &SelectAst, dialect: Dialect) -> Result<sq::SelectStatement> {
    let mut st = sq::SelectStatement::new();
    if ast.columns.is_empty() {
        st.expr(sq::Expr::cust("1"));
    }
    for column in &ast.columns {
        match column {
            Node::Keyed(inner, n) => {
                st.expr_as(expr(inner, dialect)?, Alias::new(format!("__k{n}")));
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
        None => {
            st.from(Alias::new(ast.table));
        }
    }
    for join in &ast.joins {
        st.join(
            if join.left {
                sq::JoinType::LeftJoin
            } else {
                sq::JoinType::InnerJoin
            },
            Alias::new(join.table),
            sq::Condition::all().add(expr(&join.on, dialect)?),
        );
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
    Ok(st)
}

fn finish(built: (String, sq::Values), dialect: Dialect) -> Result<Statement> {
    let (sql, values) = built;
    let mut binds = Vec::with_capacity(values.0.len());
    for value in values.0 {
        binds.push(value_to_bind(value, dialect)?);
    }
    Ok(Statement { sql, binds })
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
    build!(st, dialect)
}

fn returning(columns: &[&'static str]) -> sq::ReturningClause {
    sq::Query::returning().columns(columns.iter().map(|c| Alias::new(*c)))
}

/// Render an `INSERT … RETURNING`.
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement> {
    let mut st = sq::InsertStatement::new();
    st.into_table(Alias::new(ast.table));
    if ast.columns.is_empty() {
        st.or_default_values();
    } else {
        st.columns(ast.columns.iter().map(|c| Alias::new(*c)));
        let mut values = Vec::with_capacity(ast.values.len());
        for bind in &ast.values {
            values.push(sq::Expr::Value(bind_to_value(bind)?));
        }
        st.values(values)
            .map_err(|e| Error::Configuration(format!("cannot build INSERT: {e}")))?;
    }
    if !ast.returning.is_empty() {
        st.returning(returning(&ast.returning));
    }
    build!(st, dialect)
}

/// Render an `UPDATE`.
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement> {
    let mut st = sq::UpdateStatement::new();
    st.table(Alias::new(ast.table));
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
    st.from_table(Alias::new(ast.table));
    if let Some(filter) = &ast.filter {
        st.and_where(expr(filter, dialect)?);
    }
    build!(st, dialect)
}
