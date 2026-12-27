//! The schema check: a model's columns against the live catalog.

use loco_orm_macros::boxed;

use crate::error::{Dialect, Error, Result};
use crate::exec::Db;
use crate::model::{ColumnInfo, Model};
use crate::pg_value::PgKind;
use crate::types::{Element, LogicalType};

use super::reflect::{DbColumn, Reflect};

/// One difference between a model and its table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drift {
    /// The model's table name (`Model::TABLE`).
    pub table: String,
    /// The column that differs; `None` when the drift is about the whole table (`MissingTable`).
    pub column: Option<String>,
    /// What kind of difference this is.
    pub kind: DriftKind,
    /// A human-readable explanation, e.g. table `posts` does not exist.
    pub detail: String,
}

/// What differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DriftKind {
    /// The table does not exist.
    MissingTable,
    /// The model has a column the table lacks.
    MissingColumn,
    /// The table has a column the model lacks. Harmless when it is nullable or has a
    /// default (Loco never selects `*`).
    ExtraColumn,
    /// The column's type does not decode into the field's type.
    TypeMismatch,
    /// `Option<T>` against NOT NULL, or `T` against a nullable column.
    NullabilityMismatch,
    /// The primary key differs.
    KeyMismatch,
    /// The model expects a database default the column does not have.
    DefaultMismatch,
}

#[derive(Debug)]
struct Live {
    name: String,
    ty: String,
    nullable: bool,
    has_default: bool,
    primary_key: bool,
}

impl Db {
    /// Compare `M::COLUMNS` with the live table. An empty list means the
    /// model and the table agree.
    pub async fn check_schema<M: Model>(&self) -> Result<Vec<Drift>> {
        self.check_table(M::TABLE, M::COLUMNS, M::CREATED_AT, M::UPDATED_AT)
            .await
    }

    /// [`check_schema`](Self::check_schema) of a model as plain data: a single copy serves them all.
    #[doc(hidden)]
    #[boxed]
    pub async fn check_table(
        &self,
        table: &'static str,
        declared: &'static [crate::model::ColumnInfo],
        created_at: &'static [&'static str],
        updated_at: &'static [&'static str],
    ) -> Result<Vec<Drift>> {
        let dialect = self.dialect();
        // SQLite has no arrays: the model cannot be stored there at all.
        let arrays = declared
            .iter()
            .any(|column| matches!(column.logical, LogicalType::Array(_)));
        if arrays && dialect == Dialect::Sqlite {
            return Err(Error::Unsupported {
                feature: "array columns",
                dialect,
            });
        }
        let columns = self.schema().columns_if_exists(table).await?;
        let live = live_columns(&columns, dialect);
        // Loco fills the timestamp columns itself; they need no database default.
        let managed: Vec<Option<&str>> = created_at
            .iter()
            .chain(updated_at)
            .map(|c| Some(*c))
            .collect();
        Ok(compare(table, declared, &managed, &live, dialect))
    }
}

/// The reflected columns as the comparison reads them.
fn live_columns(columns: &[DbColumn], dialect: Dialect) -> Vec<Live> {
    let keys = columns.iter().filter(|c| c.primary_key).count();
    columns
        .iter()
        .map(|c| {
            let rowid = dialect == Dialect::Sqlite && c.primary_key;
            Live {
                name: c.name.clone(),
                ty: data_type(c, dialect),
                // A single-column `INTEGER PRIMARY KEY` is the rowid alias and never holds NULL, though
                // `table_info` reports `notnull = 0` for it unless the DDL spells NOT NULL out.
                nullable: c.null
                    && !(rowid && keys == 1 && c.sql_type.eq_ignore_ascii_case("integer")),
                // An `INTEGER PRIMARY KEY` is the rowid: SQLite supplies it.
                has_default: c.default_sql.is_some()
                    || c.identity
                    || c.generated.is_some()
                    || rowid,
                primary_key: c.primary_key,
            }
        })
        .collect()
}

/// The type of the column: the lowercased declared type on SQLite, the name PostgreSQL gives it without a length and
/// with `[]` for an array. A domain is its base type, as the server reads and writes it.
fn data_type(c: &DbColumn, dialect: Dialect) -> String {
    if dialect == Dialect::Sqlite {
        return c.sql_type.to_ascii_lowercase();
    }
    let ty = c.domain_base.as_deref().unwrap_or(&c.sql_type);
    match (ty.split_once('('), ty.split_once(')')) {
        (Some((head, _)), Some((_, tail))) => format!("{head}{tail}"),
        _ => ty.to_owned(),
    }
}

fn drift(table: &str, column: &str, kind: DriftKind, detail: String) -> Drift {
    Drift {
        table: table.to_owned(),
        column: Some(column.to_owned()),
        kind,
        detail,
    }
}

fn compare(
    table: &str,
    columns: &[ColumnInfo],
    managed: &[Option<&str>],
    live: &[Live],
    dialect: Dialect,
) -> Vec<Drift> {
    if live.is_empty() {
        return vec![Drift {
            table: table.to_owned(),
            column: None,
            kind: DriftKind::MissingTable,
            detail: format!("table `{table}` does not exist"),
        }];
    }
    let mut out = Vec::new();
    for column in columns {
        let Some(found) = live.iter().find(|l| l.name == column.name) else {
            out.push(drift(
                table,
                column.name,
                DriftKind::MissingColumn,
                format!("column `{}` does not exist", column.name),
            ));
            continue;
        };
        compare_column(&mut out, table, column, found, managed, dialect);
    }
    extra_columns(&mut out, table, columns, live);
    out
}

/// Pushes the type, nullability, key and default drifts of one model column found in the table.
fn compare_column(
    out: &mut Vec<Drift>,
    table: &str,
    column: &ColumnInfo,
    found: &Live,
    managed: &[Option<&str>],
    dialect: Dialect,
) {
    if !type_fits(column.logical, &found.ty, dialect) {
        let field = match column.logical {
            LogicalType::Pg(kind) => kind.cast().into(),
            other => other.name(),
        };
        out.push(drift(
            table,
            column.name,
            DriftKind::TypeMismatch,
            format!(
                "the model's field is of the type `{field}`, the column of the type `{}`",
                found.ty
            ),
        ));
    }
    if column.nullable != found.nullable {
        out.push(drift(
            table,
            column.name,
            DriftKind::NullabilityMismatch,
            if column.nullable {
                "the model accepts None, the column is NOT NULL".to_owned()
            } else {
                "the column accepts NULL, the model's field is not an Option".to_owned()
            },
        ));
    }
    if column.primary_key != found.primary_key {
        out.push(drift(
            table,
            column.name,
            DriftKind::KeyMismatch,
            if column.primary_key {
                "the model's key column is not in the table's primary key".to_owned()
            } else {
                "the column is in the table's primary key, the model's key is not".to_owned()
            },
        ));
    }
    if column.has_default && !found.has_default && !managed.contains(&Some(column.name)) {
        out.push(drift(
            table,
            column.name,
            DriftKind::DefaultMismatch,
            "the model expects a database default; the column has none".to_owned(),
        ));
    }
}

/// Pushes an `ExtraColumn` drift for every live column the model does not declare.
fn extra_columns(out: &mut Vec<Drift>, table: &str, columns: &[ColumnInfo], live: &[Live]) {
    for extra in live {
        if columns.iter().any(|c| c.name == extra.name) {
            continue;
        }
        let harmless = extra.nullable || extra.has_default;
        out.push(drift(
            table,
            &extra.name,
            DriftKind::ExtraColumn,
            if harmless {
                format!("column `{}` is not in the model (harmless)", extra.name)
            } else {
                format!(
                    "column `{}` is not in the model and is NOT NULL without a default: \
                     inserts will fail",
                    extra.name
                )
            },
        ));
    }
}

fn type_fits(logical: LogicalType, ty: &str, dialect: Dialect) -> bool {
    if dialect == Dialect::Postgres {
        return pg_type_fits(logical, ty);
    }
    sqlite_type_fits(logical, ty)
}

/// Whether a value of the logical type is written to a PostgreSQL column of the type and read back.
fn pg_type_fits(logical: LogicalType, ty: &str) -> bool {
    match logical {
        LogicalType::Array(element) => ty
            .strip_suffix("[]")
            .is_some_and(|ty| pg_element_fits(element, ty)),
        LogicalType::Pg(kind) => pg_kind_fits(kind, ty),
        LogicalType::Bool => ty == "boolean",
        LogicalType::SmallInt => ty == "smallint",
        // The driver widens a smaller integer.
        LogicalType::Integer => matches!(ty, "integer" | "smallint"),
        LogicalType::BigInt => matches!(ty, "bigint" | "integer" | "smallint"),
        LogicalType::Real => matches!(ty, "real" | "double precision"),
        LogicalType::Double => ty == "double precision",
        LogicalType::Decimal => ty == "numeric",
        LogicalType::Text => is_text(ty),
        LogicalType::Bytes => ty == "bytea",
        // A `DateTime<Utc>` field reads both (a plain `timestamp` as UTC).
        LogicalType::Timestamp => is_timestamp(ty),
        LogicalType::NaiveDateTime => ty == "timestamp without time zone",
        LogicalType::Date => ty == "date",
        LogicalType::Time => ty == "time without time zone",
        LogicalType::Uuid => ty == "uuid",
        LogicalType::Json => matches!(ty, "json" | "jsonb") || is_text(ty),
        // The blanks of a `character` column are not in the names of the variants.
        LogicalType::Enum(name) => (is_text(ty) && ty != "character") || same_type(ty, name),
    }
}

/// [`pg_type_fits`] of the elements of an array.
fn pg_element_fits(element: Element, ty: &str) -> bool {
    let logical = match element {
        Element::Bool => LogicalType::Bool,
        Element::SmallInt => LogicalType::SmallInt,
        Element::Integer => LogicalType::Integer,
        Element::BigInt => LogicalType::BigInt,
        Element::Real => LogicalType::Real,
        Element::Double => LogicalType::Double,
        Element::Date => LogicalType::Date,
        Element::Time => LogicalType::Time,
        Element::Bytes => LogicalType::Bytes,
        Element::Text => LogicalType::Text,
        Element::Uuid => LogicalType::Uuid,
        Element::NaiveDateTime => LogicalType::NaiveDateTime,
        Element::Timestamp => LogicalType::Timestamp,
        Element::Decimal => LogicalType::Decimal,
        Element::Json => return matches!(ty, "json" | "jsonb"),
        Element::Enum(name, _) => LogicalType::Enum(name),
    };
    pg_type_fits(logical, ty)
}

/// [`pg_type_fits`] of the types only PostgreSQL has.
fn pg_kind_fits(kind: PgKind, ty: &str) -> bool {
    match kind {
        PgKind::Array(kind) => ty
            .strip_suffix("[]")
            .is_some_and(|ty| pg_kind_fits(*kind, ty)),
        PgKind::HstoreArray => pg_kind_fits(PgKind::Array(&PgKind::Hstore), ty),
        PgKind::Date => ty == "date",
        PgKind::Timestamp | PgKind::Timestamptz => is_timestamp(ty),
        PgKind::Bits => matches!(ty, "bit" | "bit varying"),
        PgKind::Oid => matches!(ty, "oid" | "integer"),
        PgKind::Inet | PgKind::Cidr => matches!(ty, "inet" | "cidr"),
        PgKind::Citext | PgKind::Xml => ty == kind.cast() || is_text(ty),
        PgKind::Hstore | PgKind::Ltree => is_extension_type(ty, kind.cast()),
        PgKind::Composite(name) | PgKind::CustomMultirange(name) | PgKind::CustomRange(name) => {
            same_type(ty, name)
        }
        _ => ty == kind.cast(),
    }
}

fn is_timestamp(ty: &str) -> bool {
    matches!(
        ty,
        "timestamp with time zone" | "timestamp without time zone"
    )
}

fn is_text(ty: &str) -> bool {
    matches!(ty, "text" | "character varying" | "character" | "name")
        || is_extension_type(ty, "citext")
}

/// Whether `ty` is the type `name`, whatever schema its extension is in.
fn is_extension_type(ty: &str, name: &str) -> bool {
    ty.rsplit('.').next() == Some(name)
}

/// Whether PostgreSQL's `ty` is the user's type `name`. One of them may have a schema that the other leaves out.
fn same_type(ty: &str, name: &str) -> bool {
    let ty = match ty.strip_suffix('"') {
        Some(quoted) => {
            let start = quoted.rfind(".\"").map_or(1, |at| at + 2);
            quoted[start..].replace("\"\"", "\"")
        }
        None => ty.rsplit('.').next().unwrap_or(ty).to_owned(),
    };
    name.rsplit('.').next() == Some(ty.as_str())
}

/// Whether a lowercased SQLite declared type is of the logical type's affinity family.
fn sqlite_type_fits(logical: LogicalType, ty: &str) -> bool {
    let has = |words: &[&str]| words.iter().any(|w| ty.contains(w));
    // SQLite stores by affinity; the declared type is checked by family.
    match logical {
        LogicalType::Bool | LogicalType::SmallInt | LogicalType::Integer | LogicalType::BigInt => {
            has(&["int", "bool"])
        }
        LogicalType::Real | LogicalType::Double => has(&["real", "floa", "doub"]),
        LogicalType::Decimal => has(&["dec", "num", "real", "doub"]),
        LogicalType::Text | LogicalType::Enum(_) => has(&["char", "text", "clob"]),
        LogicalType::Bytes => ty.is_empty() || has(&["blob"]),
        LogicalType::Timestamp | LogicalType::NaiveDateTime => has(&["date", "time", "text"]),
        LogicalType::Date => has(&["date", "text"]),
        LogicalType::Time => has(&["time", "text"]),
        LogicalType::Uuid => has(&["uuid", "char", "text", "blob"]),
        LogicalType::Json => has(&["json", "text"]),
        LogicalType::Array(_) | LogicalType::Pg(_) => false,
    }
}
