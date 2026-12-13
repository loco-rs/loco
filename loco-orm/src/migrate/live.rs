//! A SQLite table no migration created (SPEC §10.6): read from the live database so a
//! rebuild has something to rebuild from. Rails does the same, `copy_table` takes the
//! table's columns, indexes and keys from `PRAGMA table_xinfo`, `index_list` and
//! `foreign_key_list`, and its checks from the `sqlite_master` text.
//!
//! The migrations' own catalog is built offline; this runs only when a migration is
//! applied, never for `Migrator::plan`.

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DefaultDef, FkAction, ForeignKeyDef, IndexDef,
    Precision, TableDef,
};
use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};
use crate::exec::Executor;
use crate::render::ddl::{short_name, type_sql};
use crate::types::Bind;

use super::catalog::index_name;
use super::reflect::{DbAction, DbColumn, DbColumnType, DbDefault, DbForeignKey, DbIndex, DbTable};

/// What the live database says about a rebuilt table.
pub(super) struct Live {
    pub def: TableDef,
    pub indexes: Vec<IndexDef>,
    /// Views that read the table, with their `SELECT`.
    pub views: Vec<(String, String)>,
    /// `CREATE TRIGGER` statements on the table, as `sqlite_master` has them.
    pub triggers: Vec<String>,
}

fn unsupported(feature: &'static str) -> Error {
    Error::Unsupported {
        feature,
        dialect: Dialect::Sqlite,
    }
}

pub(super) fn text_stmt(sql: &str, binds: Vec<Bind>) -> Statement {
    Statement {
        locked: false,
        local: false,
        reports: Vec::new(),
        skip_cache: true,
        asynchronous: false,
        internal: true,
        label: None,
        sql: sql.to_owned().into(),
        binds,
    }
}

/// `table` as the live database has it; `None` when there is no such table.
pub(super) async fn read<E: Executor>(exec: &E, table: &str) -> Result<Option<Live>> {
    read_with(exec, table, false).await
}

/// [`read`] for a copy (`copy_table`): a generated column is kept with its expression.
pub(super) async fn read_for_copy<E: Executor>(exec: &E, table: &str) -> Result<Option<Live>> {
    read_with(exec, table, true).await
}

async fn read_with<E: Executor>(exec: &E, table: &str, generated: bool) -> Result<Option<Live>> {
    let Some(db) = crate::migrate::reflect::SchemaReader::internal(exec)
        .table(table)
        .await?
    else {
        return Ok(None);
    };
    let sql = exec
        .__fetch(text_stmt(
            "SELECT sql FROM (SELECT type, name, sql FROM sqlite_master \
             UNION ALL SELECT type, name, sql FROM sqlite_temp_master) \
             WHERE type = 'table' AND name = ?1",
            vec![Bind::Text(table.to_owned())],
        ))
        .await?
        .first()
        .map(|r| r.get_string(0))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    // A UNIQUE constraint is an automatic index `indexes()` leaves out.
    let automatic = crate::migrate::reflect::SchemaReader::internal(exec)
        .conflict_indexes(table)
        .await?
        .into_iter()
        .filter(|i| i.name.starts_with("sqlite_autoindex"))
        .collect::<Vec<_>>();
    let def = table_def(&db, &sql, &automatic, generated)?;
    let mut indexes: Vec<IndexDef> = db
        .indexes
        .iter()
        .map(|i| index_def(table, i, false))
        .collect::<Result<_>>()?;
    for u in &automatic {
        if u.columns.len() > 1 {
            // Several columns: it has no column to carry `UNIQUE`; a unique index
            // keeps the rule.
            indexes.push(index_def(table, u, true)?);
        }
    }
    let views = views_reading(exec, table).await?;
    // SQLite drops a table's triggers with it: the rebuild replays them (the 12-step ALTER).
    let triggers = exec
        .__fetch(text_stmt(
            "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND tbl_name = ?1 \
             AND sql IS NOT NULL ORDER BY rowid",
            vec![Bind::Text(table.to_owned())],
        ))
        .await?
        .iter()
        .filter_map(|r| r.get_string(0).transpose())
        .collect::<Result<Vec<_>>>()?;
    Ok(Some(Live {
        def,
        indexes,
        views,
        triggers,
    }))
}

/// The views that read `table`, with their `SELECT`.
async fn views_reading<E: Executor>(exec: &E, table: &str) -> Result<Vec<(String, String)>> {
    let mut views = Vec::new();
    for row in exec
        .__fetch(text_stmt(
            "SELECT name, sql FROM sqlite_master WHERE type = 'view'",
            Vec::new(),
        ))
        .await?
    {
        let (Some(name), Some(create)) = (row.get_string(0)?, row.get_string(1)?) else {
            continue;
        };
        let upper = create.to_ascii_uppercase();
        let Some(at) = upper.find(" AS ") else {
            continue;
        };
        let select = create[at + 4..].trim().to_owned();
        if select.contains(table) {
            views.push((name, select));
        }
    }
    Ok(views)
}

fn index_def(table: &str, i: &DbIndex, force_unique: bool) -> Result<IndexDef> {
    if !i.columns.is_empty() && !i.expressions.is_empty() {
        return Err(unsupported(
            "rebuilding a SQLite table with an index on columns and expressions",
        ));
    }
    let name = if i.name.starts_with("sqlite_autoindex") {
        index_name(table, &i.columns, None)
    } else {
        i.name.clone()
    };
    Ok(IndexDef {
        name,
        table: table.to_owned(),
        columns: i.columns.clone(),
        expression: (!i.expressions.is_empty()).then(|| i.expressions.join(", ")),
        unique: i.unique || force_unique,
        where_: i.where_clause.clone(),
        nulls_not_distinct: false,
        concurrently: false,
        using: None,
        include: Vec::new(),
        desc: i.desc.clone(),
        order_text: Vec::new(),
        order_all: None,
        lengths: Vec::new(),
        opclass: Vec::new(),
        comment: None,
        if_exists: false,
        undo: false,
    })
}

fn table_def(db: &DbTable, sql: &str, automatic: &[DbIndex], generated: bool) -> Result<TableDef> {
    let key = db.primary_key();
    let mut columns = Vec::with_capacity(db.columns.len());
    for c in &db.columns {
        columns.push(column_def(
            &db.name,
            c,
            sql,
            key.len() == 1,
            automatic,
            generated,
        )?);
    }
    Ok(TableDef {
        name: db.name.clone(),
        columns,
        primary_key: if key.len() > 1 {
            key.iter().map(|k| (*k).to_owned()).collect()
        } else {
            Vec::new()
        },
        foreign_keys: db
            .foreign_keys
            .iter()
            .map(|f| foreign_key(&db.name, f))
            .collect(),
        checks: db
            .checks
            .iter()
            .enumerate()
            .map(|(n, c)| CheckDef {
                name: c
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("chk_{}_{}", db.name, n + 1)),
                sql: c.expression.clone(),
                if_exists: false,
                undo: false,
                validate: true,
            })
            .collect(),
        temporary: false,
        unlogged: false,
        options: None,
    })
}

fn action(a: DbAction) -> Option<FkAction> {
    match a {
        DbAction::NoAction => None,
        DbAction::Restrict => Some(FkAction::Restrict),
        DbAction::Cascade => Some(FkAction::Cascade),
        DbAction::SetNull => Some(FkAction::SetNull),
        DbAction::SetDefault => Some(FkAction::SetDefault),
    }
}

fn foreign_key(table: &str, f: &DbForeignKey) -> ForeignKeyDef {
    ForeignKeyDef {
        name: f
            .name
            .clone()
            .unwrap_or_else(|| format!("fk_rails_{table}_{}", f.columns.join("_"))),
        table: table.to_owned(),
        columns: f.columns.clone(),
        ref_table: f.to_table.clone(),
        ref_columns: f.primary_keys.clone(),
        on_delete: action(f.on_delete),
        on_update: action(f.on_update),
        deferrable: f.deferrable,
        immediate: f.deferrable && !f.initially_deferred,
        validate: true,
        if_exists: false,
        undo: false,
        any_column: false,
    }
}

fn normal(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// The column's type: the one Loco would spell the same way, else the declared text.
/// `loco_range_` / `loco_len_` checks in the table's own SQL say Loco made the column;
/// without them its type must not gain the range and length checks Loco derives, or the
/// copy could refuse rows the table holds.
fn column_type(table: &str, c: &DbColumn, sql: &str) -> ColType {
    let Some(candidate) = candidate_type(c) else {
        return ColType::Raw(c.sql_type.clone());
    };
    let precision = match (&candidate, c.precision) {
        (ColType::Time | ColType::DateTime | ColType::Timestamp, Some(n)) => Precision::Digits(n),
        (ColType::Time | ColType::DateTime | ColType::Timestamp, None) => Precision::Unset,
        _ => Precision::Default,
    };
    let same = type_sql(&candidate, precision, Dialect::Sqlite)
        .is_ok_and(|t| normal(&t) == normal(&c.sql_type));
    let derived = matches!(
        candidate,
        ColType::SmallInt | ColType::Integer | ColType::BigInt | ColType::String(Some(_))
    );
    let made_by_loco = made_by_loco(table, c, sql);
    if same && (!derived || made_by_loco || c.identity) {
        candidate
    } else {
        ColType::Raw(c.sql_type.clone())
    }
}

/// The type Loco would give a column of this reflected type; `None` for `Other`.
fn candidate_type(c: &DbColumn) -> Option<ColType> {
    Some(match c.ty {
        DbColumnType::SmallInt
        | DbColumnType::Integer
        | DbColumnType::BigInt
        | DbColumnType::Real
        | DbColumnType::Double
        | DbColumnType::Numeric
        | DbColumnType::Boolean => number_type(c),
        DbColumnType::Varchar => ColType::String(c.limit),
        DbColumnType::LongText => ColType::Text,
        DbColumnType::Day => ColType::Date,
        DbColumnType::TimeOfDay => ColType::Time,
        DbColumnType::Moment => ColType::DateTime,
        DbColumnType::MomentTz => ColType::Timestamp,
        DbColumnType::Blob => ColType::Binary,
        DbColumnType::Guid => ColType::Uuid,
        DbColumnType::JsonPlain => ColType::Json,
        DbColumnType::JsonBinary => ColType::Jsonb,
        DbColumnType::Other => return None,
    })
}

/// `candidate_type` for the boolean and numeric types.
fn number_type(c: &DbColumn) -> ColType {
    match c.ty {
        DbColumnType::SmallInt => ColType::SmallInt,
        DbColumnType::Integer => ColType::Integer,
        DbColumnType::BigInt => ColType::BigInt,
        DbColumnType::Real => ColType::Real,
        DbColumnType::Double => ColType::Double,
        DbColumnType::Numeric => ColType::Decimal(c.precision.zip(c.scale)),
        DbColumnType::Boolean => ColType::Boolean,
        // reason: `candidate_type` routes only the types above here.
        _ => ColType::Raw(c.sql_type.clone()),
    }
}

/// The table's own SQL names Loco's `loco_range_` or `loco_len_` check on the column.
fn made_by_loco(table: &str, c: &DbColumn, sql: &str) -> bool {
    sql.contains(&format!(
        "\"{}\"",
        short_name(&format!("loco_range_{table}_{}", c.name))
    )) || sql.contains(&format!(
        "\"{}\"",
        short_name(&format!("loco_len_{table}_{}", c.name))
    ))
}

fn column_def(
    table: &str,
    c: &DbColumn,
    sql: &str,
    single_key: bool,
    automatic: &[DbIndex],
    generated: bool,
) -> Result<ColumnDef> {
    if c.generated.is_some() && !generated {
        return Err(unsupported(
            "rebuilding a SQLite table with a generated column no migration created",
        ));
    }
    let ty = column_type(table, c, sql);
    let mut def = ColumnDef::new(&c.name, ty);
    def.null = c.null;
    def.primary_key = c.primary_key && single_key;
    def.identity = c.identity && def.primary_key;
    def.serial = c.serial && def.identity;
    if def.primary_key && c.auto_increment {
        // A rowid alias holds no NULL.
        def.null = false;
    }
    if !def.identity {
        def.default = c
            .default_sql
            .clone()
            .or_else(|| match &c.default {
                Some(DbDefault::Literal(s) | DbDefault::Expression(s)) => Some(s.clone()),
                None => None,
            })
            .map(DefaultDef::Sql);
    }
    def.collation = c.collation.as_ref().map(|name| {
        if name.eq_ignore_ascii_case("BINARY") {
            CollationDef::Binary
        } else if name.eq_ignore_ascii_case("NOCASE") {
            CollationDef::NoCase
        } else {
            CollationDef::Named(name.clone())
        }
    });
    def.unique = automatic
        .iter()
        .any(|u| u.columns.len() == 1 && u.columns[0] == c.name);
    if let Some(expression) = &c.generated {
        def.generated = Some(expression.clone());
        def.generated_virtual = c.generated_virtual;
    }
    Ok(def)
}
