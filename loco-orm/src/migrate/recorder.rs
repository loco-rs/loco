//! Recorded operations built from several schema operations, each recorded and
//! inverted as one: join tables, timestamps and polymorphic references.
//! Each is recorded on an inner `Schema` with the plain operations, then folded
//! into one `Op` whose steps are theirs and whose inverse is theirs, reversed.

use crate::ast::ddl::DdlOp;

use super::recorded::{
    ColumnSpec, IndexSpec, JoinTableSpec, MorphSpec, RecordedOp, TimestampsSpec,
};
use super::schema::{
    index_goes_with_column, modes_swapped, morph_defaults, morph_index_name, ColumnBuilder, Compat,
    DefaultValue, IndexBuilder, Op, Schema, TableBuilder,
};

/// One `Op` from `ops`: their steps in order, and their inverse steps in reverse
/// order (none when one of them has no inverse).
fn fold(recorded: RecordedOp, inverse: RecordedOp, target: &str, ops: &[Op]) -> Op {
    let steps = ops.iter().flat_map(|op| op.steps.clone()).collect();
    let undo: Option<Vec<Vec<DdlOp>>> = ops
        .iter()
        .rev()
        .map(|op| op.inverse.as_ref().map(|(_, steps)| steps.clone()))
        .collect();
    Op {
        recorded,
        target: target.to_owned(),
        steps,
        inverse: undo.map(|undo| (inverse, undo.concat())),
        irreversible: false,
        long_names: false,
        only: None,
        data: ops.iter().flat_map(|op| op.data.clone()).collect(),
    }
}

/// The steps of `op`, and of its inverse, as one bulk `ALTER TABLE` on `table`.
fn bulked(mut op: Op, table: &str) -> Op {
    let wrap = |steps: Vec<DdlOp>| {
        vec![DdlOp::Bulk {
            table: table.to_owned(),
            ops: steps,
        }]
    };
    op.steps = wrap(op.steps);
    op.inverse = op.inverse.map(|(recorded, steps)| (recorded, wrap(steps)));
    op
}

/// The same operation, run the other way.
fn flip(op: Op) -> Op {
    match op.inverse {
        Some((recorded, steps)) => Op {
            inverse: Some((op.recorded, op.steps)),
            recorded,
            steps,
            ..op
        },
        None => op,
    }
}

/// The added column recorded by `add_column`.
fn added_column(op: Option<&Op>) -> Option<ColumnSpec> {
    match op.map(|op| &op.recorded) {
        Some(RecordedOp::AddColumn { column, .. }) => Some(column.clone()),
        _ => None,
    }
}

/// Rails' join table name: the two names sorted and joined with `_`, a common prefix ending in `_`
/// or `.` written once (`audio_artists` + `audio_musics` is `audio_artists_musics`).
fn join_table_name(first: &str, second: &str) -> String {
    let rest = first
        .char_indices()
        .rev()
        .filter(|&(_, c)| c == '_' || c == '.')
        .map(|(i, _)| i + 1)
        .find_map(|end| {
            let prefix = first.get(..end).filter(|_| end < first.len())?;
            second.strip_prefix(prefix).filter(|rest| !rest.is_empty())
        });
    match rest {
        Some(rest) => format!("{first}_{rest}"),
        None => format!("{first}_{second}"),
    }
}

/// `join_table(a, b)`: a join table with options, then `.create(..)` or `.drop(..)`.
///
/// ```
/// # use loco_orm::migrate::prelude::*; fn run(s: &mut Schema) {
/// s.join_table("artists", "musics")
///     .table_name("catalog")
///     .columns(|c| { c.null(); })
///     .create(|_| {});
/// # }
/// ```
#[must_use = "a join table is recorded by `.create(..)` or `.drop(..)`"]
pub struct JoinTable<'s, C = fn(&mut ColumnBuilder)> {
    schema: &'s mut Schema,
    tables: [String; 2],
    table_name: Option<String>,
    columns: C,
    if_exists: bool,
}

impl<C> std::fmt::Debug for JoinTable<'_, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinTable")
            .field("tables", &self.tables)
            .field("table_name", &self.table_name)
            .finish_non_exhaustive()
    }
}

impl<'s, C: Fn(&mut ColumnBuilder)> JoinTable<'s, C> {
    /// Name the table (default: the two names sorted, joined with `_`).
    pub fn table_name(mut self, name: &str) -> Self {
        self.table_name = Some(name.to_owned());
        self
    }

    /// Options for both reference columns (`bigint NOT NULL` by default):
    /// `.columns(|c| { c.uuid().null(); })`.
    pub fn columns<D: Fn(&mut ColumnBuilder)>(self, f: D) -> JoinTable<'s, D> {
        JoinTable {
            schema: self.schema,
            tables: self.tables,
            table_name: self.table_name,
            columns: f,
            if_exists: self.if_exists,
        }
    }

    /// `drop_join_table(.., if_exists: true)`: drops nothing when the table is not
    /// there. Dropping only.
    pub const fn if_exists(mut self) -> Self {
        self.if_exists = true;
        self
    }

    /// Create the table; inverse `drop`.
    pub fn create(mut self, f: impl FnOnce(&mut TableBuilder)) {
        let op = self.op(f);
        self.schema.push(op);
    }

    /// Drop the table, given the same definition as `create`; inverse `create`.
    pub fn drop(mut self, f: impl FnOnce(&mut TableBuilder)) {
        let mut op = flip(self.op(f));
        if self.if_exists {
            for step in &mut op.steps {
                if let DdlOp::DropTable { cond, .. } = step {
                    cond.skip = true;
                }
            }
        }
        self.schema.push(op);
    }

    fn op(&mut self, f: impl FnOnce(&mut TableBuilder)) -> Op {
        let [a, b] = &self.tables;
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        let name = self
            .table_name
            .clone()
            .unwrap_or_else(|| join_table_name(first, second));
        let mut inner = self.schema.inner();
        let compat = self.schema.compat;
        inner.create_table(&name, |t| {
            for table in [a, b] {
                let key = t.bigint(&format!(
                    "{}_id",
                    loco_inflector::singularize(
                        table.rsplit('.').next().unwrap_or(table).trim_matches('"')
                    )
                ));
                // `Migration[5.0]` and older: integer keys (`column_options.reverse_merge!(type: :integer)`).
                key.def.ty = if compat <= Compat::V5_0 {
                    crate::ast::ddl::ColType::Integer
                } else {
                    crate::ast::ddl::ColType::JoinKey
                };
                (self.columns)(key);
            }
            f(t);
        });
        let ops = self.schema.absorb(&inner);
        let table = match ops.first().map(|op| &op.recorded) {
            Some(RecordedOp::CreateTable(table)) => table.clone(),
            _ => return fold(RecordedOp::UpOnly, RecordedOp::UpOnly, &name, &ops),
        };
        let spec = JoinTableSpec {
            tables: self.tables.clone(),
            table_name: self.table_name.clone(),
            table,
        };
        fold(
            RecordedOp::CreateJoinTable(spec.clone()),
            RecordedOp::DropJoinTable(spec),
            &name,
            &ops,
        )
    }
}

/// The options of `add_morph` / `remove_morph`: the key type (a reference's by default,
/// `bigint`, or `integer` on SQLite),
/// `null()`, a default for the `_type` column, and `index(false)`.
#[derive(Clone, Debug)]
pub struct MorphBuilder {
    /// The `_id` column, its name aside.
    id: ColumnBuilder,
    null: bool,
    index: bool,
    /// What [`index_with`](Self::index_with) said of the index.
    index_options: Option<Box<IndexBuilder>>,
    type_default: DefaultValue,
    if_exists: bool,
}

impl MorphBuilder {
    fn new(compat: Compat) -> Self {
        let (key, index, _) = morph_defaults(compat);
        Self {
            id: ColumnBuilder::new("", key),
            null: false,
            index,
            index_options: None,
            type_default: DefaultValue::none(),
            if_exists: false,
        }
    }

    /// A `uuid` key, for tables keyed by `uuid_id()`.
    pub fn uuid(&mut self) -> &mut Self {
        self.id.uuid();
        self
    }

    /// A `varchar` key.
    pub fn string(&mut self) -> &mut Self {
        self.id.string();
        self
    }

    /// The type and options of `<name>_id` (Rails `type:`, `limit:`):
    /// `s.add_morph("posts", "owner", |m| { m.key(|c| { c.integer(); }); })`.
    pub fn key(&mut self, f: impl FnOnce(&mut ColumnBuilder)) -> &mut Self {
        f(&mut self.id);
        self
    }

    /// Both columns accept NULL.
    pub const fn null(&mut self) -> &mut Self {
        self.null = true;
        self
    }

    /// The `_type` column's default (`"Photo"`).
    pub fn type_default(&mut self, value: impl Into<DefaultValue>) -> &mut Self {
        self.type_default = value.into();
        self
    }

    /// `add_reference(.., polymorphic: true, if_not_exists: true)`: each column and
    /// the index are skipped when already there.
    pub const fn if_not_exists(&mut self) -> &mut Self {
        self.if_exists = true;
        self
    }

    /// `remove_reference(.., polymorphic: true, if_exists: true)`: each part is
    /// skipped when it is not there.
    pub const fn if_exists(&mut self) -> &mut Self {
        self.if_exists = true;
        self
    }

    /// Whether the pair gets an index (default `true`).
    pub const fn index(&mut self, index: bool) -> &mut Self {
        self.index = index;
        self
    }

    /// The index with options (Rails `index: { name: "by_author", unique: true }`):
    /// `s.add_morph("notes", "subject", |m| { m.index_with(|i| { i.name("by_subject"); }); })`.
    pub fn index_with(&mut self, f: impl FnOnce(&mut IndexBuilder)) -> &mut Self {
        self.index = true;
        f(self
            .index_options
            .get_or_insert_with(|| Box::new(IndexBuilder::with_options(None, "", Vec::new()))));
        self
    }

    fn op(&self, table: &str, name: &str, schema: &mut Schema) -> Op {
        let kind = format!("{name}_type");
        let id = format!("{name}_id");
        let (_, _, legacy_name) = morph_defaults(schema.compat);
        let mut inner = schema.inner();
        let kind_column = |c: &mut ColumnBuilder| {
            c.string().default(self.type_default.clone());
            if self.null {
                c.null();
            }
        };
        let id_column = |c: &mut ColumnBuilder| {
            *c = self.id.named(&id);
            if self.null {
                c.null();
            }
        };
        if self.if_exists {
            inner.add_column_if_not_exists(table, &kind, kind_column);
            inner.add_column_if_not_exists(table, &id, id_column);
        } else {
            inner.add_column(table, &kind, kind_column);
            inner.add_column(table, &id, id_column);
        }
        if self.index {
            let index = inner.add_index(table, [kind.as_str(), id.as_str()]);
            if let Some(options) = &self.index_options {
                let columns = vec![kind.clone(), id.clone()];
                *index = IndexBuilder::with_options(Some(options), table, columns);
            }
            if !legacy_name {
                index.default_name(morph_index_name(table, name));
            }
            if self.if_exists {
                index.if_not_exists();
            }
        }
        let ops = schema.absorb(&inner);
        let index = match ops.get(2).map(|op| &op.recorded) {
            Some(RecordedOp::AddIndex(index)) => Some(IndexSpec::clone(index)),
            _ => None,
        };
        let (Some(type_column), Some(id_column)) =
            (added_column(ops.first()), added_column(ops.get(1)))
        else {
            return fold(RecordedOp::UpOnly, RecordedOp::UpOnly, table, &ops);
        };
        let spec = MorphSpec {
            table: table.to_owned(),
            name: name.to_owned(),
            type_column,
            id_column,
            index,
        };
        let mut op = fold(
            RecordedOp::AddMorph(spec.clone()),
            RecordedOp::RemoveMorph(spec),
            &format!("{table}.{name}"),
            &ops,
        );
        if let Some((_, undo)) = &mut op.inverse {
            index_goes_with_column(undo);
        }
        op
    }
}

impl Schema {
    /// A join table with options (`table_name`, column options); `.create(..)` or
    /// `.drop(..)` records it.
    pub fn join_table(&mut self, a: &str, b: &str) -> JoinTable<'_> {
        JoinTable {
            schema: self,
            tables: [a.to_owned(), b.to_owned()],
            table_name: None,
            columns: |_| {},
            if_exists: false,
        }
    }

    /// `<a>_<b>` (names sorted, a common prefix written once) with `<a singular>_id` and `<b
    /// singular>_id`, `bigint NOT NULL`, no `id`; inverse `drop_join_table`.
    pub fn create_join_table(&mut self, a: &str, b: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.join_table(a, b).create(f);
    }

    /// Drop the join table of `a` and `b` (give the same block as
    /// `create_join_table`); inverse `create_join_table`.
    pub fn drop_join_table(&mut self, a: &str, b: &str, f: impl FnOnce(&mut TableBuilder)) {
        self.join_table(a, b).drop(f);
    }

    /// `created_at` and `updated_at`, timestamps NOT NULL, on an existing table;
    /// inverse `remove_timestamps`.
    pub fn add_timestamps(&mut self, table: &str) {
        self.add_timestamps_with(table, |_| {});
    }

    /// `add_timestamps` with options for both columns: `|c| { c.null(); }`.
    pub fn add_timestamps_with(&mut self, table: &str, f: impl Fn(&mut ColumnBuilder)) {
        let op = self.timestamps_op(table, f);
        self.push(op);
    }

    /// Remove `created_at` and `updated_at` (as `add_timestamps` defines them);
    /// inverse `add_timestamps`.
    pub fn remove_timestamps(&mut self, table: &str) {
        self.remove_timestamps_with(table, |_| {});
    }

    /// `remove_timestamps` of columns defined with these options.
    pub fn remove_timestamps_with(&mut self, table: &str, f: impl Fn(&mut ColumnBuilder)) {
        let op = flip(self.timestamps_op(table, f));
        self.push(op);
    }

    fn timestamps_op(&mut self, table: &str, f: impl Fn(&mut ColumnBuilder)) -> Op {
        let mut inner = self.inner();
        let compat = self.compat;
        // Rails adds the two past the migration's own `add_column`, so its level says nothing of
        // their type.
        inner.compat = Compat::Current;
        for name in ["created_at", "updated_at"] {
            inner.add_column(table, name, |c| {
                c.datetime();
                // `Migration[4.2]`: nullable; `Migration[5.2]` and older: no precision.
                if compat <= Compat::V4_2 {
                    c.null();
                }
                if compat <= Compat::V5_2 {
                    c.precision(None);
                }
                f(c);
            });
        }
        let ops = self.absorb(&inner);
        let (Some(created_at), Some(updated_at)) =
            (added_column(ops.first()), added_column(ops.get(1)))
        else {
            return fold(RecordedOp::UpOnly, RecordedOp::UpOnly, table, &ops);
        };
        let spec = TimestampsSpec {
            table: table.to_owned(),
            created_at,
            updated_at,
        };
        // Both columns in one `ALTER TABLE` where the database can (Rails `add_columns`).
        bulked(
            fold(
                RecordedOp::AddTimestamps(spec.clone()),
                RecordedOp::RemoveTimestamps(spec),
                &format!("{table}.created_at,updated_at"),
                &ops,
            ),
            table,
        )
    }

    /// A polymorphic reference on an existing table: `<name>_type varchar`, then `<name>_id
    /// bigint` (`integer` on SQLite), both NOT NULL, and an index on the pair named
    /// `index_<table>_on_<name>`; inverse `remove_morph`.
    pub fn add_morph(&mut self, table: &str, name: &str, f: impl FnOnce(&mut MorphBuilder)) {
        let mut m = MorphBuilder::new(self.compat);
        f(&mut m);
        let op = m.op(table, name, self);
        self.push(op);
    }

    /// Remove a polymorphic reference: the index, `<name>_id` and `<name>_type`
    /// (give the same options as `add_morph`); inverse `add_morph`.
    pub fn remove_morph(&mut self, table: &str, name: &str, f: impl FnOnce(&mut MorphBuilder)) {
        let mut m = MorphBuilder::new(self.compat);
        f(&mut m);
        let op = flip(m.op(table, name, self));
        let op = if m.if_exists { modes_swapped(op) } else { op };
        self.push(op);
    }
}

#[cfg(test)]
mod tests {
    use super::join_table_name;

    #[test]
    fn join_table_names() {
        assert_eq!(join_table_name("artists", "musics"), "artists_musics");
        assert_eq!(
            join_table_name("audio_artists", "audio_musics"),
            "audio_artists_musics"
        );
        assert_eq!(
            join_table_name("catalog_categories", "catalog_products"),
            "catalog_categories_products"
        );
        assert_eq!(join_table_name("a_b_x", "a_b_y"), "a_b_x_y");
        assert_eq!(join_table_name("a_x", "a_"), "a_x_a_");
        assert_eq!(join_table_name("ab_x", "a_y"), "ab_x_a_y");
    }
}
