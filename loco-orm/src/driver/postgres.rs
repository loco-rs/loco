//! PostgreSQL through sqlx.

use std::str::FromStr;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgRow};
use sqlx::Row as _;

use super::{translate, PoolConfig, Row, RowInner};
use crate::ast::Statement;
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::types::{
    Bind, Date, Decimal, Element, LogicalType, NaiveDateTime, Time, Timestamp, Uuid,
};

pub(super) async fn connect(config: &PoolConfig) -> Result<sqlx::PgPool> {
    let options = PgConnectOptions::from_str(&config.url)
        .map_err(|e| Error::Configuration(e.to_string()))?
        .statement_cache_capacity(config.statement_cache_capacity)
        .options([("TimeZone", "UTC"), ("standard_conforming_strings", "on")]);
    PgPoolOptions::new()
        .acquire_timeout(config.acquire_timeout)
        .test_before_acquire(config.test_before_acquire)
        .max_connections(config.max_connections)
        .min_connections(config.min_connections)
        .idle_timeout(config.idle_timeout)
        .max_lifetime(config.max_lifetime)
        .connect_with(options)
        .await
        .map_err(|e| translate(e, Dialect::Postgres))
}

type Query =
    sqlx::query::Query<'static, sqlx::Postgres, <sqlx::Postgres as sqlx::Database>::Arguments>;

fn prepare(statement: Statement) -> Result<Query> {
    let mut query: Query = sqlx::query(sqlx::AssertSqlSafe(statement.sql));
    for bind in statement.binds {
        query = match bind {
            Bind::Null(kind) => match kind {
                LogicalType::Bool => query.bind(None::<bool>),
                LogicalType::SmallInt => query.bind(None::<i16>),
                LogicalType::Integer => query.bind(None::<i32>),
                LogicalType::BigInt => query.bind(None::<i64>),
                LogicalType::Real => query.bind(None::<f32>),
                LogicalType::Double => query.bind(None::<f64>),
                LogicalType::Decimal => query.bind(None::<Decimal>),
                LogicalType::Text => query.bind(None::<String>),
                LogicalType::Bytes => query.bind(None::<Vec<u8>>),
                LogicalType::Timestamp => query.bind(None::<Timestamp>),
                LogicalType::NaiveDateTime => query.bind(None::<NaiveDateTime>),
                LogicalType::Date => query.bind(None::<Date>),
                LogicalType::Time => query.bind(None::<Time>),
                LogicalType::Uuid => query.bind(None::<Uuid>),
                LogicalType::Json => query.bind(None::<serde_json::Value>),
                LogicalType::Array(element) => match element {
                    Element::Bool => query.bind(None::<Vec<bool>>),
                    Element::SmallInt => query.bind(None::<Vec<i16>>),
                    Element::Integer => query.bind(None::<Vec<i32>>),
                    Element::BigInt => query.bind(None::<Vec<i64>>),
                    Element::Double => query.bind(None::<Vec<f64>>),
                    Element::Text => query.bind(None::<Vec<String>>),
                    Element::Uuid => query.bind(None::<Vec<Uuid>>),
                },
            },
            Bind::Bool(v) => query.bind(v),
            Bind::I16(v) => query.bind(v),
            Bind::I32(v) => query.bind(v),
            Bind::I64(v) => query.bind(v),
            Bind::F32(v) => query.bind(v),
            Bind::F64(v) => query.bind(v),
            Bind::Text(v) => query.bind(v),
            Bind::Bytes(v) => query.bind(v),
            Bind::Timestamp(v) => query.bind(v),
            Bind::NaiveDateTime(v) => query.bind(v),
            Bind::Date(v) => query.bind(v),
            Bind::Time(v) => query.bind(v),
            Bind::Uuid(v) => query.bind(v),
            Bind::Decimal(v) => query.bind(v),
            Bind::Json(v) => query.bind(v),
            Bind::Array(element, items) => {
                // The elements as one typed vector, which the driver sends as an array.
                macro_rules! typed {
                    ($variant:ident, $t:ty) => {{
                        let mut out: Vec<$t> = Vec::with_capacity(items.len());
                        for item in items {
                            match item {
                                Bind::$variant(v) => out.push(v),
                                other => {
                                    return Err(Error::Configuration(format!(
                                        "array element {other:?} is not of the array's element type"
                                    )))
                                }
                            }
                        }
                        query.bind(out)
                    }};
                }
                match element {
                    Element::Bool => typed!(Bool, bool),
                    Element::SmallInt => typed!(I16, i16),
                    Element::Integer => typed!(I32, i32),
                    Element::BigInt => typed!(I64, i64),
                    Element::Double => typed!(F64, f64),
                    Element::Text => typed!(Text, String),
                    Element::Uuid => typed!(Uuid, Uuid),
                }
            }
            Bind::Unencodable(message) => return Err(Error::Configuration(message)),
        };
    }
    Ok(query)
}

pub(super) async fn fetch<'c, X>(executor: X, statement: Statement) -> Result<Vec<Row>>
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    let query = prepare(statement)?;
    let rows = query
        .fetch_all(executor)
        .await
        .map_err(|e| translate(e, Dialect::Postgres))?;
    Ok(rows
        .into_iter()
        .map(|row| Row::new(RowInner::Postgres(row)))
        .collect())
}

/// Somewhere a `COPY … FROM STDIN` can run: the pool, or one connection.
pub(super) trait CopyTarget {
    async fn copy_in(self, command: &str, data: Vec<u8>) -> sqlx::Result<u64>;
}

impl CopyTarget for &sqlx::PgPool {
    async fn copy_in(self, command: &str, data: Vec<u8>) -> sqlx::Result<u64> {
        use sqlx::postgres::PgPoolCopyExt as _;
        let mut copy = self.copy_in_raw(command).await?;
        copy.send(data).await?;
        copy.finish().await
    }
}

impl CopyTarget for &mut sqlx::PgConnection {
    async fn copy_in(self, command: &str, data: Vec<u8>) -> sqlx::Result<u64> {
        let mut copy = self.copy_in_raw(command).await?;
        copy.send(data).await?;
        copy.finish().await
    }
}

/// Run a statement. A plain multi-row `INSERT` of at least `copy_at` rows goes through
/// `COPY` instead (see `copy.rs`); the row count it answers is the same.
pub(super) async fn execute<'c, X>(
    executor: X,
    statement: Statement,
    copy_at: Option<usize>,
) -> Result<u64>
where
    X: sqlx::Executor<'c, Database = sqlx::Postgres> + CopyTarget,
{
    if let Some(threshold) = copy_at {
        if let Some(plan) = super::copy::plan(&statement.sql, &statement.binds, threshold) {
            if let Some(data) = super::copy::encode(&statement.binds, plan.width) {
                let copied = executor
                    .copy_in(&plan.command, data)
                    .await
                    .map_err(|e| translate(e, Dialect::Postgres))?;
                debug_assert_eq!(copied, plan.rows as u64);
                return Ok(copied);
            }
        }
    }
    let query = prepare(statement)?;
    let done = query
        .execute(executor)
        .await
        .map_err(|e| translate(e, Dialect::Postgres))?;
    Ok(done.rows_affected())
}

fn fail(index: usize, error: impl std::fmt::Display) -> Error {
    Error::decode(index, error.to_string())
}

macro_rules! exact {
    ($($name:ident -> $t:ty;)+) => {
        $(
            pub(super) fn $name(row: &PgRow, index: usize) -> Result<Option<$t>> {
                row.try_get::<Option<$t>, _>(index).map_err(|e| fail(index, e))
            }
        )+
    };
}

exact! {
    get_bool -> bool;
    get_i16 -> i16;
    get_f32 -> f32;
    get_f64 -> f64;
    get_string -> String;
    get_bytes -> Vec<u8>;
    get_timestamp -> Timestamp;
    get_naive_datetime -> NaiveDateTime;
    get_date -> Date;
    get_time -> Time;
    get_uuid -> Uuid;
    get_decimal -> Decimal;
    get_json -> serde_json::Value;
    get_array_bool -> Vec<bool>;
    get_array_i16 -> Vec<i16>;
    get_array_i32 -> Vec<i32>;
    get_array_i64 -> Vec<i64>;
    get_array_f64 -> Vec<f64>;
    get_array_string -> Vec<String>;
    get_array_uuid -> Vec<Uuid>;
}

/// `integer`, or `smallint` widened.
pub(super) fn get_i32(row: &PgRow, index: usize) -> Result<Option<i32>> {
    match row.try_get::<Option<i32>, _>(index) {
        Ok(value) => Ok(value),
        Err(first) => match row.try_get::<Option<i16>, _>(index) {
            Ok(value) => Ok(value.map(i32::from)),
            Err(_) => Err(fail(index, first)),
        },
    }
}

/// `bigint`, or a narrower integer widened.
pub(super) fn get_i64(row: &PgRow, index: usize) -> Result<Option<i64>> {
    match row.try_get::<Option<i64>, _>(index) {
        Ok(value) => Ok(value),
        Err(first) => match get_i32(row, index) {
            Ok(value) => Ok(value.map(i64::from)),
            Err(_) => Err(fail(index, first)),
        },
    }
}
