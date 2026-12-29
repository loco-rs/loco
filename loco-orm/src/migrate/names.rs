//! Table name prefix and suffix (Rails `table_name_prefix` / `table_name_suffix`): a
//! migration is written with plain table names and a run puts the affixes around each, so one
//! list of migrations serves `prefix_posts_suffix` and `posts` alike.

use crate::ast::ddl::{DdlOp, ForeignKeyDef, IndexDef, TableDef};

use super::schema::{default_index_name, fk_name, morph_index_name, Op};

/// A prefix and a suffix for every table name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableNames {
    prefix: String,
    suffix: String,
}

impl TableNames {
    /// `prefix` before and `suffix` after every table name.
    #[must_use]
    pub fn new(prefix: &str, suffix: &str) -> Self {
        Self {
            prefix: prefix.to_owned(),
            suffix: suffix.to_owned(),
        }
    }

    /// `name` with the affixes around it (Rails `proper_table_name`).
    #[must_use]
    pub fn table(&self, name: &str) -> String {
        format!("{}{name}{}", self.prefix, self.suffix)
    }

    /// True when both affixes are empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.prefix.is_empty() && self.suffix.is_empty()
    }

    fn index(&self, mut index: IndexDef) -> IndexDef {
        let derived = index.name == default_index_name(&index.table, &index);
        // The index of a polymorphic reference is named after the reference.
        let morph = match &index.columns[..] {
            [kind, id] => kind
                .strip_suffix("_type")
                .filter(|name| id.strip_suffix("_id") == Some(name))
                .filter(|name| index.name == morph_index_name(&index.table, name))
                .map(str::to_owned),
            _ => None,
        };
        index.table = self.table(&index.table);
        if derived {
            index.name = default_index_name(&index.table, &index);
        } else if let Some(name) = morph {
            index.name = morph_index_name(&index.table, &name);
        }
        index
    }

    fn foreign_key(&self, mut fk: ForeignKeyDef) -> ForeignKeyDef {
        let derived = fk.name == fk_name(&fk.table, &fk.columns);
        fk.table = self.table(&fk.table);
        // A key found by its name or its column alone names no referenced table.
        if !fk.ref_table.is_empty() {
            fk.ref_table = self.table(&fk.ref_table);
        }
        if derived {
            fk.name = fk_name(&fk.table, &fk.columns);
        }
        fk
    }

    fn definition(&self, mut def: TableDef) -> TableDef {
        def.name = self.table(&def.name);
        def.foreign_keys = def
            .foreign_keys
            .into_iter()
            .map(|fk| self.foreign_key(fk))
            .collect();
        def
    }

    /// One step with its table names affixed. A name derived from a table follows it; a
    /// name given stays.
    fn step(&self, op: DdlOp) -> DdlOp {
        match op {
            DdlOp::CreateTable { .. }
            | DdlOp::Rebuild { .. }
            | DdlOp::Bulk { .. }
            | DdlOp::DropTable { .. }
            | DdlOp::RenameTable { .. } => self.step_table(op),
            DdlOp::AddColumn { .. }
            | DdlOp::RemoveColumn { .. }
            | DdlOp::RenameColumn { .. }
            | DdlOp::ChangeColumn { .. }
            | DdlOp::ChangeNull { .. }
            | DdlOp::ChangeDefault { .. }
            | DdlOp::Backfill { .. }
            | DdlOp::SetTableComment { .. }
            | DdlOp::SetColumnComment { .. } => self.step_column(op),
            DdlOp::AddIndex(_)
            | DdlOp::RemoveIndex(_)
            | DdlOp::RenameIndex { .. }
            | DdlOp::RenameIndexTo { .. }
            | DdlOp::AddForeignKey(_)
            | DdlOp::RemoveForeignKey(_)
            | DdlOp::ValidateForeignKey(_) => self.step_index(op),
            DdlOp::ValidateConstraint { .. }
            | DdlOp::RemoveConstraint { .. }
            | DdlOp::AddCheck { .. }
            | DdlOp::RemoveCheck { .. }
            | DdlOp::RenameConstraint { .. }
            | DdlOp::ValidateCheck { .. }
            | DdlOp::AddUnique(_)
            | DdlOp::RemoveUnique(_)
            | DdlOp::AddExclusion(_)
            | DdlOp::RemoveExclusion(_) => self.step_constraint(op),
            other => other,
        }
    }

    /// `step` for the operations on whole tables.
    fn step_table(&self, op: DdlOp) -> DdlOp {
        let t = |name: String| self.table(&name);
        match op {
            DdlOp::CreateTable { def, indexes, cond } => DdlOp::CreateTable {
                def: self.definition(def),
                indexes: indexes.into_iter().map(|i| self.index(i)).collect(),
                cond,
            },
            DdlOp::Rebuild { def, indexes, copy } => DdlOp::Rebuild {
                def: self.definition(def),
                indexes: indexes.into_iter().map(|i| self.index(i)).collect(),
                copy,
            },
            DdlOp::Bulk { table, ops } => DdlOp::Bulk {
                table: t(table),
                ops: ops.into_iter().map(|o| self.step(o)).collect(),
            },
            DdlOp::DropTable { name, cond } => DdlOp::DropTable {
                name: t(name),
                cond,
            },
            DdlOp::RenameTable { from, to } => DdlOp::RenameTable {
                from: t(from),
                to: t(to),
            },
            other => other,
        }
    }

    /// `step` for the operations on columns, and comments.
    fn step_column(&self, op: DdlOp) -> DdlOp {
        let t = |name: String| self.table(&name);
        match op {
            DdlOp::AddColumn {
                table,
                column,
                cond,
            } => DdlOp::AddColumn {
                table: t(table),
                column,
                cond,
            },
            DdlOp::RemoveColumn { table, name, cond } => DdlOp::RemoveColumn {
                table: t(table),
                name,
                cond,
            },
            DdlOp::RenameColumn { table, from, to } => DdlOp::RenameColumn {
                table: t(table),
                from,
                to,
            },
            DdlOp::ChangeColumn {
                table,
                column,
                using,
                had_list,
            } => DdlOp::ChangeColumn {
                table: t(table),
                column,
                using,
                had_list,
            },
            DdlOp::ChangeNull {
                table,
                column,
                null,
            } => DdlOp::ChangeNull {
                table: t(table),
                column,
                null,
            },
            DdlOp::ChangeDefault { table, column, to } => DdlOp::ChangeDefault {
                table: t(table),
                column,
                to,
            },
            DdlOp::Backfill {
                table,
                column,
                value,
            } => DdlOp::Backfill {
                table: t(table),
                column,
                value,
            },
            DdlOp::SetTableComment {
                table,
                comment,
                alter,
            } => DdlOp::SetTableComment {
                table: t(table),
                comment,
                alter,
            },
            DdlOp::SetColumnComment {
                table,
                column,
                comment,
            } => DdlOp::SetColumnComment {
                table: t(table),
                column,
                comment,
            },
            other => other,
        }
    }

    /// `step` for the operations on indexes and foreign keys.
    fn step_index(&self, op: DdlOp) -> DdlOp {
        let t = |name: String| self.table(&name);
        match op {
            DdlOp::AddIndex(i) => DdlOp::AddIndex(self.index(i)),
            DdlOp::RemoveIndex(i) => DdlOp::RemoveIndex(self.index(i)),
            DdlOp::RenameIndex { from, to } => DdlOp::RenameIndex {
                from,
                to: self.index(to),
            },
            DdlOp::AddForeignKey(fk) => DdlOp::AddForeignKey(self.foreign_key(fk)),
            DdlOp::RemoveForeignKey(fk) => DdlOp::RemoveForeignKey(self.foreign_key(fk)),
            DdlOp::ValidateForeignKey(fk) => DdlOp::ValidateForeignKey(self.foreign_key(fk)),
            DdlOp::RenameIndexTo { table, from, to } => DdlOp::RenameIndexTo {
                table: t(table),
                from,
                to,
            },
            other => other,
        }
    }

    /// `step` for the operations on checks, `UNIQUE` and exclusion constraints.
    fn step_constraint(&self, op: DdlOp) -> DdlOp {
        let t = |name: String| self.table(&name);
        match op {
            DdlOp::RemoveConstraint { table, name } => DdlOp::RemoveConstraint {
                table: t(table),
                name,
            },
            DdlOp::ValidateConstraint { table, name } => DdlOp::ValidateConstraint {
                table: t(table),
                name,
            },
            DdlOp::AddCheck { table, check } => DdlOp::AddCheck {
                table: t(table),
                check,
            },
            DdlOp::RemoveCheck { table, check } => DdlOp::RemoveCheck {
                table: t(table),
                check,
            },
            DdlOp::RenameConstraint { table, from, to } => DdlOp::RenameConstraint {
                table: t(table),
                from,
                to,
            },
            DdlOp::ValidateCheck { table, name } => DdlOp::ValidateCheck {
                table: t(table),
                name,
            },
            DdlOp::AddUnique(mut u) => {
                u.table = t(u.table);
                DdlOp::AddUnique(u)
            }
            DdlOp::RemoveUnique(mut u) => {
                u.table = t(u.table);
                DdlOp::RemoveUnique(u)
            }
            DdlOp::AddExclusion(mut e) => {
                e.table = t(e.table);
                DdlOp::AddExclusion(e)
            }
            DdlOp::RemoveExclusion(mut e) => {
                e.table = t(e.table);
                DdlOp::RemoveExclusion(e)
            }
            other => other,
        }
    }

    /// `op` with the table names of its steps (and of its inverse's) affixed.
    pub(super) fn op(&self, mut op: Op) -> Op {
        if self.is_empty() {
            return op;
        }
        op.steps = op.steps.into_iter().map(|s| self.step(s)).collect();
        op.inverse = op
            .inverse
            .map(|(r, steps)| (r, steps.into_iter().map(|s| self.step(s)).collect()));
        op
    }
}
