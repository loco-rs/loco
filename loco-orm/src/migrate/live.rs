//! A table no migration created: read from the live database so a removal knows what the table
//! has, and a SQLite rebuild has something to rebuild from. Rails does the same, `copy_table` takes the
//! table's columns, indexes and keys from `PRAGMA table_xinfo`, `index_list` and
//! `foreign_key_list`, and its checks from the `sqlite_master` text.
//!
//! The migrations' own catalog is built offline; this runs only when a migration is
//! applied, never for `Migrator::plan`.

use loco_orm_macros::boxed;

use crate::ast::ddl::{
    CheckDef, ColType, CollationDef, ColumnDef, DefaultDef, Deferral, ExclusionDef, FkAction,
    ForeignKeyDef, ForeignKeyGiven, IndexDef, Precision, TableDef, UniqueDef,
};
use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};
use crate::exec::{Erased, Executor};
use crate::render::ddl::{short_name, split_table_name, type_sql, STORED_DEFAULT};
use crate::render::quote::ident;
use crate::types::Bind;

use super::catalog::{index_name, mentions};
use super::reflect::{
    DbAction, DbColumn, DbColumnType, DbDefault, DbExclusion, DbForeignKey, DbIndex, DbTable,
    DbUnique,
};

/// What the live database says about a table.
pub(super) struct Live {
    pub def: TableDef,
    pub indexes: Vec<IndexDef>,
    /// The names of all its indexes, those a caller knows too.
    pub index_names: Vec<String>,
    /// PostgreSQL's constraints of the two kinds.
    pub uniques: Vec<UniqueDef>,
    pub exclusions: Vec<ExclusionDef>,
}

/// The views and triggers that go with a SQLite table, or that name it: a rebuild drops them
/// first and creates them again after (steps 3 and 8 of SQLite's `ALTER TABLE` procedure).
/// `DROP TABLE` would take the table's own triggers along, and `RENAME TO` fails while another
/// view or trigger names a table that is not there.
#[derive(Debug, Default)]
pub(super) struct Dependents {
    /// Names, with their `CREATE VIEW`, oldest first.
    views: Vec<(String, String)>,
    /// Names, with their `CREATE TRIGGER`, oldest first.
    triggers: Vec<(String, String)>,
}

impl Dependents {
    /// What depends on `table` in the database now, through other views too.
    pub(super) async fn of(exec: Erased<'_>, table: &str) -> Result<Self> {
        let (schema, table) = split_table_name(table);
        let master = schema.map_or_else(
            || "sqlite_master".to_owned(),
            |s| format!("{}.sqlite_master", ident(&s)),
        );
        let mut views = Vec::new();
        let mut triggers = Vec::new();
        for row in exec
            .__fetch(text_stmt(
                &format!(
                    "SELECT type, name, tbl_name, sql FROM {master} \
                     WHERE type IN ('view', 'trigger') AND sql IS NOT NULL ORDER BY rowid"
                ),
                Vec::new(),
            ))
            .await?
        {
            let text = |i| Ok::<_, Error>(row.get_string(i)?.unwrap_or_default());
            let (kind, name, on, sql) = (text(0)?, text(1)?, text(2)?, text(3)?);
            if kind == "view" {
                views.push((name, sql));
            } else {
                triggers.push((name, on, sql));
            }
        }
        let mut names = vec![table.to_lowercase()];
        let reads = |sql: &str, names: &[String]| {
            let sql = sql.to_lowercase();
            names.iter().any(|name| mentions(&sql, name))
        };
        // A view on a view that goes: until no more are found.
        loop {
            let more: Vec<String> = views
                .iter()
                .filter(|(name, sql)| !names.contains(&name.to_lowercase()) && reads(sql, &names))
                .map(|(name, _)| name.to_lowercase())
                .collect();
            if more.is_empty() {
                break;
            }
            names.extend(more);
        }
        views.retain(|(name, _)| names[1..].contains(&name.to_lowercase()));
        let triggers = triggers
            .into_iter()
            .filter(|(_, on, sql)| names.contains(&on.to_lowercase()) || reads(sql, &names))
            .map(|(name, _, sql)| (name, sql))
            .collect();
        Ok(Self { views, triggers })
    }

    pub(super) fn drops(&self) -> Vec<String> {
        let drop = |kind: &str, name: &str| format!("DROP {kind} {}", ident(name));
        self.triggers
            .iter()
            .map(|(name, _)| drop("TRIGGER", name))
            .chain(self.views.iter().map(|(name, _)| drop("VIEW", name)))
            .collect()
    }

    pub(super) fn creates(&self) -> Vec<String> {
        self.views
            .iter()
            .chain(&self.triggers)
            .map(|(_, sql)| sql.clone())
            .collect()
    }
}

const fn unsupported(feature: &'static str) -> Error {
    Error::Unsupported {
        feature,
        dialect: Dialect::Sqlite,
    }
}

pub(super) fn text_stmt(sql: &str, binds: Vec<Bind>) -> Statement {
    Statement {
        skip_cache: true,
        internal: true,
        ..Statement::new(sql.to_owned(), binds)
    }
}

/// `table` as the live database has it, to be `rebuilt` or only asked what it has; `None` when
/// there is no such table. The indexes `known` by name are left out.
#[boxed]
pub(super) async fn read(
    exec: Erased<'_>,
    table: &str,
    rebuilt: bool,
    known: &[String],
) -> Result<Option<Live>> {
    let Some(db) = crate::migrate::reflect::SchemaReader::internal(exec)
        .table(table)
        .await?
    else {
        return Ok(None);
    };
    if !rebuilt {
        let reader = crate::migrate::reflect::SchemaReader::internal(exec);
        let (mut uniques, mut exclusions) = (Vec::new(), Vec::new());
        if exec.dialect() == Dialect::Postgres {
            uniques = reader.unique_constraints(table).await?;
            exclusions = reader.exclusion_constraints(table).await?;
        }
        return Ok(Some(described(table, &db, uniques, exclusions)));
    }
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
    let def = table_def(&db, &sql, &automatic);
    let mut indexes: Vec<IndexDef> = db
        .indexes
        .iter()
        .filter(|i| !known.contains(&i.name))
        .map(|i| {
            if !i.columns.is_empty() && !i.expressions.is_empty() {
                return Err(unsupported(
                    "rebuilding a SQLite table with an index on columns and expressions",
                ));
            }
            Ok(index_def(table, i, false))
        })
        .collect::<Result<_>>()?;
    for u in &automatic {
        if u.columns.len() > 1 {
            // Several columns: it has no column to carry `UNIQUE`; a unique index
            // keeps the rule.
            indexes.push(index_def(table, u, true));
        }
    }
    Ok(Some(Live {
        def,
        indexes,
        index_names: db.indexes.iter().map(|i| i.name.clone()).collect(),
        uniques: Vec::new(),
        exclusions: Vec::new(),
    }))
}

/// What a removal can ask of the table: its columns by name, its indexes, keys and constraints.
fn described(
    table: &str,
    db: &DbTable,
    uniques: Vec<DbUnique>,
    exclusions: Vec<DbExclusion>,
) -> Live {
    let deferral = |deferrable: bool, deferred: bool| {
        deferrable.then_some(if deferred {
            Deferral::Deferred
        } else {
            Deferral::Immediate
        })
    };
    let columns = db.columns.iter().map(|c| {
        let mut def = ColumnDef::new(&c.name, ColType::Raw(c.sql_type.clone()));
        def.null = c.null;
        def
    });
    Live {
        def: TableDef {
            columns: columns.collect(),
            foreign_keys: foreign_keys(table, db),
            checks: checks(db),
            name: table.to_owned(),
            ..Default::default()
        },
        indexes: db
            .indexes
            .iter()
            .map(|i| index_def(table, i, false))
            .collect(),
        index_names: Vec::new(),
        uniques: uniques
            .into_iter()
            .map(|u| UniqueDef {
                table: table.to_owned(),
                name: u.name,
                columns: u.columns,
                using_index: None,
                nulls_not_distinct: u.nulls_not_distinct,
                deferrable: deferral(u.deferrable, u.initially_deferred),
            })
            .collect(),
        exclusions: exclusions
            .into_iter()
            .map(|e| ExclusionDef {
                table: table.to_owned(),
                name: e.name,
                expression: e.expression,
                using: Some(e.using),
                where_: e.where_clause,
                deferrable: deferral(e.deferrable, e.initially_deferred),
            })
            .collect(),
    }
}

pub(super) fn index_def(table: &str, i: &DbIndex, force_unique: bool) -> IndexDef {
    let name = if i.name.starts_with("sqlite_autoindex") {
        index_name(table, &i.columns, None)
    } else {
        i.name.clone()
    };
    IndexDef {
        name,
        table: table.to_owned(),
        columns: i.columns.clone(),
        expression: (!i.expressions.is_empty()).then(|| i.expressions.join(", ")),
        unique: i.unique || force_unique,
        where_: i.where_clause.clone(),
        nulls_not_distinct: i.nulls_not_distinct,
        concurrently: false,
        using: None,
        include: i.include.clone(),
        desc: i.desc.clone(),
        order_text: Vec::new(),
        order_all: None,
        lengths: Vec::new(),
        opclass: Vec::new(),
        comment: None,
        if_exists: false,
        undo: false,
        named: false,
        made: false,
        with_column: false,
    }
}

fn foreign_keys(table: &str, db: &DbTable) -> Vec<ForeignKeyDef> {
    db.foreign_keys
        .iter()
        .map(|f| foreign_key(table, f))
        .collect()
}

fn checks(db: &DbTable) -> Vec<CheckDef> {
    db.checks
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
            validate: c.validated,
        })
        .collect()
}

fn table_def(db: &DbTable, sql: &str, automatic: &[DbIndex]) -> TableDef {
    let key = db.primary_key();
    let mut columns = Vec::with_capacity(db.columns.len());
    for c in &db.columns {
        columns.push(column_def(&db.name, c, sql, key.len() == 1, automatic));
    }
    TableDef {
        name: db.name.clone(),
        columns,
        primary_key: if key.len() > 1 {
            key.iter().map(|k| (*k).to_owned()).collect()
        } else {
            Vec::new()
        },
        foreign_keys: foreign_keys(&db.name, db),
        checks: checks(db),
        temporary: false,
        unlogged: false,
        options: table_options(sql),
    }
}

/// `WITHOUT ROWID`, `STRICT`: what follows the column list in the table's own SQL.
fn table_options(sql: &str) -> Option<String> {
    let options = sql[sql.rfind(')')? + 1..].trim();
    (!options.is_empty()).then(|| options.to_owned())
}

/// A default as the table's own SQL writes it. `PRAGMA table_xinfo` gives an expression without
/// its parentheses; a literal has none, and is copied as it is.
fn stored_default(text: String, sql: &str) -> DefaultDef {
    let sql = sql.to_ascii_lowercase();
    let bare = format!("default {}", text.to_ascii_lowercase());
    if !text.starts_with('(') && mentions(&sql, &bare) {
        DefaultDef::Sql(format!("{STORED_DEFAULT}{text}"))
    } else {
        DefaultDef::Sql(text)
    }
}

const fn action(a: DbAction) -> Option<FkAction> {
    match a {
        DbAction::NoAction => None,
        DbAction::Restrict => Some(FkAction::Restrict),
        DbAction::Cascade => Some(FkAction::Cascade),
        DbAction::SetNull => Some(FkAction::SetNull),
        DbAction::SetDefault => Some(FkAction::SetDefault),
    }
}

pub(super) fn foreign_key(table: &str, f: &DbForeignKey) -> ForeignKeyDef {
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
        validate: f.validated,
        if_exists: false,
        undo: false,
        any_column: false,
        given: ForeignKeyGiven::default(),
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
    let same = type_sql(&candidate, precision_of(&candidate, c), Dialect::Sqlite)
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

/// The fractional digits the declared type of a time column gives: `datetime` has none, where a
/// migration's default is `datetime(6)`.
const fn precision_of(ty: &ColType, c: &DbColumn) -> Precision {
    match (ty, c.precision) {
        (ColType::Time | ColType::DateTime | ColType::Timestamp, Some(n)) => Precision::Digits(n),
        (ColType::Time | ColType::DateTime | ColType::Timestamp, None) => Precision::Unset,
        _ => Precision::Default,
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
    ["range", "len"].iter().any(|kind| {
        let name = short_name(&format!("loco_{kind}_{table}_{}", c.name));
        sql.contains(&crate::render::quote::ident(&name))
    })
}

fn column_def(
    table: &str,
    c: &DbColumn,
    sql: &str,
    single_key: bool,
    automatic: &[DbIndex],
) -> ColumnDef {
    let ty = column_type(table, c, sql);
    let precision = precision_of(&ty, c);
    let mut def = ColumnDef::new(&c.name, ty);
    def.precision = precision;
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
            .map(|text| stored_default(text, sql));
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
    def
}
