//! Unit S2 (D120): helpers for the schema-reflection ports. Rails' `column_exists?`,
//! `index_exists?`, `foreign_key_exists?` and `column.type` as questions asked of
//! `db.schema()` (`loco_orm::reflect`).
#![allow(missing_docs)]

use loco_orm::reflect::{ColumnMatch, DbColumnType, ForeignKeyMatch, IndexMatch, Reflect};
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

/// `connection.column_exists?(table, name, **want)`.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn column_exists(db: &impl Executor, table: &str, name: &str, want: &Want) -> bool {
    use DbColumnType as T;
    let failed = |e| panic!("column_exists: {e}");
    let schema = db.schema();
    if want == &Want::default() {
        return schema
            .column_exists(table, name)
            .await
            .unwrap_or_else(failed);
    }
    let mut wanted = ColumnMatch::named(name);
    if let Some(limit) = want.limit {
        wanted = wanted.limit(limit);
    }
    if let Some(precision) = want.precision {
        wanted = wanted.precision(precision);
    }
    if let Some(scale) = want.scale {
        wanted = wanted.scale(scale);
    }
    if let Some(null) = want.null {
        wanted = wanted.null(null);
    }
    if let Some(default) = want.default {
        wanted = wanted.default(default);
    }
    // Rails has one `:integer`; the reader tells its widths apart.
    let types: &[T] = match want.ty {
        None => {
            return schema
                .has_column(table, &wanted)
                .await
                .unwrap_or_else(failed)
        }
        Some("integer") => &[T::Integer, T::BigInt, T::SmallInt],
        Some("string") => &[T::Varchar],
        Some("text") => &[T::LongText],
        Some("decimal") => &[T::Numeric],
        Some("boolean") => &[T::Boolean],
        Some("datetime") => &[T::Moment, T::MomentTz],
        Some(other) => panic!("column_exists: no type for :{other}"),
    };
    for ty in types {
        let wanted = wanted.clone().ty(*ty);
        if schema
            .has_column(table, &wanted)
            .await
            .unwrap_or_else(failed)
        {
            return true;
        }
    }
    false
}

/// `connection.index_exists?(table, columns, name:, unique:)`; an empty `columns` with a
/// name matches the index by name alone.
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
    let answer = match (name, unique) {
        (None, None) => schema.index_exists(table, columns).await,
        (Some(name), None) if columns.is_empty() => {
            schema.has_index(table, &IndexMatch::named(name)).await
        }
        _ => {
            let mut wanted = IndexMatch::on(columns);
            if let Some(name) = name {
                wanted = wanted.name(name);
            }
            if let Some(unique) = unique {
                wanted = wanted.unique(unique);
            }
            schema.has_index(table, &wanted).await
        }
    };
    answer.unwrap_or_else(|e| panic!("index_exists: {e}"))
}

/// What `foreign_key_exists?(from, to_table, column:, primary_key:, name:)` asks.
#[derive(Clone, Debug, Default)]
pub struct FkWant<'a> {
    pub to_table: Option<&'a str>,
    pub column: Option<&'a [&'a str]>,
    pub primary_key: Option<&'a [&'a str]>,
    pub name: Option<&'a str>,
}

/// `connection.foreign_key_exists?(table, ..)`.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn foreign_key_exists(db: &impl Executor, table: &str, want: &FkWant<'_>) -> bool {
    let schema = db.schema();
    let answer = match (want.to_table, want.column, want.primary_key, want.name) {
        (Some(to_table), None, None, None) => schema.foreign_key_exists(table, to_table).await,
        (None, Some([column]), None, None) => schema.foreign_key_exists_on(table, column).await,
        (None, None, None, Some(name)) => schema.foreign_key_name_exists(table, name).await,
        (Some(to_table), column, primary_key, name) => {
            let mut wanted = ForeignKeyMatch::to(to_table);
            if let Some(column) = column {
                wanted = wanted.column(column);
            }
            if let Some(primary_key) = primary_key {
                wanted = wanted.primary_key(primary_key);
            }
            if let Some(name) = name {
                wanted = wanted.name(name);
            }
            schema.has_foreign_key(table, &wanted).await
        }
        _ => panic!("foreign_key_exists: no call for {want:?}"),
    };
    answer.unwrap_or_else(|e| panic!("foreign_key_exists: {e}"))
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
