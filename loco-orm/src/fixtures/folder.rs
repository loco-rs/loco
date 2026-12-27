//! A fixture folder read without models: Rails' `fixtures :all`.
//!
//! Each `*.yml` under the folder is one table, named after the file (`admin/users.yml` is
//! `admin_users`). The live schema says what each key is, as Rails' `TableRow` asks the
//! connection:
//!
//! - a column takes the value as written (`$LABEL` is the row's label);
//! - `author: ann`, where the table has `author_id`, is the row labelled `ann`
//!   (`identify("ann")`); with an `author_type` column too, `author: ann (User)` fills both;
//! - a missing `id` is `identify(label)`, and missing `created_at` / `updated_at` (and the
//!   `_on` forms) are the load time.
//!
//! A reference to a label its file does not have is an error that names the row, the key and
//! the label. Tables are written parents first, by their foreign keys, after every table of the folder
//! is emptied.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use loco_orm_macros::boxed;

use super::{
    bind_of, check_foreign_keys, collect_yml, disable_referential_integrity, identify,
    identify_uuid, interpolate, parse, plain, restore_referential_integrity, scalar_text,
    FixtureRecord, Row,
};
use crate::ast::Statement;
use crate::error::{Error, Result};
use crate::exec::{atomically, Dialect, Erased, Executor, Primary};
use crate::migrate::reflect::{DbColumn, DbColumnType, DbForeignKey, Reflect};
use crate::model::{ColumnInfo, Keyed, Model};
use crate::render::quote::{ident, ident_list};
use crate::types::{Bind, Element, Id, LogicalType, Timestamp};

/// Every fixture file of a folder, read without models (Rails' `fixtures :all`). Each `*.yml` is
/// one table, named after the file.
#[derive(Clone, Debug, Default)]
pub struct FixtureFolder {
    tables: Vec<FolderTable>,
}

#[derive(Clone, Debug)]
struct FolderTable {
    table: String,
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
        disable_referential_integrity(db).await?;
        for set in order.iter().rev() {
            db.__execute(plain(&format!("DELETE FROM {}", ident(&set.table))))
                .await?;
        }
        let mut written = 0;
        for set in &order {
            let (columns, _) = &schema[set.table.as_str()];
            for row in &set.rows {
                db.__execute(insert(set, columns, row, now, db.dialect())?)
                    .await?;
                written += 1;
            }
        }
        restore_referential_integrity(db).await?;
        check_foreign_keys(db, &self.table_names()).await?;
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
    /// else by `identify(label)`.
    ///
    /// # Errors
    /// No such label in the model's file, or no such row in the database.
    pub async fn get<R, E>(&self, label: &str, db: &E) -> Result<R>
    where
        R: FixtureRecord,
        R::Model: Keyed<Key = Id<R::Model>>,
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
        let given = row
            .values
            .get(<R::Model>::KEY_COLUMN)
            .and_then(scalar_text)
            .and_then(|text| text.parse::<i64>().ok());
        <R::Model>::unscoped()
            .__in_find(Id::new(given.unwrap_or_else(|| identify(label))), db)
            .await
            .map(R::of_fixture)
    }
}

impl FolderTable {
    /// Why the reference `label` finds no row here; `None` when it does. A reference is
    /// `identify(label)`, so a row that gives its own `id` is not found by its label.
    fn missing(&self, label: &str) -> Option<String> {
        let Self { table, rows } = self;
        let id = |row: &Row| row.values.get("id").and_then(scalar_text);
        let hashes = [
            identify(label).to_string(),
            identify_uuid(label).to_string(),
        ];
        if rows.iter().any(|row| match id(row) {
            None => row.label == label,
            Some(id) => hashes.contains(&id),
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

fn insert(
    set: &FolderTable,
    columns: &[DbColumn],
    row: &Row,
    now: Timestamp,
    dialect: Dialect,
) -> Result<Statement> {
    let at = |detail: String| {
        Error::Configuration(format!("fixtures {} `{}`: {detail}", set.table, row.label))
    };
    let column = |name: &str| columns.iter().find(|c| c.name == name);
    let mut names: Vec<String> = Vec::new();
    let mut binds: Vec<Bind> = Vec::new();
    for (key, value) in &row.values {
        let value = interpolate(value, &row.label).map_err(|e| at(format!("`{key}`: {e}")))?;
        if let Some(c) = column(key) {
            binds.push(bind_of(&info(c), &value).map_err(|e| at(format!("`{key}`: {e}")))?);
            names.push(key.clone());
            continue;
        }
        let Some(id) = column(&format!("{key}_id")) else {
            return Err(at(format!(
                "`{key}` is neither a column of `{}` nor a reference (no `{key}_id`); its columns \
                 are {}",
                set.table,
                columns
                    .iter()
                    .map(|c| format!("`{}`", c.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        };
        let text = scalar_text(&value).ok_or_else(|| at(format!("`{key}` must be a label")))?;
        let label = match column(&format!("{key}_type")) {
            Some(kind) => {
                // `ann (User)`: the label and the type it points at.
                let (label, ty) = text
                    .strip_suffix(')')
                    .and_then(|t| t.rsplit_once(" ("))
                    .ok_or_else(|| at(format!("`{key}` must be `label (Type)`")))?;
                names.push(kind.name.clone());
                binds.push(Bind::Text(ty.to_string()));
                label.to_string()
            }
            None => text,
        };
        names.push(id.name.clone());
        binds.push(key_bind(id, &label));
    }
    let keys: Vec<&DbColumn> = columns.iter().filter(|c| c.primary_key).collect();
    if let [key] = keys.as_slice()
        && !names.contains(&key.name)
        && is_generated_key(key)
    {
        names.push(key.name.clone());
        binds.push(key_bind(key, &row.label));
    }
    add_stamps(columns, now, &mut names, &mut binds);
    let cols = ident_list(&names);
    let (marks, bound) = marks(columns, &names, binds, dialect);
    let sql = if names.is_empty() {
        format!("INSERT INTO {} DEFAULT VALUES", ident(&set.table))
    } else {
        format!(
            "INSERT INTO {} ({cols}) VALUES ({marks})",
            ident(&set.table)
        )
    };
    Ok(Statement::new(sql, bound))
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

/// A key Rails fills from the label: an integer or a uuid.
const fn is_generated_key(column: &DbColumn) -> bool {
    matches!(
        column.ty,
        DbColumnType::SmallInt | DbColumnType::Integer | DbColumnType::BigInt | DbColumnType::Guid
    )
}

/// The key of the row labelled `label`, as `column` stores it.
pub(super) fn key_bind(column: &DbColumn, label: &str) -> Bind {
    match column.ty {
        DbColumnType::Guid => Bind::Uuid(identify_uuid(label)),
        _ => Bind::I64(identify(label)),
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
