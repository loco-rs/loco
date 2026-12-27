//! Rails' SQLite `copy_table(from, to, options)`: a new table with the columns, defaults, keys and
//! indexes of an existing one, and its rows. The adapter keeps it private and its table rebuild
//! (`alter_table`) is built on it; here it is a method of the schema reader for the one place a
//! caller wants the copy itself (a scratch copy, a column renamed on the way).

use loco_orm_macros::boxed;

use crate::ast::ddl::{DdlOp, Presence};
use crate::error::{Dialect, Error, Result};
use crate::exec::{Erased, Executor};
use crate::render::ddl::{quote, quote_table, render};

use super::live::{read, text_stmt};

/// The options of `copy_table`.
#[derive(Clone, Debug, Default)]
pub struct CopyTable {
    /// `temporary: true`: `CREATE TEMPORARY TABLE`.
    pub temporary: bool,
    /// `force: true`: drop `to` first when it exists.
    pub force: bool,
    /// `rename: { "name" => "person_name" }`: a column copied under another name.
    pub rename: Vec<(String, String)>,
}

impl CopyTable {
    /// `temporary: true`.
    #[must_use]
    pub const fn temporary(mut self) -> Self {
        self.temporary = true;
        self
    }

    /// `force: true`.
    #[must_use]
    pub const fn force(mut self) -> Self {
        self.force = true;
        self
    }

    /// Copy column `from` as `to`.
    #[must_use]
    pub fn rename(mut self, from: &str, to: &str) -> Self {
        self.rename.push((from.to_owned(), to.to_owned()));
        self
    }

    fn renamed<'a>(&'a self, column: &'a str) -> &'a str {
        self.rename
            .iter()
            .find(|(from, _)| from == column)
            .map_or(column, |(_, to)| to.as_str())
    }
}

/// Copy `from` to `to` (SQLite): the definition read from the database, then `INSERT .. SELECT`
/// of every column that is not generated.
///
/// # Errors
/// `Error::Unsupported` on PostgreSQL; `Error::Configuration` when `from` does not exist; the
/// database's error when `to` already exists and `force` is not set.
#[boxed]
pub(super) async fn copy_table(
    exec: Erased<'_>,
    from: &str,
    to: &str,
    options: &CopyTable,
) -> Result<()> {
    if exec.dialect() != Dialect::Sqlite {
        return Err(Error::Unsupported {
            feature: "copy_table",
            dialect: exec.dialect(),
        });
    }
    let Some(live) = read(exec, from, true, &[]).await? else {
        return Err(Error::Configuration(format!(
            "copy_table: no table `{from}`"
        )));
    };
    let mut def = live.def;
    def.name = to.to_owned();
    def.temporary = options.temporary;
    let copied: Vec<(String, String)> = def
        .columns
        .iter()
        .filter(|c| c.generated.is_none())
        .map(|c| (c.name.clone(), options.renamed(&c.name).to_owned()))
        .collect();
    for column in &mut def.columns {
        column.name = options.renamed(&column.name).to_owned();
    }
    for key in &mut def.primary_key {
        *key = options.renamed(key).to_owned();
    }
    for fk in &mut def.foreign_keys {
        for column in &mut fk.columns {
            *column = options.renamed(column).to_owned();
        }
    }
    let mut indexes = live.indexes;
    for index in &mut indexes {
        // An index name is the table's: `idx_<from>` copies as `idx_<from>_<to>`.
        index.name = format!("{}_{to}", index.name);
        to.clone_into(&mut index.table);
        for column in &mut index.columns {
            *column = options.renamed(column).to_owned();
        }
    }
    let mut statements = Vec::new();
    if options.force {
        statements.push(format!("DROP TABLE IF EXISTS {}", quote_table(to)));
    }
    statements.extend(render(
        &DdlOp::CreateTable {
            def,
            indexes,
            cond: Presence::default(),
        },
        Dialect::Sqlite,
    )?);
    if !copied.is_empty() {
        let into: Vec<String> = copied.iter().map(|(_, new)| quote(new)).collect();
        let select: Vec<String> = copied.iter().map(|(old, _)| quote(old)).collect();
        statements.push(format!(
            "INSERT INTO {} ({}) SELECT {} FROM {}",
            quote_table(to),
            into.join(", "),
            select.join(", "),
            quote_table(from)
        ));
    }
    for sql in statements {
        exec.__execute(text_stmt(&sql, Vec::new())).await?;
    }
    Ok(())
}
