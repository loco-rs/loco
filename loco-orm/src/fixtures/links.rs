//! What a label of a fixture folder stands for, by the schema: the folder has no model that says
//! what type a key has.

use std::collections::BTreeMap;

use loco_orm_macros::boxed;

use super::folder::{FixtureFolder, FolderTable};
use super::{identify, identify_uuid, label_bind};
use crate::error::{Error, Result};
use crate::exec::{Dialect, Erased, Executor};
use crate::migrate::reflect::{DbColumn, DbColumnType, DbForeignKey, PgKind, Reflect};
use crate::model::naming::ModelName;
use crate::types::{Bind, LogicalType};

/// The key a label is in `column`: a uuid, the digits of a text, or an integer. `None` when the
/// column does not say, as for a `varchar(36)` of SQLite, which holds a text or a uuid.
pub(super) fn label_type(column: &DbColumn, dialect: Dialect) -> Option<LogicalType> {
    if column.array {
        return None;
    }
    let sqlite = dialect == Dialect::Sqlite;
    match column.ty {
        DbColumnType::SmallInt
        | DbColumnType::Integer
        | DbColumnType::BigInt
        | DbColumnType::Numeric => Some(LogicalType::BigInt),
        DbColumnType::Guid => Some(LogicalType::Uuid),
        // A migration's `uuid` is `char(36)` on SQLite.
        DbColumnType::Varchar if sqlite && column.limit == Some(36) => column
            .sql_type
            .trim()
            .to_ascii_lowercase()
            .starts_with("char(")
            .then_some(LogicalType::Uuid),
        DbColumnType::Varchar | DbColumnType::LongText => Some(LogicalType::Text),
        _ if column.pg_kind() == Some(PgKind::Citext) => Some(LogicalType::Text),
        _ => None,
    }
}

/// `label` as the key of type `key` that `column` stores; `None` when it has no room for one.
fn stored(column: &DbColumn, key: LogicalType, label: &str, dialect: Dialect) -> Option<Bind> {
    let digits = || identify(label).to_string();
    Some(match (label_type(column, dialect), key) {
        (Some(LogicalType::BigInt), LogicalType::Uuid) => return None,
        (Some(LogicalType::Uuid), LogicalType::Text | LogicalType::BigInt) => {
            if dialect == Dialect::Postgres {
                return None;
            }
            Bind::Text(digits())
        }
        (Some(LogicalType::Text), LogicalType::Uuid) => {
            Bind::Text(identify_uuid(label).to_string())
        }
        (Some(LogicalType::Text), _) => Bind::Text(digits()),
        (Some(LogicalType::BigInt), _) => Bind::I64(identify(label)),
        _ => label_bind(key, label),
    })
}

/// The join table an inline list of labels writes.
#[derive(Clone, Debug)]
pub(super) struct Join {
    pub(super) table: String,
    /// `(join column, column of the row)`.
    pub(super) owner: (String, String),
    target: DbForeignKey,
}

/// The tables a folder's labels point at.
pub(super) struct Links<'a> {
    db: Erased<'a>,
    folder: &'a FixtureFolder,
    columns: BTreeMap<String, Vec<DbColumn>>,
    /// The foreign keys of every table, read for the first inline list.
    keys: Option<Vec<(String, Vec<DbForeignKey>)>>,
}

impl<'a> Links<'a> {
    pub(super) const fn new(db: Erased<'a>, folder: &'a FixtureFolder) -> Self {
        Self {
            db,
            folder,
            columns: BTreeMap::new(),
            keys: None,
        }
    }

    pub(super) fn dialect(&self) -> Dialect {
        self.db.dialect()
    }

    /// The columns of `table`, read once; empty when there is no such table.
    #[boxed]
    pub(super) async fn columns(&mut self, table: &str) -> Result<&[DbColumn]> {
        if !self.columns.contains_key(table) {
            let columns = self.db.schema().columns_if_exists(table).await?;
            self.columns.insert(table.to_owned(), columns);
        }
        let columns = self.columns.get(table).map(Vec::as_slice);
        Ok(columns.unwrap_or_default())
    }

    /// The value of the reference column `id` for `label`. `kind` is the type a polymorphic one
    /// names. The error is what stops it.
    #[boxed]
    pub(super) async fn reference(
        &mut self,
        key: &str,
        id: &DbColumn,
        keys: &[DbForeignKey],
        kind: Option<&str>,
        label: &str,
    ) -> Result<Bind> {
        let name = &id.name;
        let dialect = self.db.dialect();
        let own = label_type(id, dialect);
        let target = if let Some(foreign) = keys.iter().find(|k| k.columns == [name.as_str()]) {
            self.target_type(foreign, name, own).await?
        } else if let Some(own @ (LogicalType::BigInt | LogicalType::Uuid)) = own {
            own
        } else {
            // A text holds the key of any table, so the table has to say.
            let table = ModelName::new(kind.unwrap_or(key)).plural;
            let target = self.key_type(&table).await?.ok_or_else(|| {
                Error::Configuration(format!(
                    "`{name}` is a {} with no foreign key, and no table `{table}` says what its \
                     keys are: write the column `{name}` itself",
                    id.sql_type
                ))
            })?;
            if let Some(problem) = self.folder.missing(&table, label) {
                return Err(Error::Configuration(format!("`{key}: {problem}")));
            }
            target
        };
        stored(id, target, label, dialect).ok_or_else(|| {
            Error::Configuration(format!(
                "`{name}` is a {}, which has no room for the key of the row it points at",
                id.sql_type
            ))
        })
    }

    /// The type of the key `foreign` points at; the reference's `own` when its table is not found.
    async fn target_type(
        &mut self,
        foreign: &DbForeignKey,
        name: &str,
        own: Option<LogicalType>,
    ) -> Result<LogicalType> {
        let dialect = self.db.dialect();
        let table = &foreign.to_table;
        let columns = self.columns(table).await?;
        let found = columns
            .iter()
            .find(|c| foreign.primary_keys.first() == Some(&c.name))
            .or_else(|| columns.iter().find(|c| c.primary_key));
        let kind = match found {
            Some(column) if !column.primary_key => {
                return Err(Error::Configuration(format!(
                    "`{name}` points at `{table}.{}`, which is not the primary key, and a label \
                     stands for the key: write the column `{name}` itself",
                    column.name
                )));
            }
            Some(column) => label_type(column, dialect),
            None => own,
        };
        kind.ok_or_else(|| {
            Error::Configuration(format!(
                "a label stands for a key that is an integer, a uuid or a text, and the key of \
                 `{table}` is a {}: write the column `{name}` itself",
                found.map_or("column of an unknown type", |c| c.sql_type.as_str())
            ))
        })
    }

    /// The type of the primary key of `table`, when it has one a label can be.
    async fn key_type(&mut self, table: &str) -> Result<Option<LogicalType>> {
        let dialect = self.db.dialect();
        let columns = self.columns(table).await?;
        let mut keys = columns.iter().filter(|c| c.primary_key);
        Ok(match (keys.next(), keys.next()) {
            (Some(key), None) => label_type(key, dialect),
            _ => None,
        })
    }

    /// The table between `from` and `to`: the only one with a foreign key to each.
    #[boxed]
    pub(super) async fn join(&mut self, from: &str, to: &str) -> Result<Option<Join>> {
        if self.keys.is_none() {
            let mut keys = Vec::new();
            for table in self.db.schema().tables().await? {
                let foreign = self.db.schema().foreign_keys(&table).await?;
                keys.push((table, foreign));
            }
            self.keys = Some(keys);
        }
        let only = |keys: &[DbForeignKey], table: &str| {
            let mut keys = keys
                .iter()
                .filter(|k| k.to_table == table && k.columns.len() == 1);
            keys.next().filter(|_| keys.next().is_none()).cloned()
        };
        let mut joins = self
            .keys
            .iter()
            .flatten()
            .filter(|(table, _)| table != from && table != to)
            .filter_map(|(table, keys)| {
                let (owner, target) = (only(keys, from)?, only(keys, to)?);
                Some(Join {
                    table: table.clone(),
                    owner: (owner.columns[0].clone(), owner.primary_keys[0].clone()),
                    target,
                })
            });
        Ok(joins
            .next()
            .filter(|_| from != to && joins.next().is_none()))
    }

    /// The join column that points at `label`, and its value.
    #[boxed]
    pub(super) async fn joined(&mut self, join: &Join, label: &str) -> Result<(String, Bind)> {
        let name = &join.target.columns[0];
        let columns = self.columns(&join.table).await?;
        let Some(column) = columns.iter().find(|c| c.name == *name).cloned() else {
            return Err(Error::Configuration(format!(
                "`{}` has no column `{name}`",
                join.table
            )));
        };
        if let Some(problem) = self.folder.missing(&join.target.to_table, label) {
            return Err(Error::Configuration(format!("`{problem}")));
        }
        let keys = std::slice::from_ref(&join.target);
        let bind = self.reference(name, &column, keys, None, label).await?;
        Ok((name.clone(), bind))
    }
}

impl FixtureFolder {
    /// Why `label` finds no row of the folder's `table`; `None` when it does, and when the folder
    /// has no such table.
    fn missing(&self, table: &str, label: &str) -> Option<String> {
        self.tables
            .iter()
            .find(|t| t.table == table)?
            .missing(label)
    }
}

/// The error for a table of the folder whose key a label cannot be.
pub(super) fn no_key(set: &FolderTable, key: &DbColumn) -> String {
    format!(
        "the key `{}` of `{}` is a {}, and a label stands for an integer, a uuid or a text only: \
         give the row its `{}`",
        key.name, set.table, key.sql_type, key.name
    )
}
