//! Rails' `CommandRecorder` commands, projected from loco-orm's [`RecordedOp`]s.
//!
//! Rails records `[:verb, [args…], block]` (some verbs a two-element pair). loco-orm
//! records typed operations (`Schema::recorded`, D76.1). [`Rec`] turns the second
//! into the first: names become symbols (or strings), an option hash holds what is
//! not Rails' default (`column:` when it is not `<to_table singular>_id`, `name:`
//! when it is not the generated one, …), and a table definition is the block.
//! Everything in the result is read from the recorded operation; the only inputs
//! are the spelling switches below (symbol or string names, the line of the Rails
//! `Proc` that stands for the block).

use loco_orm::migrate::{
    ColumnType, DefaultValue, ForeignKeySpec, IndexSpec, OnDelete, RecordedOp, Schema, TableSpec,
};
use serde_json::{json, Map, Value};

use crate::mig::Sym;
use crate::ser::Ser;

/// A Ruby `Proc` (`{"__proc": line, "lambda": false}`).
#[derive(Clone, Copy, Debug)]
pub struct Proc(pub u32);

impl Ser for Proc {
    fn ser(&self) -> Value {
        json!({ "__proc": self.0, "lambda": false })
    }
}

/// How a test spells what it records.
#[derive(Clone, Copy, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Rec {
    /// Table and column names are strings, not symbols.
    pub strings: bool,
    /// The line of the `Proc` the test passes as the block.
    pub block: Option<u32>,
    /// Count an empty table definition as a block (`Proc.new { }`).
    pub empty_blocks: bool,
    /// Rails recorded an explicit empty options hash (`add_column t, c, :type, {}`).
    pub empty_opts: bool,
    /// A `column:` option is a symbol, not a string.
    pub column_sym: bool,
    /// The table has Rails' default `id` (no `id: false` option is recorded).
    pub keyed: bool,
    /// The test's own (placeholder) Rails column type symbol, e.g. `:type`.
    pub ty: Option<&'static str>,
}

/// What `f` records when reverted.
#[must_use]
pub fn reverted_ops(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    s.revert(f);
    s.recorded()
}

/// What `f` records.
#[must_use]
pub fn recorded_ops(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    f(&mut s);
    s.recorded()
}

fn singular(word: &str) -> String {
    match word {
        "people" => "person".to_owned(),
        w => w.strip_suffix('s').unwrap_or(w).to_owned(),
    }
}

/// The name given to `add_check`: the recorded one is `ck_<table>_<name>`.
fn check_name<'a>(table: &str, name: &'a str) -> &'a str {
    name.strip_prefix(&format!("ck_{table}_")).unwrap_or(name)
}

fn opt_sym(name: &str) -> Value {
    Sym::new(name).ser()
}

const fn action(a: OnDelete) -> &'static str {
    match a {
        OnDelete::Restrict => "restrict",
        OnDelete::Cascade => "cascade",
        OnDelete::SetNull => "nullify",
        OnDelete::NoAction => "no_action",
        OnDelete::SetDefault => "default",
    }
}

/// A column type as Rails names it.
#[must_use]
pub const fn type_name(ty: &ColumnType) -> &'static str {
    match ty {
        ColumnType::Boolean => "boolean",
        ColumnType::SmallInteger | ColumnType::Integer => "integer",
        ColumnType::BigInteger => "bigint",
        ColumnType::Float | ColumnType::Double => "float",
        ColumnType::Decimal(_) => "decimal",
        ColumnType::Varchar(_) => "string",
        ColumnType::Char(_) => "char",
        ColumnType::Text => "text",
        ColumnType::Binary => "binary",
        ColumnType::Date => "date",
        ColumnType::Time => "time",
        ColumnType::Timestamp | ColumnType::DateTime => "datetime",
        ColumnType::Uuid => "uuid",
        ColumnType::Json => "json",
        _ => "other",
    }
}

/// A column default as the Ruby value it was written as (read from its `Debug`).
fn default_value(d: &DefaultValue) -> Value {
    let text = format!("{d:?}");
    if text.contains("Bool(true)") {
        json!(true)
    } else if text.contains("Bool(false)") {
        json!(false)
    } else if let Some(rest) = text.split("Text(\"").nth(1) {
        json!(rest.split("\")").next().unwrap_or_default())
    } else {
        Value::Null
    }
}

impl Rec {
    fn n(&self, s: &str) -> Value {
        if self.strings {
            json!(s)
        } else {
            opt_sym(s)
        }
    }

    fn columns(&self, columns: &[String]) -> Value {
        match columns {
            [one] => self.n(one),
            many => Value::Array(many.iter().map(|c| self.n(c)).collect()),
        }
    }

    fn block_of(&self, spec: Option<&TableSpec>) -> Value {
        let present = spec
            .is_some_and(|s| self.empty_blocks || !(s.columns.is_empty() && s.indexes.is_empty()));
        match (self.block, present) {
            (Some(line), true) => Proc(line).ser(),
            _ => Value::Null,
        }
    }

    fn table_args(&self, spec: &TableSpec) -> Vec<Value> {
        let mut args = vec![self.n(&spec.name)];
        let keyed = self.keyed
            || !spec.primary_key.is_empty()
            || spec.columns.iter().any(|c| c.primary_key);
        if !keyed {
            args.push(json!({ ":id": false }));
        }
        args
    }

    fn index_options(spec: &IndexSpec) -> Map<String, Value> {
        let mut o = Map::new();
        let prefix = if spec.unique { "uq" } else { "idx" };
        let default = format!("{prefix}_{}_{}", spec.table, spec.columns.join("_"));
        if spec.name != default {
            o.insert(":name".into(), json!(spec.name));
        }
        if spec.unique {
            o.insert(":unique".into(), json!(true));
        }
        if spec.concurrently {
            o.insert(":algorithm".into(), opt_sym("concurrently"));
        }
        o
    }

    fn fk_args(&self, fk: &ForeignKeySpec) -> Vec<Value> {
        let mut args = vec![self.n(&fk.table), self.n(&fk.ref_table)];
        let mut o = Map::new();
        if fk.columns != [format!("{}_id", singular(&fk.ref_table))] {
            let column = fk.columns.join("_");
            o.insert(
                ":column".into(),
                if self.column_sym {
                    opt_sym(&column)
                } else {
                    json!(column)
                },
            );
        }
        if fk.ref_columns != ["id".to_owned()] {
            o.insert(":primary_key".into(), json!(fk.ref_columns.join("_")));
        }
        if fk.name != format!("fk_{}_{}", fk.table, fk.columns.join("_")) {
            o.insert(":name".into(), json!(fk.name));
        }
        if let Some(a) = fk.on_delete {
            o.insert(":on_delete".into(), opt_sym(action(a)));
        }
        if let Some(a) = fk.on_update {
            o.insert(":on_update".into(), opt_sym(action(a)));
        }
        if !o.is_empty() {
            args.push(Value::Object(o));
        }
        args
    }

    /// The Rails command for one recorded operation, or `None` when it has no
    /// Rails counterpart in these rows.
    ///
    /// # Panics
    /// On an operation these projections do not cover.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn cmd(&self, op: &RecordedOp) -> Value {
        let three =
            |verb: &str, args: Vec<Value>, block: Value| json!([opt_sym(verb), args, block]);
        let two = |verb: &str, args: Vec<Value>| json!([opt_sym(verb), args]);
        match op {
            RecordedOp::CreateTable(spec) => three(
                "create_table",
                self.table_args(spec),
                self.block_of(Some(spec)),
            ),
            RecordedOp::DropTable {
                name, definition, ..
            } => {
                let mut args = definition
                    .as_ref()
                    .map_or_else(|| vec![self.n(name)], |s| self.table_args(s));
                if args.is_empty() {
                    args.push(self.n(name));
                }
                three("drop_table", args, self.block_of(definition.as_ref()))
            }
            RecordedOp::RenameTable { from, to } => {
                two("rename_table", vec![self.n(from), self.n(to)])
            }
            RecordedOp::RenameColumn { table, from, to } => two(
                "rename_column",
                vec![self.n(table), self.n(from), self.n(to)],
            ),
            RecordedOp::AddColumn { table, column, .. }
            | RecordedOp::RemoveColumn {
                table,
                column: Some(column),
                ..
            } => {
                let verb = if matches!(op, RecordedOp::AddColumn { .. }) {
                    "add_column"
                } else {
                    "remove_column"
                };
                let mut args = vec![
                    self.n(table),
                    self.n(&column.name),
                    opt_sym(self.ty.unwrap_or_else(|| type_name(&column.ty))),
                ];
                if self.empty_opts {
                    args.push(json!({}));
                }
                three(verb, args, Value::Null)
            }
            RecordedOp::ChangeNull {
                table,
                column,
                null,
                ..
            } => two(
                "change_column_null",
                vec![self.n(table), self.n(column), json!(*null)],
            ),
            RecordedOp::ChangeDefault {
                table,
                column,
                from,
                to,
            } => two(
                "change_column_default",
                vec![
                    self.n(table),
                    self.n(column),
                    json!({ ":from": default_value(from), ":to": default_value(to) }),
                ],
            ),
            RecordedOp::AddIndex(spec) | RecordedOp::RemoveIndex(spec) => {
                let add = matches!(op, RecordedOp::AddIndex(_));
                let mut args = vec![self.n(&spec.table), self.columns(&spec.columns)];
                let o = Self::index_options(spec);
                if !o.is_empty() {
                    args.push(Value::Object(o));
                }
                // The inverse of `remove_index` is a pair; of `add_index`, a triple.
                if add {
                    two("add_index", args)
                } else {
                    three("remove_index", args, Value::Null)
                }
            }
            RecordedOp::AddForeignKey(fk) => two("add_foreign_key", self.fk_args(fk)),
            RecordedOp::RemoveForeignKey(fk) => {
                three("remove_foreign_key", self.fk_args(fk), Value::Null)
            }
            RecordedOp::AddReference(r) | RecordedOp::RemoveReference(r) => {
                let verb = if matches!(op, RecordedOp::AddReference(_)) {
                    "add_reference"
                } else {
                    "remove_reference"
                };
                let name = r.column.name.strip_suffix("_id").unwrap_or(&r.column.name);
                let mut args = vec![self.n(&r.table), self.n(name)];
                if r.foreign_key.is_some() {
                    args.push(json!({ ":index": r.index.is_some(), ":foreign_key": true }));
                }
                three(verb, args, Value::Null)
            }
            RecordedOp::AddCheck { table, name, sql } => three(
                "add_check_constraint",
                vec![
                    self.n(table),
                    json!(sql),
                    json!({ ":name": check_name(table, name) }),
                ],
                Value::Null,
            ),
            RecordedOp::RemoveCheck { table, name, sql } => three(
                "remove_check_constraint",
                vec![
                    self.n(table),
                    json!(sql),
                    json!({ ":name": check_name(table, name) }),
                ],
                Value::Null,
            ),
            RecordedOp::CreateEnum { name, values } => three(
                "create_enum",
                vec![opt_sym(name), json!(values)],
                Value::Null,
            ),
            RecordedOp::DropEnum { name, values } => {
                three("drop_enum", vec![opt_sym(name), json!(values)], Value::Null)
            }
            RecordedOp::CreateJoinTable(j) | RecordedOp::DropJoinTable(j) => {
                let verb = if matches!(op, RecordedOp::CreateJoinTable(_)) {
                    "create_join_table"
                } else {
                    "drop_join_table"
                };
                let mut args: Vec<Value> = j.tables.iter().map(|t| self.n(t)).collect();
                if let Some(name) = &j.table_name {
                    args.push(json!({ ":table_name": self.n(name) }));
                }
                let block = self.block.map_or(Value::Null, |line| Proc(line).ser());
                three(verb, args, block)
            }
            RecordedOp::AddTimestamps(t) | RecordedOp::RemoveTimestamps(t) => {
                let verb = if matches!(op, RecordedOp::AddTimestamps(_)) {
                    "add_timestamps"
                } else {
                    "remove_timestamps"
                };
                let mut args = vec![self.n(&t.table)];
                if t.created_at.null {
                    args.push(json!({ ":null": true }));
                }
                three(verb, args, Value::Null)
            }
            RecordedOp::AddMorph(m) | RecordedOp::RemoveMorph(m) => {
                let verb = if matches!(op, RecordedOp::AddMorph(_)) {
                    "add_reference"
                } else {
                    "remove_reference"
                };
                three(
                    verb,
                    vec![
                        self.n(&m.table),
                        self.n(&m.name),
                        json!({ ":polymorphic": true }),
                    ],
                    Value::Null,
                )
            }
            other => panic!("mig_rec: no Rails command for {other:?}"),
        }
    }
}
