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
use crate::render::ddl::{split_table_name, type_sql, STORED_DEFAULT};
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
    /// The checks written on a column without a name: the name `def.checks` has it under, and the column.
    pub column_checks: Vec<(String, String)>,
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
        let mut live = described(table, &db, uniques, exclusions);
        if exec.dialect() == Dialect::Sqlite {
            // An index that is renamed is made again.
            let keys = Keys::of(exec, table, &db).await?;
            live.indexes = live
                .indexes
                .into_iter()
                .map(|index| {
                    let name = index.name.clone();
                    keys.collated(index, &name)
                })
                .collect();
        }
        return Ok(Some(live));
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
    let keys = Keys::of(exec, table, &db).await?;
    if let Some(what) = lost_by_a_rebuild(&sql, &db, &keys) {
        return Err(unsupported(what));
    }
    let def = table_def(&db, &sql, &automatic, &keys);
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
            Ok(keys.collated(index_def(table, i, false), &i.name))
        })
        .collect::<Result<_>>()?;
    for u in &automatic {
        if u.columns.len() > 1 || keys.has_collation(&u.name) {
            // Several columns, or one that compares another way: no column can carry such a
            // `UNIQUE`; a unique index keeps the rule.
            indexes.push(keys.collated(index_def(table, u, true), &u.name));
        }
    }
    let column_checks = super::reflect::sqlite_column_checks_in(&sql, table)
        .into_iter()
        .map(|(at, column)| (check_name(&db.name, at), column))
        .collect();
    Ok(Some(Live {
        column_checks,
        def,
        indexes,
        index_names: db.indexes.iter().map(|i| i.name.clone()).collect(),
        uniques: Vec::new(),
        exclusions: Vec::new(),
    }))
}

/// A check of a PostgreSQL table: its name, its expression and, when it reads one column, that.
pub(super) struct HeldCheck {
    pub name: String,
    pub sql: String,
    pub column: Option<String>,
}

/// The checks `table` has now on PostgreSQL.
pub(super) async fn held_checks(exec: Erased<'_>, table: &str) -> Result<Vec<HeldCheck>> {
    let rows = exec
        .__fetch(text_stmt(
            "SELECT c.conname::text, pg_get_expr(c.conbin, c.conrelid), a.attname::text \
             FROM pg_constraint c LEFT JOIN pg_attribute a \
             ON a.attrelid = c.conrelid AND cardinality(c.conkey) = 1 AND a.attnum = c.conkey[1] \
             WHERE c.contype = 'c' AND c.conrelid = to_regclass($1::text) ORDER BY c.oid",
            vec![Bind::Text(crate::render::ddl::quote_table(table))],
        ))
        .await?;
    rows.iter()
        .map(|row| {
            Ok(HeldCheck {
                name: row.get_string(0)?.unwrap_or_default(),
                sql: row.get_string(1)?.unwrap_or_default(),
                column: row.get_string(2)?,
            })
        })
        .collect()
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
        column_checks: Vec::new(),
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
        collate: Vec::new(),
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
        mixed: !i.columns.is_empty() && !i.expressions.is_empty(),
    }
}

fn foreign_keys(table: &str, db: &DbTable) -> Vec<ForeignKeyDef> {
    db.foreign_keys
        .iter()
        .map(|f| foreign_key(table, f))
        .collect()
}

/// What a check without a name is called here: the table's check at `at`.
fn check_name(table: &str, at: usize) -> String {
    format!("chk_{table}_{}", at + 1)
}

fn checks(db: &DbTable) -> Vec<CheckDef> {
    db.checks
        .iter()
        .enumerate()
        .map(|(n, c)| CheckDef {
            name: c.name.clone().unwrap_or_else(|| check_name(&db.name, n)),
            sql: c.expression.clone(),
            if_exists: false,
            undo: false,
            validate: c.validated,
        })
        .collect()
}

/// One column of an index of a SQLite table.
struct Key {
    index: String,
    /// The index of the primary key.
    primary: bool,
    column: String,
    /// The collation, when it is not the column's own.
    collation: Option<String>,
    desc: bool,
}

/// What the indexes of a SQLite table compare their columns by, which their names and columns
/// do not say.
struct Keys(Vec<Key>);

impl Keys {
    async fn of(exec: Erased<'_>, table: &str, db: &DbTable) -> Result<Self> {
        let rows = exec
            .__fetch(text_stmt(
                "SELECT l.name, l.origin, x.name, x.coll, x.\"desc\" \
                 FROM pragma_index_list(?1) l, pragma_index_xinfo(l.name) x \
                 WHERE x.key = 1 AND x.name IS NOT NULL ORDER BY l.seq, x.seqno",
                vec![Bind::Text(table.to_owned())],
            ))
            .await?;
        let mut keys = Vec::with_capacity(rows.len());
        for row in &rows {
            let text = |i| Ok::<_, Error>(row.get_string(i)?.unwrap_or_default());
            let (column, collation) = (text(2)?, text(3)?);
            let own = db
                .columns
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(&column))
                .and_then(|c| c.collation.as_deref())
                .unwrap_or("BINARY");
            keys.push(Key {
                index: text(0)?,
                primary: text(1)? == "pk",
                collation: (!own.eq_ignore_ascii_case(&collation)).then_some(collation),
                desc: row.get_i64(4)? == Some(1),
                column,
            });
        }
        Ok(Self(keys))
    }

    fn has_collation(&self, index: &str) -> bool {
        self.0
            .iter()
            .any(|k| k.index == index && k.collation.is_some())
    }

    /// `def` with the collations the index `name` has.
    fn collated(&self, mut def: IndexDef, name: &str) -> IndexDef {
        if def.expression.is_none() {
            def.collate = self
                .0
                .iter()
                .filter(|k| k.index == name)
                .filter_map(|k| Some((k.column.clone(), k.collation.clone()?)))
                .collect();
        }
        def
    }
}

/// What the table has that a table made from its definition would be without: a rebuild is
/// refused rather than weaken it.
fn lost_by_a_rebuild(sql: &str, db: &DbTable, keys: &Keys) -> Option<&'static str> {
    if super::dump::has_conflict_clause(&super::reflect::strip_comments(sql)) {
        return Some("rebuilding a SQLite table with an ON CONFLICT clause");
    }
    let mut primary = keys.0.iter().filter(|k| k.primary);
    if primary.clone().any(|k| k.collation.is_some()) {
        return Some("rebuilding a SQLite table whose primary key has a COLLATE of its own");
    }
    // Not the row id, as the same key without `DESC` is.
    let first = primary
        .next()
        .filter(|k| k.desc && primary.next().is_none())?;
    db.columns
        .iter()
        .any(|c| c.name == first.column && c.sql_type.eq_ignore_ascii_case("integer"))
        .then_some("rebuilding a SQLite table with an INTEGER PRIMARY KEY DESC")
}

fn table_def(db: &DbTable, sql: &str, automatic: &[DbIndex], keys: &Keys) -> TableDef {
    let key = db.primary_key();
    let mut columns = Vec::with_capacity(db.columns.len());
    for c in &db.columns {
        columns.push(column_def(c, sql, key.len() == 1, automatic, keys));
    }
    TableDef {
        name: db.name.clone(),
        columns,
        primary_key: if key.len() > 1 {
            key.iter().map(|k| (*k).to_owned()).collect()
        } else {
            Vec::new()
        },
        // `foreign_key_list` numbers them from the last one written.
        foreign_keys: foreign_keys(&db.name, db).into_iter().rev().collect(),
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

/// The column's type: the one Loco would spell the same way, else the declared text. SQLite reports
/// `INTEGER` for a column declared `integer`.
fn column_type(c: &DbColumn) -> ColType {
    candidate_type(c)
        .filter(|ty| {
            type_sql(ty, precision_of(ty, c), Dialect::Sqlite)
                .is_ok_and(|t| normal(&t) == normal(&c.sql_type))
        })
        .unwrap_or_else(|| ColType::Raw(c.sql_type.clone()))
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

fn column_def(
    c: &DbColumn,
    sql: &str,
    single_key: bool,
    automatic: &[DbIndex],
    keys: &Keys,
) -> ColumnDef {
    let ty = column_type(c);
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
        .any(|u| u.columns.len() == 1 && u.columns[0] == c.name && !keys.has_collation(&u.name));
    if let Some(expression) = &c.generated {
        def.generated = Some(expression.clone());
        def.generated_virtual = c.generated_virtual;
    }
    def
}
