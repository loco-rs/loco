//! The schema check (SPEC §7.7): a model's columns against the live catalog.

use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};
use crate::exec::{Db, Executor};
use crate::model::{ColumnInfo, Model};
use crate::types::{Bind, LogicalType};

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

const PG_COLUMNS: &str = "SELECT c.column_name::text, c.data_type::text, \
     CASE WHEN c.is_nullable = 'YES' THEN 1 ELSE 0 END::bigint, \
     CASE WHEN c.column_default IS NOT NULL OR c.is_identity = 'YES' \
          OR c.is_generated = 'ALWAYS' THEN 1 ELSE 0 END::bigint, \
     CASE WHEN EXISTS (SELECT 1 FROM information_schema.table_constraints tc \
          JOIN information_schema.key_column_usage k \
            ON k.constraint_name = tc.constraint_name \
           AND k.constraint_schema = tc.constraint_schema \
           AND k.table_name = tc.table_name \
          WHERE tc.constraint_type = 'PRIMARY KEY' \
            AND tc.table_schema = c.table_schema \
            AND tc.table_name = c.table_name \
            AND k.column_name = c.column_name) THEN 1 ELSE 0 END::bigint \
     FROM information_schema.columns c \
     WHERE c.table_schema = current_schema() AND c.table_name = $1 \
     ORDER BY c.ordinal_position";

// A single-column `INTEGER PRIMARY KEY` is the rowid alias and never holds NULL, though
// `table_info` reports `notnull = 0` for it unless the DDL spells NOT NULL out (D1712).
const SQLITE_COLUMNS: &str = "WITH t AS (SELECT * FROM pragma_table_info(?)) \
     SELECT name, lower(type), \
     CASE WHEN \"notnull\" = 0 AND NOT (pk > 0 AND lower(type) = 'integer' \
          AND (SELECT count(*) FROM t WHERE pk > 0) = 1) THEN 1 ELSE 0 END, \
     CASE WHEN dflt_value IS NOT NULL THEN 1 ELSE 0 END, pk FROM t";

impl Db {
    /// Compare `M::COLUMNS` with the live table (§7.7). An empty list means the
    /// model and the table agree.
    pub async fn check_schema<M: Model>(&self) -> Result<Vec<Drift>> {
        let dialect = self.dialect();
        // SQLite has no arrays (SPEC §13): the model cannot be stored there at all.
        let arrays = M::COLUMNS
            .iter()
            .any(|column| matches!(column.logical, LogicalType::Array(_)));
        if arrays && dialect == Dialect::Sqlite {
            return Err(Error::Unsupported {
                feature: "array columns",
                dialect,
            });
        }
        let sql = match dialect {
            Dialect::Postgres => PG_COLUMNS,
            _ => SQLITE_COLUMNS,
        };
        let rows = self
            .__fetch(Statement {
                locked: false,
                local: false,
                reports: Vec::new(),
                skip_cache: false,
                asynchronous: false,
                internal: false,
                label: None,
                sql: sql.into(),
                binds: vec![Bind::Text(M::TABLE.to_owned())],
            })
            .await?;
        let mut live = Vec::with_capacity(rows.len());
        for row in rows {
            let pk = row.get_i64(4)?.unwrap_or(0) > 0;
            live.push(Live {
                name: row.get_string(0)?.unwrap_or_default(),
                ty: row.get_string(1)?.unwrap_or_default(),
                nullable: row.get_i64(2)?.unwrap_or(0) == 1,
                // An `INTEGER PRIMARY KEY` is the rowid: SQLite supplies it.
                has_default: row.get_i64(3)?.unwrap_or(0) == 1
                    || (dialect == Dialect::Sqlite && pk),
                primary_key: pk,
            });
        }
        // Loco fills the timestamp columns itself; they need no database default.
        let managed: Vec<Option<&str>> = M::CREATED_AT
            .iter()
            .chain(M::UPDATED_AT)
            .map(|c| Some(*c))
            .collect();
        Ok(compare(M::TABLE, M::COLUMNS, &managed, &live, dialect))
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
        out.push(drift(
            table,
            column.name,
            DriftKind::TypeMismatch,
            format!(
                "the model has {:?}, the column is `{}`",
                column.logical, found.ty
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
    let ty = ty.to_ascii_lowercase();
    if dialect == Dialect::Postgres {
        return pg_type_fits(logical, &ty);
    }
    sqlite_type_fits(logical, &ty)
}

/// Whether a lowercased Postgres `data_type` holds the logical type.
fn pg_type_fits(logical: LogicalType, ty: &str) -> bool {
    if let Some(fits) = pg_scalar_fits(logical, ty) {
        return fits;
    }
    match logical {
        LogicalType::Text => {
            matches!(
                ty,
                "text" | "character varying" | "character" | "user-defined"
            )
        }
        LogicalType::Bytes => ty == "bytea",
        // A `DateTime<Utc>` field reads both (a plain `timestamp` as UTC, D1861).
        LogicalType::Timestamp => {
            matches!(
                ty,
                "timestamp with time zone" | "timestamp without time zone"
            )
        }
        LogicalType::NaiveDateTime => ty == "timestamp without time zone",
        LogicalType::Date => ty == "date",
        LogicalType::Time => ty == "time without time zone",
        LogicalType::Uuid => ty == "uuid",
        LogicalType::Json => matches!(ty, "json" | "jsonb"),
        LogicalType::Enum(_) => ty == "user-defined",
        LogicalType::Array(_) => ty == "array",
        LogicalType::Pg(kind) => kind.reflects(ty),
        _ => false,
    }
}

/// The Postgres fit of the boolean and numeric types; `None` for every other type.
fn pg_scalar_fits(logical: LogicalType, ty: &str) -> Option<bool> {
    Some(match logical {
        LogicalType::Bool => ty == "boolean",
        LogicalType::SmallInt => ty == "smallint",
        LogicalType::Integer => ty == "integer",
        // The driver widens smaller integers into i64.
        LogicalType::BigInt => matches!(ty, "bigint" | "integer" | "smallint"),
        LogicalType::Real => ty == "real",
        LogicalType::Double => ty == "double precision",
        LogicalType::Decimal => ty == "numeric",
        _ => return None,
    })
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
