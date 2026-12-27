//! A fixture folder read without models: Rails' `fixtures :all`.
//!
//! Each `*.yml` under the folder is one table, named after the file (`admin/users.yml` is
//! `admin_users`). The live schema says what each key is, as Rails' `TableRow` asks the
//! connection:
//!
//! - a column takes the value as written (`$LABEL` is the row's label);
//! - `author: ann`, where the table has `author_id`, is the row labelled `ann`
//!   (`identify("ann")`); with an `author_type` column too, `author: ann (User)` fills both;
//! - `tags: [rust, orm]`, where one table has a foreign key to this table and one to `tags`, is a
//!   row of that table for each label;
//! - a missing `id` is `identify(label)`, and missing `created_at` / `updated_at` (and the
//!   `_on` forms) are the load time.
//!
//! Where the key is a uuid, a label is `identify_uuid("ann")`, and where it is a text, the digits of
//! `identify("ann")`. A key the schema does not decide is an error.
//!
//! A reference to a label its file does not have is an error that names the row, the key and
//! the label. Tables are written parents first, by their foreign keys, after every table of the folder
//! is emptied.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use loco_orm_macros::boxed;
use serde_yaml::Value as Yaml;

use super::links::{label_type, no_key, Join, Links};
use super::{
    bind_of, check_foreign_keys, collect_yml, disable_referential_integrity, identify,
    identify_uuid, insert_into, interpolate, key_part, label_bind, label_yaml, parse, plain,
    restore_referential_integrity, scalar_text, FixtureRecord, Row,
};
use crate::ast::Statement;
use crate::error::{Error, Result};
use crate::exec::{atomically, Dialect, Erased, Executor, Primary};
use crate::migrate::reflect::{DbColumn, DbColumnType, DbForeignKey, Reflect};
use crate::model::{column_info, ColumnInfo, Keyed, Model};
use crate::render::quote::ident;
use crate::types::{Bind, Element, LogicalType, SqlType, Timestamp};

/// Every fixture file of a folder, read without models (Rails' `fixtures :all`). Each `*.yml` is
/// one table, named after the file.
#[derive(Clone, Debug, Default)]
pub struct FixtureFolder {
    pub(super) tables: Vec<FolderTable>,
}

#[derive(Clone, Debug)]
pub(super) struct FolderTable {
    pub(super) table: String,
    rows: Vec<Row>,
}

/// The stamp columns Rails fills in when a row leaves them out.
const STAMPS: [&str; 4] = ["created_at", "created_on", "updated_at", "updated_on"];

#[loco_orm_macros::terminals]
impl FixtureFolder {
    /// Read every `*.yml` under `dir`. A folder that does not exist holds no fixtures.
    ///
    /// # Errors
    /// A file that cannot be read or is not a fixture file (a map of label to row).
    pub fn read(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        if !dir.is_dir() {
            return Ok(Self::default());
        }
        let mut files: Vec<PathBuf> = Vec::new();
        collect_yml(dir, &mut files)
            .map_err(|e| Error::Configuration(format!("fixtures {}: {e}", dir.display())))?;
        files.sort();
        let mut tables = Vec::new();
        for path in files {
            let table = table_name(dir, &path);
            let yaml = std::fs::read_to_string(&path)
                .map_err(|e| Error::Configuration(format!("fixtures {}: {e}", path.display())))?;
            let (rows, _) = parse(&table, &yaml, Some(&path))?;
            tables.push(FolderTable { table, rows });
        }
        Ok(Self { tables })
    }

    /// The tables, by name, in file order.
    #[must_use]
    pub fn table_names(&self) -> Vec<&str> {
        self.tables.iter().map(|t| t.table.as_str()).collect()
    }

    /// The labels of `table`, in file order.
    #[must_use]
    pub fn labels(&self, table: &str) -> Vec<&str> {
        self.tables
            .iter()
            .filter(|t| t.table == table)
            .flat_map(|t| t.rows.iter().map(|r| r.label.as_str()))
            .collect()
    }

    /// Empty every table of the folder, then write its rows, and return how many were written. One
    /// transaction (a savepoint of an open one): a failed load leaves the tables as they were.
    ///
    /// # Errors
    /// A key that is neither a column nor a reference, a label the referenced file does not
    /// have, a value the column cannot take, or the database refusing a row.
    pub async fn load<E: Primary>(&self, db: &E) -> Result<usize> {
        atomically(Erased::new(db), async |tx| {
            self.load_on(Erased::new(tx)).await
        })
        .await
    }

    #[boxed]
    async fn load_on(&self, db: Erased<'_>) -> Result<usize> {
        let now = db.now();
        let mut schema: Schema<'_> = BTreeMap::new();
        for set in &self.tables {
            let columns = db.schema().columns(&set.table).await?;
            let keys = db.schema().foreign_keys(&set.table).await?;
            schema.insert(&set.table, (columns, keys));
        }
        for set in &self.tables {
            self.check_labels(set, &schema[set.table.as_str()])?;
        }
        let order = parents_first(&self.tables, &schema);
        let mut links = Links::new(db, self);
        let mut rows = Vec::new();
        let mut joined = Vec::new();
        for set in &order {
            for row in &set.rows {
                let written = write(&mut links, set, &schema[set.table.as_str()], row, now);
                let (own, joins) = written.await.map_err(|e| match e {
                    Error::Configuration(detail) => Error::Configuration(format!(
                        "fixtures {} `{}`: {detail}",
                        set.table, row.label
                    )),
                    e => e,
                })?;
                rows.push(own);
                joined.extend(joins);
            }
        }
        let joins: BTreeSet<String> = joined.iter().map(|(table, _)| table.clone()).collect();
        rows.extend(joined.into_iter().map(|(_, row)| row));
        disable_referential_integrity(db).await?;
        for join in &joins {
            db.__execute(plain(&format!("DELETE FROM {}", ident(join))))
                .await?;
        }
        for set in order.iter().rev() {
            db.__execute(plain(&format!("DELETE FROM {}", ident(&set.table))))
                .await?;
        }
        let written = rows.len();
        for row in rows {
            db.__execute(row).await?;
        }
        restore_referential_integrity(db).await?;
        let mut names = self.table_names();
        names.extend(joins.iter().map(String::as_str));
        check_foreign_keys(db, &names).await?;
        if db.dialect() == Dialect::Postgres {
            for set in &order {
                reset_sequence(db, &set.table, &schema[set.table.as_str()].0).await?;
            }
        }
        Ok(written)
    }

    /// Each `user: ann` of `set` whose foreign key points at a table of this folder must name a
    /// row of it. The folder's tables are emptied first, so no other row can be meant.
    fn check_labels(
        &self,
        set: &FolderTable,
        (columns, keys): &(Vec<DbColumn>, Vec<DbForeignKey>),
    ) -> Result<()> {
        for row in &set.rows {
            for (key, value) in &row.values {
                if columns.iter().any(|c| c.name == *key) {
                    continue;
                }
                let column = format!("{key}_id");
                let Some(parent) = keys
                    .iter()
                    .find(|k| k.columns == [column.as_str()])
                    .and_then(|k| self.tables.iter().find(|t| t.table == k.to_table))
                else {
                    continue;
                };
                let label = interpolate(value, &row.label)
                    .ok()
                    .and_then(|value| scalar_text(&value));
                if let Some(problem) = label.and_then(|label| parent.missing(&label)) {
                    return Err(Error::Configuration(format!(
                        "fixtures {} `{}`: `{key}: {problem}",
                        set.table, row.label
                    )));
                }
            }
        }
        Ok(())
    }

    /// The row labelled `label` (Rails' `posts(:hello)`): found by the `id` the row gives,
    /// else by the key its label stands for.
    ///
    /// # Errors
    /// No such label in the model's file, or no such row in the database.
    pub async fn get<R, E>(&self, label: &str, db: &E) -> Result<R>
    where
        R: FixtureRecord,
        R::Model: Keyed,
        E: Executor,
    {
        let row = self
            .tables
            .iter()
            .filter(|t| t.table == <R::Model>::TABLE)
            .find_map(|t| t.rows.iter().find(|r| r.label == label));
        let Some(row) = row else {
            return Err(Error::not_found_where(
                <R::Model>::NAME,
                Some(format!(
                    "No fixture named '{label}' found for fixture set '{}'",
                    <R::Model>::TABLE
                )),
            ));
        };
        <R::Model>::unscoped()
            .__in_find(key_of::<R::Model>(row)?, db)
            .await
            .map(R::of_fixture)
    }
}

impl FolderTable {
    /// Why the reference `label` finds no row here; `None` when it does. A reference is
    /// `identify(label)`, so a row that gives its own `id` is not found by its label.
    pub(super) fn missing(&self, label: &str) -> Option<String> {
        let Self { table, rows } = self;
        let id = |row: &Row| row.values.get("id").and_then(scalar_text);
        let hashes = [
            identify(label).to_string(),
            identify_uuid(label).to_string(),
        ];
        if rows.iter().any(|row| match id(row) {
            None => row.label == label,
            Some(id) => hashes.contains(&id.to_ascii_lowercase()),
        }) {
            return None;
        }
        if let Some(id) = rows.iter().find(|row| row.label == label).and_then(id) {
            return Some(format!(
                "{label}` does not find the {table} row `{label}`, because that row gives its own \
                 `id`: write the column with that id, {id}, or leave the `id` out of the row"
            ));
        }
        let labels: Vec<String> = rows
            .iter()
            .take(10)
            .map(|row| format!("`{}`", row.label))
            .collect();
        let more = if rows.len() > 10 { ", .." } else { "" };
        Some(format!(
            "{label}` names no row: the {table} fixtures have no `{label}`, they have {}{more}",
            if labels.is_empty() {
                "no rows".to_string()
            } else {
                labels.join(", ")
            }
        ))
    }
}

/// A table's columns and foreign keys, by table.
type Schema<'a> = BTreeMap<&'a str, (Vec<DbColumn>, Vec<DbForeignKey>)>;

/// `admin/users.yml` under `dir` is `admin_users`.
fn table_name(dir: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(dir).unwrap_or(path).with_extension("");
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("_")
}

/// The tables ordered so a table comes after the tables its foreign keys point at. A cycle
/// keeps file order for the tables in it.
fn parents_first<'a>(tables: &'a [FolderTable], schema: &Schema<'_>) -> Vec<&'a FolderTable> {
    let mut placed: Vec<&FolderTable> = Vec::new();
    let mut left: Vec<&FolderTable> = tables.iter().collect();
    while !left.is_empty() {
        let ready = left.iter().position(|t| {
            schema[t.table.as_str()].1.iter().all(|key| {
                let parent = &key.to_table;
                *parent == t.table
                    || placed.iter().any(|p| p.table == *parent)
                    || !left.iter().any(|l| l.table == *parent)
            })
        });
        placed.push(left.remove(ready.unwrap_or(0)));
    }
    placed
}

/// The key of the fixture `row` as `M` reads it: the one the row gives, else its label's.
fn key_of<M: Keyed>(row: &Row) -> Result<M::Key> {
    let no_key = |detail: &str| {
        Error::Configuration(format!("fixtures {} `{}`: {detail}", M::TABLE, row.label))
    };
    let [column] = M::KEY_COLUMNS else {
        return Err(no_key("a row of a composite key is not found by its label"));
    };
    let kind = column_info(M::COLUMNS, column).map_or(LogicalType::BigInt, |c| c.logical);
    let given = row.values.get(column).and_then(scalar_text);
    let text = given.or_else(|| scalar_text(&label_yaml(kind, &row.label)));
    text.and_then(|text| key_part(kind, &text))
        .and_then(|part| <M::Key as SqlType>::from_bind(&part))
        .ok_or_else(|| no_key("its key is not one of the model"))
}

/// The labels of an inline list (Rails: a list, or a string split on commas).
fn labels(value: &Yaml) -> Option<Vec<String>> {
    match value {
        Yaml::Sequence(labels) => labels.iter().map(scalar_text).collect(),
        Yaml::String(text) => Some(text.split(',').map(|l| l.trim().to_owned()).collect()),
        _ => None,
    }
}

/// The `INSERT` of a row, and those its inline lists add, each with its join table.
async fn write(
    links: &mut Links<'_>,
    set: &FolderTable,
    (columns, keys): &(Vec<DbColumn>, Vec<DbForeignKey>),
    row: &Row,
    now: Timestamp,
) -> Result<(Statement, Vec<(String, Statement)>)> {
    let dialect = links.dialect();
    let column = |name: &str| columns.iter().find(|c| c.name == name);
    let mut names: Vec<String> = Vec::new();
    let mut binds: Vec<Bind> = Vec::new();
    let mut lists: Vec<(&str, Join, Vec<String>)> = Vec::new();
    for (key, value) in &row.values {
        let value = interpolate(value, &row.label)
            .map_err(|e| Error::Configuration(format!("`{key}`: {e}")))?;
        if let Some(c) = column(key) {
            let bind = bind_of(&info(c), &value)
                .map_err(|e| Error::Configuration(format!("`{key}`: {e}")))?;
            binds.push(as_stored(c, bind, dialect));
            names.push(key.clone());
            continue;
        }
        let Some(id) = column(&format!("{key}_id")) else {
            if let Some(labels) = labels(&value)
                && let Some(join) = links.join(&set.table, key).await?
            {
                lists.push((key, join, labels));
                continue;
            }
            return Err(Error::Configuration(unknown_key(set, columns, key, &value)));
        };
        let text = scalar_text(&value)
            .ok_or_else(|| Error::Configuration(format!("`{key}` must be a label")))?;
        let (label, kind) = match column(&format!("{key}_type")) {
            Some(column) => {
                // `ann (User)`: the label and the type it points at.
                let (label, kind) = text
                    .strip_suffix(')')
                    .and_then(|t| t.rsplit_once(" ("))
                    .ok_or_else(|| {
                        Error::Configuration(format!("`{key}` must be `label (Type)`"))
                    })?;
                names.push(column.name.clone());
                binds.push(Bind::Text(kind.to_string()));
                (label, Some(kind))
            }
            None => (text.as_str(), None),
        };
        names.push(id.name.clone());
        binds.push(links.reference(key, id, keys, kind, label).await?);
    }
    let primary: Vec<&DbColumn> = columns.iter().filter(|c| c.primary_key).collect();
    if let [key] = primary.as_slice()
        && !names.contains(&key.name)
    {
        if let Some(kind) = label_type(key, dialect) {
            names.push(key.name.clone());
            binds.push(label_bind(kind, &row.label));
        } else if !is_filled(key) {
            return Err(Error::Configuration(no_key(set, key)));
        }
    }
    let mut joined = Vec::new();
    for (key, join, labels) in lists {
        let at = names.iter().position(|n| *n == join.owner.1);
        let Some(owner) = at.map(|at| binds[at].clone()) else {
            return Err(Error::Configuration(format!(
                "`{key}` needs the row's `{}`",
                join.owner.1
            )));
        };
        let of = links.columns(&join.table).await?.to_vec();
        for label in &labels {
            let (target, bind) = links.joined(&join, label).await.map_err(|e| match e {
                Error::Configuration(detail) => Error::Configuration(format!("`{key}`: {detail}")),
                e => e,
            })?;
            let names = vec![join.owner.0.clone(), target];
            // SQLite stores a NULL in a key that is left out.
            if let Some(id) = of
                .iter()
                .find(|c| c.primary_key && !names.contains(&c.name))
                && !is_filled(id)
            {
                return Err(Error::Configuration(format!(
                    "`{key}`: a row of `{}` needs its `{}`: write them in `{}.yml`",
                    join.table, id.name, join.table
                )));
            }
            let binds = vec![owner.clone(), bind];
            let row = insert_into(&join.table, &of, names, binds, now, dialect);
            joined.push((join.table.clone(), row));
        }
    }
    if names.is_empty() && !columns.iter().any(|c| STAMPS.contains(&c.name.as_str())) {
        let sql = format!("INSERT INTO {} DEFAULT VALUES", ident(&set.table));
        return Ok((Statement::new(sql, Vec::new()), joined));
    }
    let own = insert_into(&set.table, columns, names, binds, now, dialect);
    Ok((own, joined))
}

/// The error for a key that is no column, no reference and no list of labels.
fn unknown_key(set: &FolderTable, columns: &[DbColumn], key: &str, value: &Yaml) -> String {
    let table = &set.table;
    if matches!(value, Yaml::Sequence(_)) {
        return format!(
            "`{key}` is not a column of `{table}`, and as a list of labels it needs one table with \
             a foreign key to `{table}` and one to `{key}`: write the rows of the join table in a \
             file of its own"
        );
    }
    let columns: Vec<String> = columns.iter().map(|c| format!("`{}`", c.name)).collect();
    format!(
        "`{key}` is neither a column of `{table}` nor a reference (no `{key}_id`); its columns \
         are {}",
        columns.join(", ")
    )
}

/// Whether the database gives the key `column` a value of its own.
const fn is_filled(column: &DbColumn) -> bool {
    column.default.is_some() || column.identity || column.serial || column.auto_increment
}

/// A uuid written in a SQLite `char(36)` in the form the ORM writes and looks for.
fn as_stored(column: &DbColumn, bind: Bind, dialect: Dialect) -> Bind {
    match bind {
        Bind::Text(text)
            if dialect == Dialect::Sqlite
                && label_type(column, dialect) == Some(LogicalType::Uuid) =>
        {
            text.parse().map_or(Bind::Text(text), Bind::Uuid)
        }
        bind => bind,
    }
}

/// Give `names` and `binds` the stamp columns the row leaves out, as Rails does.
pub(super) fn add_stamps(
    columns: &[DbColumn],
    now: Timestamp,
    names: &mut Vec<String>,
    binds: &mut Vec<Bind>,
) {
    for stamp in STAMPS {
        let Some(column) = columns.iter().find(|c| c.name == stamp) else {
            continue;
        };
        if !names.iter().any(|n| n == stamp) {
            names.push(stamp.to_string());
            binds.push(match column.ty {
                DbColumnType::Moment => Bind::NaiveDateTime(now.naive_utc()),
                _ => Bind::Timestamp(now),
            });
        }
    }
}

/// The `VALUES` list for `binds`, each under the cast its column needs, and what is bound.
pub(super) fn marks(
    columns: &[DbColumn],
    names: &[String],
    binds: Vec<Bind>,
    dialect: Dialect,
) -> (String, Vec<Bind>) {
    let mut marks = Vec::with_capacity(binds.len());
    let mut bound = Vec::with_capacity(binds.len());
    for (name, bind) in names.iter().zip(binds) {
        // A bound NULL has a type, which need not be the column's.
        if matches!(bind, Bind::Null(_)) {
            marks.push("NULL".to_owned());
            continue;
        }
        let n = bound.len() + 1;
        let column = columns.iter().find(|c| c.name == *name);
        marks.push(match dialect {
            Dialect::Postgres => match column.and_then(|c| cast_of(c, &bind)) {
                Some(ty) => format!("CAST(${n} AS {ty})"),
                None => format!("${n}"),
            },
            Dialect::Sqlite => "?".to_owned(),
        });
        bound.push(bind);
    }
    (marks.join(", "), bound)
}

/// The type a text has to be cast to before PostgreSQL stores it in `column`: Rails sends a quoted
/// literal, which takes the type of its column, and a bound text is a text. `None` where it is
/// stored as it is.
///
/// A cast cuts a value to the length it names and an `INSERT` refuses it, so the type goes
/// without one: the column checks the length.
fn cast_of(column: &DbColumn, bind: &Bind) -> Option<String> {
    if column.ty != DbColumnType::Other
        || !matches!(bind, Bind::Text(_) | Bind::Array(Element::Text, _))
    {
        return None;
    }
    let (ty, array) = match column.sql_type.strip_suffix("[]") {
        Some(ty) => (ty, "[]"),
        None => (column.sql_type.as_str(), ""),
    };
    // `interval(0)`, `time(3) with time zone`; a quoted name may hold a parenthesis of its own.
    let ty = match (ty.ends_with('"'), ty.find('('), ty.find(')')) {
        (false, Some(from), Some(to)) if from < to => format!("{}{}", &ty[..from], &ty[to + 1..]),
        _ => ty.to_owned(),
    };
    match ty.as_str() {
        "character" | "bpchar" => None,
        // `bit` alone is `bit(1)`.
        "bit" => Some(format!("bit varying{array}")),
        _ => Some(format!("{ty}{array}")),
    }
}

/// What an array column of `ty` holds.
const fn element(ty: DbColumnType) -> Element {
    match ty {
        DbColumnType::Boolean => Element::Bool,
        DbColumnType::SmallInt => Element::SmallInt,
        DbColumnType::Integer => Element::Integer,
        DbColumnType::BigInt => Element::BigInt,
        DbColumnType::Real => Element::Real,
        DbColumnType::Double => Element::Double,
        DbColumnType::Numeric => Element::Decimal,
        DbColumnType::Blob => Element::Bytes,
        DbColumnType::Day => Element::Date,
        DbColumnType::TimeOfDay => Element::Time,
        DbColumnType::Moment => Element::NaiveDateTime,
        DbColumnType::MomentTz => Element::Timestamp,
        DbColumnType::Guid => Element::Uuid,
        DbColumnType::JsonPlain | DbColumnType::JsonBinary => Element::Json,
        DbColumnType::Varchar | DbColumnType::LongText | DbColumnType::Other => Element::Text,
    }
}

/// A live column as the typed binder sees one.
pub(super) const fn info(column: &DbColumn) -> ColumnInfo {
    let logical = match column.ty {
        DbColumnType::Boolean => LogicalType::Bool,
        DbColumnType::SmallInt => LogicalType::SmallInt,
        DbColumnType::Integer => LogicalType::Integer,
        DbColumnType::BigInt => LogicalType::BigInt,
        DbColumnType::Real => LogicalType::Real,
        DbColumnType::Double => LogicalType::Double,
        DbColumnType::Numeric => LogicalType::Decimal,
        DbColumnType::Blob => LogicalType::Bytes,
        DbColumnType::Day => LogicalType::Date,
        DbColumnType::TimeOfDay => LogicalType::Time,
        DbColumnType::Moment => LogicalType::NaiveDateTime,
        DbColumnType::MomentTz => LogicalType::Timestamp,
        DbColumnType::Guid => LogicalType::Uuid,
        DbColumnType::JsonPlain | DbColumnType::JsonBinary => LogicalType::Json,
        DbColumnType::Varchar | DbColumnType::LongText | DbColumnType::Other => LogicalType::Text,
    };
    ColumnInfo {
        name: "",
        field: "",
        logical: if column.array {
            LogicalType::Array(element(column.ty))
        } else {
            logical
        },
        nullable: column.null,
        has_default: column.default.is_some(),
        primary_key: column.primary_key,
        readonly: false,
        generated: false,
        encryption: None,
        changed: None,
        inspect: None,
        read: <String as crate::types::SqlType>::FACTS.read,
    }
}

/// Move `table`'s serial sequence past the ids just written (Rails' `reset_pk_sequence!`).
async fn reset_sequence(db: Erased<'_>, table: &str, columns: &[DbColumn]) -> Result<()> {
    let keys: Vec<&DbColumn> = columns.iter().filter(|c| c.primary_key).collect();
    let [key] = keys.as_slice() else {
        return Ok(());
    };
    if !matches!(key.ty, DbColumnType::Integer | DbColumnType::BigInt) {
        return Ok(());
    }
    let sql = super::reset_sequence_sql(table, &key.name);
    db.__execute(Statement::new(sql, Vec::new())).await?;
    Ok(())
}
