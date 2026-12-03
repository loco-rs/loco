//! What the migrations have built so far, replayed from their recorded operations.
//! SQLite needs it to rebuild a table (§10.6): the new table is the old definition
//! with the change applied, and the old definition is only known from the migrations.

use std::collections::BTreeMap;

use crate::ast::ddl::{ColType, ColumnDef, DdlOp, IndexDef, TableDef};
use crate::error::{Dialect, Error, Result};

#[derive(Clone, Debug)]
struct Table {
    def: TableDef,
    indexes: Vec<IndexDef>,
    /// Changed by `execute()`: its definition is no longer known.
    tainted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    tables: BTreeMap<String, Table>,
    enums: BTreeMap<String, Vec<String>>,
    views: BTreeMap<String, String>,
}

const fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// True when `word` appears in `text` as a whole identifier.
pub fn mentions(text: &str, word: &str) -> bool {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = start == 0 || !is_word_byte(bytes[start - 1]);
        let after = end >= bytes.len() || !is_word_byte(bytes[end]);
        if before && after {
            return true;
        }
        from = start + word.len().max(1);
        if from > text.len() {
            break;
        }
    }
    false
}

/// Replace whole-identifier occurrences of `from` in `text`.
fn replace_word(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from_at = 0;
    while let Some(at) = text[from_at..].find(from) {
        let start = from_at + at;
        let end = start + from.len();
        let before = start == 0 || !is_word_byte(bytes[start - 1]);
        let after = end >= bytes.len() || !is_word_byte(bytes[end]);
        if before && after {
            out.push_str(&text[last..start]);
            out.push_str(to);
            last = end;
        }
        from_at = end;
    }
    out.push_str(&text[last..]);
    out
}

fn rename_in(list: &mut [String], from: &str, to: &str) {
    for name in list.iter_mut().filter(|n| *n == from) {
        to.clone_into(name);
    }
}

fn ddl_like(sql: &str) -> bool {
    let upper = sql.to_ascii_uppercase();
    ["ALTER ", "CREATE ", "DROP "]
        .iter()
        .any(|verb| upper.contains(verb))
}

impl Catalog {
    fn table_mut(&mut self, name: &str) -> Option<&mut Table> {
        self.tables.get_mut(name)
    }

    /// Record one operation's effect.
    #[allow(clippy::too_many_lines)]
    pub fn apply(&mut self, op: &DdlOp) {
        match op {
            DdlOp::CreateTable { def, indexes } | DdlOp::Rebuild { def, indexes, .. } => {
                self.tables.insert(
                    def.name.clone(),
                    Table {
                        def: def.clone(),
                        indexes: indexes.clone(),
                        tainted: false,
                    },
                );
            }
            DdlOp::DropTable { name } => {
                self.tables.remove(name);
            }
            DdlOp::RenameTable { from, to } => {
                if let Some(mut table) = self.tables.remove(from) {
                    to.clone_into(&mut table.def.name);
                    for index in &mut table.indexes {
                        to.clone_into(&mut index.table);
                    }
                    for fk in &mut table.def.foreign_keys {
                        to.clone_into(&mut fk.table);
                    }
                    self.tables.insert(to.clone(), table);
                }
                for table in self.tables.values_mut() {
                    for fk in &mut table.def.foreign_keys {
                        if fk.ref_table == *from {
                            to.clone_into(&mut fk.ref_table);
                        }
                    }
                }
            }
            DdlOp::AddColumn { table, column } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.columns.push(column.clone());
                }
            }
            DdlOp::RemoveColumn { table, name } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.columns.retain(|c| c.name != *name);
                    t.def.primary_key.retain(|c| c != name);
                    t.def.foreign_keys.retain(|fk| !fk.columns.contains(name));
                    t.def.checks.retain(|check| !mentions(&check.sql, name));
                    t.indexes.retain(|index| {
                        !index.columns.contains(name)
                            && !index
                                .expression
                                .as_deref()
                                .is_some_and(|e| mentions(e, name))
                    });
                }
            }
            DdlOp::RenameColumn { table, from, to } => {
                if let Some(t) = self.table_mut(table) {
                    for column in &mut t.def.columns {
                        if column.name == *from {
                            to.clone_into(&mut column.name);
                        }
                        if let Some(check) = &mut column.check {
                            *check = replace_word(check, from, to);
                        }
                        if let Some(generated) = &mut column.generated {
                            *generated = replace_word(generated, from, to);
                        }
                    }
                    rename_in(&mut t.def.primary_key, from, to);
                    for fk in &mut t.def.foreign_keys {
                        rename_in(&mut fk.columns, from, to);
                    }
                    for check in &mut t.def.checks {
                        check.sql = replace_word(&check.sql, from, to);
                    }
                    for index in &mut t.indexes {
                        rename_in(&mut index.columns, from, to);
                        rename_in(&mut index.desc, from, to);
                        for (column, _) in &mut index.lengths {
                            if column == from {
                                to.clone_into(column);
                            }
                        }
                        if let Some(e) = &mut index.expression {
                            *e = replace_word(e, from, to);
                        }
                        if let Some(w) = &mut index.where_ {
                            *w = replace_word(w, from, to);
                        }
                    }
                }
                for t in self.tables.values_mut() {
                    for fk in &mut t.def.foreign_keys {
                        if fk.ref_table == *table {
                            rename_in(&mut fk.ref_columns, from, to);
                        }
                    }
                }
            }
            DdlOp::ChangeColumn { table, column } => {
                if let Some(t) = self.table_mut(table)
                    && let Some(old) = t.def.columns.iter_mut().find(|c| c.name == column.name)
                {
                    *old = column.clone();
                }
            }
            DdlOp::ChangeNull {
                table,
                column,
                null,
            } => {
                if let Some(c) = self
                    .table_mut(table)
                    .and_then(|t| t.def.columns.iter_mut().find(|c| c.name == *column))
                {
                    c.null = *null;
                }
            }
            DdlOp::ChangeDefault { table, column, to } => {
                if let Some(c) = self
                    .table_mut(table)
                    .and_then(|t| t.def.columns.iter_mut().find(|c| c.name == *column))
                {
                    c.default.clone_from(to);
                }
            }
            DdlOp::Backfill { .. } => {}
            DdlOp::AddIndex(index) => {
                if let Some(t) = self.table_mut(&index.table) {
                    t.indexes.push(index.clone());
                }
            }
            DdlOp::RemoveIndex(index) => {
                if let Some(t) = self.table_mut(&index.table) {
                    t.indexes.retain(|i| i.name != index.name);
                }
            }
            DdlOp::AddForeignKey(fk) => {
                if let Some(t) = self.table_mut(&fk.table) {
                    t.def.foreign_keys.push(fk.clone());
                }
            }
            DdlOp::RemoveForeignKey(fk) => {
                if let Some(t) = self.table_mut(&fk.table) {
                    t.def.foreign_keys.retain(|f| f.name != fk.name);
                }
            }
            DdlOp::AddCheck { table, check } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.checks.push(check.clone());
                }
            }
            DdlOp::RemoveCheck { table, check } => {
                if let Some(t) = self.table_mut(table) {
                    t.def.checks.retain(|c| c.name != check.name);
                }
            }
            DdlOp::CreateEnum { name, values } => {
                self.enums.insert(name.clone(), values.clone());
            }
            DdlOp::DropEnum { name } => {
                self.enums.remove(name);
            }
            DdlOp::AddEnumValue { name, value } => {
                if let Some(values) = self.enums.get_mut(name) {
                    values.push(value.clone());
                }
            }
            DdlOp::CreateView { name, sql } => {
                self.views.insert(name.clone(), sql.clone());
            }
            DdlOp::DropView { name } => {
                self.views.remove(name);
            }
            DdlOp::Execute(sql) => {
                if ddl_like(sql) {
                    for (name, table) in &mut self.tables {
                        if mentions(sql, name) {
                            table.tainted = true;
                        }
                    }
                }
            }
        }
    }

    /// The operation as the dialect runs it, recorded into the catalog. On SQLite an
    /// operation `ALTER TABLE` cannot do becomes a table rebuild (§10.6).
    pub fn resolve(&mut self, op: &DdlOp, dialect: Dialect) -> Result<Vec<DdlOp>> {
        if dialect != Dialect::Sqlite {
            self.apply(op);
            return Ok(vec![op.clone()]);
        }
        let rebuild_table = match op {
            DdlOp::AddColumn { table, column } if !sqlite_can_add(column) => Some(table),
            DdlOp::RemoveColumn { table, .. }
            | DdlOp::ChangeColumn { table, .. }
            | DdlOp::ChangeNull { table, .. }
            | DdlOp::ChangeDefault { table, .. }
            | DdlOp::AddCheck { table, .. }
            | DdlOp::RemoveCheck { table, .. } => Some(table),
            DdlOp::AddForeignKey(fk) | DdlOp::RemoveForeignKey(fk) => Some(&fk.table),
            _ => None,
        };
        if let Some(table) = rebuild_table {
            let table = table.clone();
            let before = self.known(&table)?.def.clone();
            self.apply(op);
            return self.rebuild(&table, &before);
        }
        if let DdlOp::AddEnumValue { name, .. } = op {
            self.apply(op);
            let users: Vec<(String, TableDef)> = self
                .tables
                .iter()
                .filter(|(_, t)| {
                    t.def.columns.iter().any(|c| {
                        matches!(&c.ty, ColType::EnumNative { type_name, .. } if type_name == name)
                    })
                })
                .map(|(n, t)| (n.clone(), t.def.clone()))
                .collect();
            let mut out = Vec::new();
            for (table, before) in users {
                out.extend(self.rebuild(&table, &before)?);
            }
            return Ok(out);
        }
        self.apply(op);
        let mut op = op.clone();
        match &mut op {
            DdlOp::CreateTable { def, .. } => self.fill_table(def)?,
            DdlOp::AddColumn { column, .. } => self.fill_column(column)?,
            _ => {}
        }
        Ok(vec![op])
    }

    fn known(&self, table: &str) -> Result<&Table> {
        match self.tables.get(table) {
            Some(t) if t.tainted => Err(Error::Unsupported {
                feature: "rebuilding a SQLite table changed by execute()",
                dialect: Dialect::Sqlite,
            }),
            Some(t) => Ok(t),
            None => Err(Error::Configuration(format!(
                "SQLite has to rebuild table `{table}`, which no migration created"
            ))),
        }
    }

    fn rebuild(&self, table: &str, before: &TableDef) -> Result<Vec<DdlOp>> {
        let after = self.known(table)?;
        let mut def = after.def.clone();
        self.fill_table(&mut def)?;
        let copy = def
            .columns
            .iter()
            .filter(|c| c.generated.is_none())
            .filter(|c| {
                before
                    .column(&c.name)
                    .is_some_and(|old| old.generated.is_none())
            })
            .map(|c| c.name.clone())
            .collect();
        // Views that read the table are dropped around the rebuild and recreated.
        let views: Vec<(&String, &String)> = self
            .views
            .iter()
            .filter(|(_, sql)| mentions(sql, table))
            .collect();
        let mut out: Vec<DdlOp> = views
            .iter()
            .map(|(name, _)| DdlOp::DropView {
                name: (*name).clone(),
            })
            .collect();
        out.push(DdlOp::Rebuild {
            def,
            indexes: after.indexes.clone(),
            copy,
        });
        out.extend(views.iter().map(|(name, sql)| DdlOp::CreateView {
            name: (*name).clone(),
            sql: (*sql).clone(),
        }));
        Ok(out)
    }

    fn fill_table(&self, def: &mut TableDef) -> Result<()> {
        for column in &mut def.columns {
            self.fill_column(column)?;
        }
        Ok(())
    }

    /// SQLite has no enum types: an `enum_native` column checks the values the
    /// migrations gave the type.
    fn fill_column(&self, column: &mut ColumnDef) -> Result<()> {
        fill_type(&mut column.ty, &self.enums)
    }
}

fn fill_type(ty: &mut ColType, enums: &BTreeMap<String, Vec<String>>) -> Result<()> {
    match ty {
        ColType::EnumNative { type_name, values } => match enums.get(type_name.as_str()) {
            Some(known) => {
                values.clone_from(known);
                Ok(())
            }
            None => Err(Error::Configuration(format!(
                "enum type `{type_name}` is not created by a migration"
            ))),
        },
        ColType::Array(inner) => fill_type(inner, enums),
        _ => Ok(()),
    }
}

/// What SQLite's `ALTER TABLE ADD COLUMN` accepts.
const fn sqlite_can_add(column: &ColumnDef) -> bool {
    use crate::ast::ddl::DefaultDef;
    let constant_default = !matches!(column.default, Some(DefaultDef::Sql(_)));
    let nullable_or_default = column.null || column.default.is_some();
    !column.unique
        && !column.primary_key
        && !column.identity
        && column.generated.is_none()
        && constant_default
        && nullable_or_default
}

#[cfg(test)]
mod tests {
    use super::{mentions, replace_word};

    #[test]
    fn words() {
        assert!(mentions("SELECT * FROM posts", "posts"));
        assert!(!mentions("SELECT * FROM posts_old", "posts"));
        assert_eq!(replace_word("a + ab + a", "a", "b"), "b + ab + b");
    }
}
