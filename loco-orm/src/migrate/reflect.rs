//! Runtime schema reflection (SPEC §10.7): what the database says a table looks like,
//! as typed values. `db.schema().columns("posts")` is Rails' `connection.columns`.
//!
//! This is for migrations, tests and tooling that look at a table the program did not
//! declare. It is never the source of a model's structure (that is the `#[model]`
//! struct); table and column names are therefore plain strings here, the one place
//! they are. The catalog SQL lives in `render::reflect`, the rows come back through
//! the executor like any other statement.

use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};
use crate::exec::Executor;
use crate::model::{Column, Model};
use crate::render::reflect_table::{sql, Read};
use crate::types::Bind;

/// A column's type, as the database reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DbColumnType {
    SmallInt,
    Integer,
    BigInt,
    Real,
    Double,
    Numeric,
    /// `varchar(n)` / `character varying`.
    Varchar,
    LongText,
    Boolean,
    Day,
    TimeOfDay,
    /// `timestamp` / `datetime`, without a zone.
    Moment,
    /// `timestamptz`.
    MomentTz,
    Blob,
    Guid,
    JsonPlain,
    JsonBinary,
    /// Anything else; `DbColumn::sql_type` has the declared text.
    Other,
}

/// A column default: a literal, or an expression the database evaluates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbDefault {
    /// `'hello'`, `0`, `true`: the value without quotes or a cast.
    Literal(String),
    /// `now()`, `CURRENT_TIMESTAMP`, `nextval(..)`.
    Expression(String),
}

/// One column of a table or view, in table order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbColumn {
    pub name: String,
    /// The declared type text, as the database prints it (`character varying(255)`).
    pub sql_type: String,
    pub ty: DbColumnType,
    /// `integer[]` and friends (PostgreSQL).
    pub array: bool,
    pub null: bool,
    pub default: Option<DbDefault>,
    /// `varchar(n)`'s `n`; `None` when the type has none.
    pub limit: Option<u32>,
    /// A decimal's total digits, or a timestamp's fractional digits.
    pub precision: Option<u32>,
    pub scale: Option<u32>,
    /// Part of the primary key.
    pub primary_key: bool,
    /// An identity / serial / rowid-alias column.
    pub auto_increment: bool,
    pub comment: Option<String>,
    /// A generated (computed) column.
    pub generated: bool,
}

impl DbColumn {
    /// The default as Rails' `column.default`: the literal's text, `None` for no default
    /// or for an expression.
    #[must_use]
    pub fn default_text(&self) -> Option<&str> {
        match &self.default {
            Some(DbDefault::Literal(s)) => Some(s),
            _ => None,
        }
    }

    /// The default expression's text, when it is one (`now()`).
    #[must_use]
    pub fn default_expression(&self) -> Option<&str> {
        match &self.default {
            Some(DbDefault::Expression(s)) => Some(s),
            _ => None,
        }
    }

    /// A boolean column's literal default.
    #[must_use]
    pub fn default_bool(&self) -> Option<bool> {
        self.default_text()
            .map(|d| matches!(d.to_ascii_lowercase().as_str(), "1" | "t" | "true"))
    }
}

/// One index (the primary key's is not listed), columns in key order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbIndex {
    pub name: String,
    pub table: String,
    /// Plain columns; an expression key is listed in `expressions` instead.
    pub columns: Vec<String>,
    /// Expression keys, as the database prints them.
    pub expressions: Vec<String>,
    pub unique: bool,
    /// The predicate of a partial index.
    pub where_clause: Option<String>,
    pub comment: Option<String>,
}

/// What a foreign key does when the referenced row changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbAction {
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

/// One foreign key. A composite key has several `columns`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbForeignKey {
    /// `None` on SQLite when the key is anonymous.
    pub name: Option<String>,
    pub from_table: String,
    pub to_table: String,
    pub columns: Vec<String>,
    pub primary_keys: Vec<String>,
    pub on_delete: DbAction,
    pub on_update: DbAction,
    pub deferrable: bool,
    pub initially_deferred: bool,
    /// `false` for a key added `NOT VALID` (PostgreSQL).
    pub validated: bool,
}

impl DbForeignKey {
    /// The single column of a one-column key.
    #[must_use]
    pub fn column(&self) -> &str {
        self.columns.first().map_or("", String::as_str)
    }
}

/// One `CHECK` constraint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbCheck {
    pub name: Option<String>,
    pub table: String,
    /// The expression without the outer parentheses.
    pub expression: String,
    pub validated: bool,
}

/// One `UNIQUE` constraint (PostgreSQL; SQLite's are indexes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbUnique {
    pub name: String,
    pub table: String,
    pub columns: Vec<String>,
    pub deferrable: bool,
    pub initially_deferred: bool,
    /// `UNIQUE NULLS NOT DISTINCT` (PostgreSQL 15+): a null is equal to another null.
    pub nulls_not_distinct: bool,
}

/// The reader behind `db.schema()`.
pub struct SchemaReader<'e, E: Executor> {
    exec: &'e E,
}

/// `db.schema()` on any executor: a pool, a transaction, a connection.
pub trait Reflect: Executor + Sized {
    /// Read the live schema.
    fn schema(&self) -> SchemaReader<'_, Self> {
        SchemaReader { exec: self }
    }
}

impl<E: Executor> Reflect for E {}

fn text(s: &str) -> Bind {
    Bind::Text(s.to_owned())
}

impl<E: Executor> SchemaReader<'_, E> {
    async fn rows(&self, read: Read, binds: &[&str]) -> Result<Vec<crate::driver::Row>> {
        let dialect = self.exec.dialect();
        let Some(text_sql) = sql(dialect, read) else {
            return Err(Error::Unsupported {
                feature: "schema reflection of this kind",
                dialect,
            });
        };
        self.exec
            .__fetch(Statement {
                sql: text_sql.to_owned(),
                binds: binds.iter().map(|b| text(b)).collect(),
                // The catalog is read live: a cached answer would hide a migration.
                skip_cache: true,
                reports: Vec::new(),
            })
            .await
    }

    /// Every table, by name.
    pub async fn tables(&self) -> Result<Vec<String>> {
        self.names(Read::Tables).await
    }

    /// Every view, by name.
    pub async fn views(&self) -> Result<Vec<String>> {
        self.names(Read::Views).await
    }

    async fn names(&self, read: Read) -> Result<Vec<String>> {
        self.rows(read, &[])
            .await?
            .iter()
            .map(|r| Ok(r.get_string(0)?.unwrap_or_default()))
            .collect()
    }

    /// Rails' `table_exists?`.
    pub async fn table_exists(&self, table: &str) -> Result<bool> {
        Ok(!self.rows(Read::HasTable, &[table]).await?.is_empty())
    }

    /// Rails' `view_exists?`.
    pub async fn view_exists(&self, view: &str) -> Result<bool> {
        Ok(!self.rows(Read::HasView, &[view]).await?.is_empty())
    }

    /// Rails' `data_source_exists?`: a table or a view.
    pub async fn data_source_exists(&self, name: &str) -> Result<bool> {
        Ok(self.table_exists(name).await? || self.view_exists(name).await?)
    }

    /// Rails' `data_sources`: tables then views.
    pub async fn data_sources(&self) -> Result<Vec<String>> {
        let mut all = self.tables().await?;
        all.extend(self.views().await?);
        Ok(all)
    }

    /// Rails' `connection.columns(table)`, in table order. Empty for an unknown table.
    pub async fn columns(&self, table: &str) -> Result<Vec<DbColumn>> {
        let rows = self.rows(Read::Columns, &[table]).await?;
        self.decode_columns(&rows)
    }

    fn decode_columns(&self, rows: &[crate::driver::Row]) -> Result<Vec<DbColumn>> {
        let mut out = Vec::with_capacity(rows.len());
        if self.exec.dialect() == Dialect::Postgres {
            for r in rows {
                let identity = r.get_string(5)?.unwrap_or_default();
                let default = r.get_string(3)?;
                let mut c = column_of(
                    r.get_string(0)?.unwrap_or_default(),
                    &r.get_string(1)?.unwrap_or_default(),
                    r.get_i64(2)?.unwrap_or(0) == 0,
                    default.as_deref(),
                );
                c.comment = r.get_string(4)?.filter(|s| !s.trim().is_empty());
                c.primary_key = r.get_bool(7)?.unwrap_or(false);
                c.auto_increment = !identity.is_empty()
                    || c.default_expression()
                        .is_some_and(|e| e.starts_with("nextval("));
                c.generated = !r.get_string(6)?.unwrap_or_default().is_empty();
                if !identity.is_empty() {
                    c.default = None;
                }
                out.push(c);
            }
        } else {
            for r in rows {
                if r.get_i64(5)?.unwrap_or(0) == 1 {
                    continue; // a hidden column of a virtual table
                }
                let mut c = column_of(
                    r.get_string(0)?.unwrap_or_default(),
                    &r.get_string(1)?.unwrap_or_default(),
                    r.get_i64(2)?.unwrap_or(0) == 0,
                    r.get_string(3)?.as_deref(),
                );
                c.primary_key = r.get_i64(4)?.unwrap_or(0) > 0;
                c.auto_increment = c.primary_key
                    && r.get_i64(6)?.unwrap_or(0) == 1
                    && c.sql_type.eq_ignore_ascii_case("integer");
                c.generated = r.get_i64(5)?.unwrap_or(0) >= 2;
                out.push(c);
            }
        }
        Ok(out)
    }

    /// One column of a table (one targeted query).
    pub async fn column(&self, table: &str, name: &str) -> Result<Option<DbColumn>> {
        let rows = self.rows(Read::OneColumn, &[table, name]).await?;
        Ok(self.decode_columns(&rows)?.into_iter().next())
    }

    /// Rails' `column_exists?(table, column)`.
    pub async fn column_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self.column(table, name).await?.is_some())
    }

    /// The primary key's columns in key order; empty for a table or view without one.
    pub async fn primary_key(&self, table: &str) -> Result<Vec<String>> {
        self.names_for(Read::PrimaryKey, table).await
    }

    async fn names_for(&self, read: Read, table: &str) -> Result<Vec<String>> {
        self.rows(read, &[table])
            .await?
            .iter()
            .map(|r| Ok(r.get_string(0)?.unwrap_or_default()))
            .collect()
    }

    /// Rails' `indexes(table)`, in name order.
    pub async fn indexes(&self, table: &str) -> Result<Vec<DbIndex>> {
        let postgres = self.exec.dialect() == Dialect::Postgres;
        let mut out: Vec<DbIndex> = Vec::new();
        for r in self.rows(Read::Indexes, &[table]).await? {
            let name = r.get_string(0)?.unwrap_or_default();
            if out.last().is_none_or(|i| i.name != name) {
                let (unique, where_clause, comment) = if postgres {
                    (
                        r.get_bool(1)?.unwrap_or(false),
                        r.get_string(2)?,
                        r.get_string(4)?,
                    )
                } else {
                    let ddl = r.get_string(4)?.unwrap_or_default();
                    (
                        r.get_i64(1)?.unwrap_or(0) == 1,
                        ddl.to_ascii_uppercase()
                            .rfind(" WHERE ")
                            .map(|at| ddl[at + 7..].trim().to_owned()),
                        None,
                    )
                };
                out.push(DbIndex {
                    name: name.clone(),
                    table: table.to_owned(),
                    columns: Vec::new(),
                    expressions: Vec::new(),
                    unique,
                    where_clause,
                    comment,
                });
            }
            // SQLite names no column for an expression key, so there is nothing to list.
            if let (Some(key), Some(last)) = (r.get_string(3)?, out.last_mut()) {
                if key.contains(['(', ' ']) {
                    last.expressions.push(key);
                } else {
                    last.columns.push(key.trim_matches('"').to_owned());
                }
            }
        }
        Ok(out)
    }

    /// One index by name.
    pub async fn index_named(&self, table: &str, name: &str) -> Result<Option<DbIndex>> {
        Ok(self
            .indexes(table)
            .await?
            .into_iter()
            .find(|i| i.name == name))
    }

    /// Rails' `index_exists?(table, columns)`: an index on exactly these columns.
    pub async fn index_exists(&self, table: &str, columns: &[&str]) -> Result<bool> {
        let keys = columns.join(",");
        Ok(!self
            .rows(Read::HasIndexOn, &[table, &keys])
            .await?
            .is_empty())
    }

    /// Rails' `index_name_exists?`.
    pub async fn index_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(!self.rows(Read::HasIndex, &[table, name]).await?.is_empty())
    }

    /// Rails' `foreign_keys(table)`: one entry per key, in name order (PostgreSQL) or
    /// newest first (SQLite).
    pub async fn foreign_keys(&self, table: &str) -> Result<Vec<DbForeignKey>> {
        let postgres = self.exec.dialect() == Dialect::Postgres;
        let mut out: Vec<DbForeignKey> = Vec::new();
        let ddl = if postgres {
            String::new()
        } else {
            self.rows(Read::TableSql, &[table])
                .await?
                .first()
                .map(|r| r.get_string(0))
                .transpose()?
                .flatten()
                .unwrap_or_default()
        };
        let mut last_id = None;
        for r in self.rows(Read::ForeignKeys, &[table]).await? {
            if postgres {
                let name = r.get_string(0)?.unwrap_or_default();
                let (from, to) = (
                    r.get_string(2)?.unwrap_or_default(),
                    r.get_string(3)?.unwrap_or_default(),
                );
                if let Some(k) = out.last_mut().filter(|k| k.name.as_deref() == Some(&name)) {
                    k.columns.push(from);
                    k.primary_keys.push(to);
                    continue;
                }
                out.push(DbForeignKey {
                    name: Some(name),
                    from_table: table.to_owned(),
                    to_table: r.get_string(1)?.unwrap_or_default(),
                    columns: vec![from],
                    primary_keys: vec![to],
                    on_update: pg_action(&r.get_string(4)?.unwrap_or_default()),
                    on_delete: pg_action(&r.get_string(5)?.unwrap_or_default()),
                    deferrable: r.get_bool(6)?.unwrap_or(false),
                    initially_deferred: r.get_bool(7)?.unwrap_or(false),
                    validated: r.get_bool(8)?.unwrap_or(true),
                });
            } else {
                let id = r.get_i64(0)?.unwrap_or(0);
                let (from, to) = (
                    r.get_string(2)?.unwrap_or_default(),
                    r.get_string(3)?.unwrap_or_default(),
                );
                if last_id == Some(id) {
                    if let Some(k) = out.last_mut() {
                        k.columns.push(from);
                        k.primary_keys.push(to);
                    }
                    continue;
                }
                last_id = Some(id);
                let (name, deferrable, deferred) = sqlite_fk_meta(&ddl, &from);
                out.push(DbForeignKey {
                    name,
                    from_table: table.to_owned(),
                    to_table: r.get_string(1)?.unwrap_or_default(),
                    columns: vec![from],
                    primary_keys: vec![to],
                    on_update: sqlite_action(&r.get_string(4)?.unwrap_or_default()),
                    on_delete: sqlite_action(&r.get_string(5)?.unwrap_or_default()),
                    deferrable,
                    initially_deferred: deferred,
                    validated: true,
                });
            }
        }
        Ok(out)
    }

    /// Rails' `foreign_key_exists?(from, to)`: any key from `table` to `to_table`.
    pub async fn foreign_key_exists(&self, table: &str, to_table: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.to_table == to_table))
    }

    /// Rails' `foreign_key_exists?(from, column: ..)`.
    pub async fn foreign_key_exists_on(&self, table: &str, column: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.columns.len() == 1 && k.column() == column))
    }

    /// Rails' `foreign_key_exists?(from, name: ..)`.
    pub async fn foreign_key_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self
            .foreign_keys(table)
            .await?
            .iter()
            .any(|k| k.name.as_deref() == Some(name)))
    }

    // ---- typed forms: the table is a model, the column a typed column constant ----------
    //
    // The `&str` forms above are for tables only a migration knows; for a table the program
    // declares, name the model and column and the compiler checks the spelling.

    /// `columns(M::TABLE)`.
    pub async fn columns_of<M: Model>(&self) -> Result<Vec<DbColumn>> {
        self.columns(M::TABLE).await
    }

    /// `indexes(M::TABLE)`.
    pub async fn indexes_of<M: Model>(&self) -> Result<Vec<DbIndex>> {
        self.indexes(M::TABLE).await
    }

    /// `foreign_keys(M::TABLE)`.
    pub async fn foreign_keys_of<M: Model>(&self) -> Result<Vec<DbForeignKey>> {
        self.foreign_keys(M::TABLE).await
    }

    /// `check_constraints(M::TABLE)`.
    pub async fn check_constraints_of<M: Model>(&self) -> Result<Vec<DbCheck>> {
        self.check_constraints(M::TABLE).await
    }

    /// `primary_key(M::TABLE)`.
    pub async fn primary_key_of<M: Model>(&self) -> Result<Vec<String>> {
        self.primary_key(M::TABLE).await
    }

    /// `table_exists(M::TABLE)`.
    pub async fn table_exists_of<M: Model>(&self) -> Result<bool> {
        self.table_exists(M::TABLE).await
    }

    /// The live column behind a typed column: `schema.column_of(Post::title)`.
    pub async fn column_of<C: Column>(&self, _column: C) -> Result<Option<DbColumn>> {
        self.column(<C::Model as Model>::TABLE, C::NAME).await
    }

    /// `column_exists?(M.table, col)`.
    pub async fn column_exists_of<C: Column>(&self, column: C) -> Result<bool> {
        Ok(self.column_of(column).await?.is_some())
    }

    /// An index on exactly this one column.
    pub async fn index_exists_of<C: Column>(&self, _column: C) -> Result<bool> {
        self.index_exists(<C::Model as Model>::TABLE, &[C::NAME])
            .await
    }

    /// A foreign key on this one column.
    pub async fn foreign_key_exists_of<C: Column>(&self, _column: C) -> Result<bool> {
        self.foreign_key_exists_on(<C::Model as Model>::TABLE, C::NAME)
            .await
    }

    /// Rails' `check_constraints(table)`.
    pub async fn check_constraints(&self, table: &str) -> Result<Vec<DbCheck>> {
        if self.exec.dialect() != Dialect::Postgres {
            let ddl = self
                .rows(Read::TableSql, &[table])
                .await?
                .first()
                .map(|r| r.get_string(0))
                .transpose()?
                .flatten()
                .unwrap_or_default();
            return Ok(sqlite_checks(&ddl, table));
        }
        let mut out = Vec::new();
        for r in self.rows(Read::Checks, &[table]).await? {
            let def = r.get_string(1)?.unwrap_or_default();
            let body = def.strip_prefix("CHECK ").unwrap_or(&def);
            let body = body.split(" NOT VALID").next().unwrap_or(body);
            out.push(DbCheck {
                name: r.get_string(0)?,
                table: table.to_owned(),
                expression: strip_parens(body).to_owned(),
                validated: r.get_bool(2)?.unwrap_or(true),
            });
        }
        Ok(out)
    }

    /// Rails' `check_constraint_exists?(table, name:)`.
    pub async fn check_constraint_name_exists(&self, table: &str, name: &str) -> Result<bool> {
        Ok(self
            .check_constraints(table)
            .await?
            .iter()
            .any(|c| c.name.as_deref() == Some(name)))
    }

    /// Rails' `unique_constraints(table)` (PostgreSQL).
    pub async fn unique_constraints(&self, table: &str) -> Result<Vec<DbUnique>> {
        let mut out: Vec<DbUnique> = Vec::new();
        for r in self.rows(Read::Uniques, &[table]).await? {
            let name = r.get_string(0)?.unwrap_or_default();
            let column = r.get_string(1)?.unwrap_or_default();
            if let Some(u) = out.last_mut().filter(|u| u.name == name) {
                u.columns.push(column);
                continue;
            }
            out.push(DbUnique {
                name,
                table: table.to_owned(),
                columns: vec![column],
                deferrable: r.get_bool(2)?.unwrap_or(false),
                initially_deferred: r.get_bool(3)?.unwrap_or(false),
                nulls_not_distinct: r.get_bool(4)?.unwrap_or(false),
            });
        }
        Ok(out)
    }
}

fn strip_parens(mut s: &str) -> &str {
    s = s.trim();
    while s.starts_with('(') && s.ends_with(')') && balanced(&s[1..s.len() - 1]) {
        s = s[1..s.len() - 1].trim();
    }
    s
}

fn balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

fn pg_action(code: &str) -> DbAction {
    match code {
        "r" => DbAction::Restrict,
        "c" => DbAction::Cascade,
        "n" => DbAction::SetNull,
        "d" => DbAction::SetDefault,
        _ => DbAction::NoAction,
    }
}

fn sqlite_action(raw: &str) -> DbAction {
    match raw.to_ascii_uppercase().as_str() {
        "RESTRICT" => DbAction::Restrict,
        "CASCADE" => DbAction::Cascade,
        "SET NULL" => DbAction::SetNull,
        "SET DEFAULT" => DbAction::SetDefault,
        _ => DbAction::NoAction,
    }
}

/// The name and deferrability of the foreign key on `column`, from the table's DDL.
fn sqlite_fk_meta(ddl: &str, column: &str) -> (Option<String>, bool, bool) {
    let upper = ddl.to_ascii_uppercase();
    let marker = format!("FOREIGN KEY (\"{}\"", column.to_ascii_uppercase());
    let Some(at) = upper.find(&marker) else {
        return (None, false, false);
    };
    let name = constraint_name(ddl, &upper, at);
    let tail = &upper[at..];
    let end = tail.find("FOREIGN KEY (\"").map_or(tail.len(), |_| {
        tail[1..]
            .find("FOREIGN KEY (\"")
            .map_or(tail.len(), |n| n + 1)
    });
    let tail = &tail[..end];
    let deferrable = tail.contains("DEFERRABLE") && !tail.contains("NOT DEFERRABLE");
    (
        name,
        deferrable,
        deferrable && tail.contains("INITIALLY DEFERRED"),
    )
}

fn sqlite_checks(ddl: &str, table: &str) -> Vec<DbCheck> {
    let upper = ddl.to_ascii_uppercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = upper[from..].find("CHECK") {
        let at = from + rel;
        let after = &upper[at + 5..];
        let gap = after.len() - after.trim_start().len();
        let word_start = upper[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        if !word_start || !after[gap..].starts_with('(') {
            from = at + 5;
            continue; // `CHECK` inside a name or a string, not a constraint
        }
        let open = at + 5 + gap;
        let mut depth = 0i32;
        let mut quoted = false;
        let mut close = None;
        for (i, c) in ddl[open..].char_indices() {
            match c {
                '\'' => quoted = !quoted,
                '(' if !quoted => depth += 1,
                ')' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else { break };
        let name = constraint_name(ddl, &upper, at);
        out.push(DbCheck {
            name,
            table: table.to_owned(),
            expression: strip_parens(&ddl[open + 1..close]).to_owned(),
            validated: true,
        });
        from = close;
    }
    out
}

fn column_of(name: String, sql_type: &str, null: bool, default: Option<&str>) -> DbColumn {
    let lower = sql_type.trim().to_ascii_lowercase();
    let array = lower.ends_with("[]");
    let base = lower.trim_end_matches("[]");
    let (head, args) = match base.find('(') {
        Some(open) => {
            let close = base.rfind(')').unwrap_or(base.len());
            let tail = base[close + 1..].trim();
            let args: Vec<u32> = base[open + 1..close]
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (
                format!(
                    "{}{}",
                    base[..open].trim(),
                    if tail.is_empty() {
                        String::new()
                    } else {
                        format!(" {tail}")
                    }
                ),
                args,
            )
        }
        None => (base.trim().to_owned(), Vec::new()),
    };
    let (ty, limit, precision, scale) = match head.as_str() {
        "smallint" | "int2" => (DbColumnType::SmallInt, None, None, None),
        "integer" | "int" | "int4" | "mediumint" => (DbColumnType::Integer, None, None, None),
        "bigint" | "int8" => (DbColumnType::BigInt, None, None, None),
        "real" | "float4" | "float" if args.is_empty() => (DbColumnType::Real, None, None, None),
        "double precision" | "double" | "float8" => (DbColumnType::Double, None, None, None),
        "numeric" | "decimal" => (
            DbColumnType::Numeric,
            None,
            args.first().copied(),
            args.get(1).copied(),
        ),
        "character varying" | "varchar" | "character" | "char" | "nvarchar"
        | "varying character" => (DbColumnType::Varchar, args.first().copied(), None, None),
        "text" | "clob" => (DbColumnType::LongText, None, None, None),
        "boolean" | "bool" => (DbColumnType::Boolean, None, None, None),
        "date" => (DbColumnType::Day, None, None, None),
        "time" | "time without time zone" => {
            (DbColumnType::TimeOfDay, None, args.first().copied(), None)
        }
        "datetime" | "timestamp" | "timestamp without time zone" => {
            (DbColumnType::Moment, None, args.first().copied(), None)
        }
        "timestamptz" | "timestamp with time zone" => {
            (DbColumnType::MomentTz, None, args.first().copied(), None)
        }
        "bytea" | "blob" | "binary" | "varbinary" => {
            (DbColumnType::Blob, args.first().copied(), None, None)
        }
        "uuid" => (DbColumnType::Guid, None, None, None),
        "json" => (DbColumnType::JsonPlain, None, None, None),
        "jsonb" => (DbColumnType::JsonBinary, None, None, None),
        _ => (DbColumnType::Other, None, None, None),
    };
    DbColumn {
        name,
        sql_type: sql_type.to_owned(),
        ty,
        array,
        null,
        default: default.and_then(|d| parse_default(d, ty == DbColumnType::Blob)),
        limit,
        precision,
        scale,
        primary_key: false,
        auto_increment: false,
        comment: None,
        generated: false,
    }
}

/// The bytes of a hex string, read as text (a binary default is a string in Rails too).
fn hex_text(h: &str) -> Option<String> {
    if h.is_empty() || h.len() % 2 != 0 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes: Vec<u8> = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16))
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Rails' `column.default`: the literal without quotes or a cast. A `binary` column's
/// default is printed as hex (`x'..'` on SQLite, `'\x..'::bytea` on PostgreSQL); it reads
/// back as the bytes' text.
fn parse_default(raw: &str, binary: bool) -> Option<DbDefault> {
    let mut s = raw.trim();
    while let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        if !balanced(inner) {
            break;
        }
        s = inner.trim();
    }
    let mut cast_free = s;
    if let Some(at) = s.rfind("::") {
        if !s[at..].contains('\'') && s.starts_with('\'') {
            cast_free = &s[..at];
        } else if !s[at..].contains('\'') && !s.contains('(') {
            cast_free = &s[..at];
        }
    }
    let s = cast_free.trim();
    if s.eq_ignore_ascii_case("null") {
        return None;
    }
    if binary {
        let hex = s
            .strip_prefix("x'")
            .or_else(|| s.strip_prefix("X'"))
            .or_else(|| s.strip_prefix("'\\x"))
            .and_then(|x| x.strip_suffix('\''));
        if let Some(text) = hex.and_then(hex_text) {
            return Some(DbDefault::Literal(text));
        }
    }
    if let Some(q) = s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
        return Some(DbDefault::Literal(q.replace("''", "'")));
    }
    let literal = s.parse::<f64>().is_ok()
        || s.eq_ignore_ascii_case("true")
        || s.eq_ignore_ascii_case("false");
    Some(if literal {
        DbDefault::Literal(s.to_owned())
    } else {
        DbDefault::Expression(s.to_owned())
    })
}

/// The name in `CONSTRAINT <name>` directly before `at`, quoted or bare.
fn constraint_name(ddl: &str, upper: &str, at: usize) -> Option<String> {
    let c = upper[..at].rfind("CONSTRAINT ")?;
    let rest = ddl[c + 11..at].trim();
    if rest.is_empty() || rest.contains(',') {
        return None;
    }
    Some(rest.trim_matches(|ch| ch == '"' || ch == '`').to_owned())
}
