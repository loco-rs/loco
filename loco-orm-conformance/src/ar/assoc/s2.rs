//! Unit S2 (D120): helpers for the schema-reflection ports. Rails' `column_exists?`,
//! `index_exists?`, `foreign_key_exists?` and `column.type` as questions asked of
//! `db.schema()` (`loco_orm::reflect`).
#![allow(missing_docs)]

use loco_orm::reflect::{DbColumnType, Reflect};
use loco_orm::Executor;

/// Rails' `column.type` symbol for a reflected column type.
#[must_use]
#[allow(
    clippy::match_same_arms,
    reason = "the arms mirror separate Rails cases and are kept apart on purpose"
)]
pub const fn rails_type(ty: DbColumnType) -> &'static str {
    match ty {
        DbColumnType::SmallInt | DbColumnType::Integer => "integer",
        DbColumnType::BigInt => "integer",
        DbColumnType::Real | DbColumnType::Double => "float",
        DbColumnType::Numeric => "decimal",
        DbColumnType::Varchar => "string",
        DbColumnType::LongText => "text",
        DbColumnType::Boolean => "boolean",
        DbColumnType::Day => "date",
        DbColumnType::TimeOfDay => "time",
        DbColumnType::Moment | DbColumnType::MomentTz => "datetime",
        DbColumnType::Blob => "binary",
        DbColumnType::Guid => "uuid",
        DbColumnType::JsonPlain => "json",
        DbColumnType::JsonBinary => "jsonb",
        DbColumnType::Other => "other",
    }
}

/// The options of `column_exists?(table, name, type, **options)`: each one that is set
/// must equal the column's value (`Some(None)` is Rails' `limit: nil`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub ty: Option<&'static str>,
    pub limit: Option<Option<u32>>,
    pub precision: Option<Option<u32>>,
    pub scale: Option<Option<u32>>,
    pub null: Option<bool>,
    pub default: Option<Option<&'static str>>,
}

/// `connection.column_exists?(table, name, **want)`: the ORM's own predicate for the options given.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn column_exists(db: &impl Executor, table: &str, name: &str, want: &Want) -> bool {
    let schema = db.schema();
    if *want == Want::default() {
        schema.column_exists(table, name).await
    } else {
        schema
            .column_exists_with(table, name, |c| {
                want.ty.is_none_or(|t| rails_type(c.ty) == t)
                    && want.limit.is_none_or(|l| c.limit == l)
                    && want.precision.is_none_or(|p| c.precision == p)
                    && want.scale.is_none_or(|s| c.scale == s)
                    && want.null.is_none_or(|n| c.null == n)
                    && want.default.is_none_or(|d| c.default_text() == d)
            })
            .await
    }
    .unwrap_or_else(|e| panic!("column_exists: {e}"))
}

/// `connection.index_exists?(table, columns, name:, unique:)`: the ORM's own predicates, `index_exists` without
/// options and `index_exists_with` with them.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn index_exists(
    db: &impl Executor,
    table: &str,
    columns: &[&str],
    name: Option<&str>,
    unique: Option<bool>,
) -> bool {
    let schema = db.schema();
    if name.is_none() && unique.is_none() {
        schema.index_exists(table, columns).await
    } else {
        schema
            .index_exists_with(table, columns, |i| {
                name.is_none_or(|n| i.name == n) && unique.is_none_or(|u| i.unique == u)
            })
            .await
    }
    .unwrap_or_else(|e| panic!("index_exists: {e}"))
}

/// What `foreign_key_exists?(from, to_table, column:, primary_key:, name:)` asks.
#[derive(Clone, Debug, Default)]
pub struct FkWant<'a> {
    pub to_table: Option<&'a str>,
    pub column: Option<&'a [&'a str]>,
    pub primary_key: Option<&'a [&'a str]>,
    pub name: Option<&'a str>,
}

/// `connection.foreign_key_exists?(table, ..)`: the ORM's own predicate for the options given.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn foreign_key_exists(db: &impl Executor, table: &str, want: &FkWant<'_>) -> bool {
    let schema = db.schema();
    match *want {
        FkWant {
            to_table: Some(to),
            column: None,
            primary_key: None,
            name: None,
        } => schema.foreign_key_exists(table, to).await,
        FkWant {
            to_table: None,
            column: Some(&[column]),
            primary_key: None,
            name: None,
        } => schema.foreign_key_exists_on(table, column).await,
        FkWant {
            to_table: None,
            column: None,
            primary_key: None,
            name: Some(name),
        } => schema.foreign_key_name_exists(table, name).await,
        _ => {
            schema
                .foreign_key_exists_with(table, |k| {
                    want.to_table.is_none_or(|t| k.to_table == t)
                        && want.column.is_none_or(|c| k.columns == c)
                        && want.primary_key.is_none_or(|c| k.primary_keys == c)
                        && want.name.is_none_or(|n| k.name.as_deref() == Some(n))
                })
                .await
        }
    }
    .unwrap_or_else(|e| panic!("foreign_key_exists: {e}"))
}

/// Rails' `Model.content_columns`: the columns that are not keys, the inheritance column or
/// counters.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn content_columns(db: &impl Executor, table: &str) -> Vec<String> {
    let schema = db.schema();
    let key = schema
        .primary_key(table)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"));
    schema
        .columns(table)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .into_iter()
        .map(|c| c.name)
        .filter(|n| {
            !key.contains(n) && n != "type" && !n.ends_with("_id") && !n.ends_with("_count")
        })
        .collect()
}

/// `Toy` with Rails' managed timestamps (`timestamp_attributes_for_*_in_model`).
#[loco_orm::model(table_name = "toys")]
pub struct StampedToy {
    #[primary_key]
    pub toy_id: i64,
    pub name: Option<String>,
    pub pet_id: Option<i32>,
    pub integer: Option<i32>,
    #[timestamp(created)]
    pub created_at: loco_orm::NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: loco_orm::NaiveDateTime,
}
crate::ser_model!(StampedToy);
