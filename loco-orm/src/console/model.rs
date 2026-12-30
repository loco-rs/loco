//! What `#[model]` registers on the console's engine, written once for every model.
//!
//! A model is a namespace (`Post::find(1)`, `Post::find_by(#{ email: .. })`, `Post::query()`), its
//! records have their columns as properties and their associations as functions
//! (`for c in p.comments() { .. }`), and a query is a value that filters, orders, limits, counts
//! and loads. `#[scopes]` adds its scopes and `#[console]` its marked methods.
//!
//! The generated code only lists what a model has. What the console does with it is compiled once,
//! here: a model gives its `Kind`, a table of constants and a few small functions, and scripts
//! hold its records as [`Dynamic`]s. Code generic over the model is compiled again in the app for
//! every model it has, at every rebuild, so keep it out of here.
//!
//! What is left of it is in traits implemented for the model itself, `Kinded`, `AnyModel` and
//! `Stored`. The compiler puts a trait's method next to the type it is implemented for, so an
//! edit to one model compiles that model's; a method of `ConsoleRecord<M>` sits in one unit
//! with those of every other model. For the same reason [`ConsoleRecord`] holds its model boxed, and
//! names the model's [`ModelTag`] instead of the model: its code is then the same whatever columns
//! the model has, and is not compiled again when they change.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Mutex;

use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString, Map, Module};

use super::{error, from_dynamic, to_dynamic, wait, ScriptResult};
use crate::ast::{BinOp, Node, OrderAst, SelectAst};
use crate::driver::Row;
use crate::exec::Erased;
use crate::exec::{Current, Executor, Suits};
use crate::facts::{facts, Facts};
use crate::filter::AttrFilter;
use crate::load::{Cardinality, Relation};
use crate::model::{ColumnInfo, Model, ModelTag, Record, Writable};
use crate::query::{Query, Start};
use crate::types::Bind;
use crate::write::held::{Doomed, Edited, Made};

/// The records a query shows before `..` in the prompt (Rails shows ten).
const SHOWN: usize = 10;

/// The models registered so far, for [`explain`].
static MODELS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// What every model has: calling one of these wrongly is not about `#[console]`.
const BUILT_IN: &[&str] = &[
    "all", "count", "create", "delete", "destroy", "exists", "filter", "find", "find_by", "first",
    "inspect", "is_empty", "last", "len", "limit", "offset", "order", "pluck", "query", "save",
    "to_a", "update",
];

/// Columns the console neither reads nor writes: encrypted ones whose sealing only their field
/// type knows (`EncryptedBytes`, `EncryptedJson`, `EncryptedDocument`).
static OPAQUE: Mutex<BTreeSet<(&'static str, &'static str)>> = Mutex::new(BTreeSet::new());

fn is_opaque(kind: &Kind, info: &ColumnInfo) -> bool {
    OPAQUE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&(kind.table, info.name))
}

fn refuse_opaque(kind: &Kind, info: &ColumnInfo) -> ScriptResult<()> {
    if is_opaque(kind, info) {
        return Err(error(format!(
            "`{}` is encrypted and cannot be read or written from the console",
            info.field
        )));
    }
    Ok(())
}

/// The message for a call to something the console does not have: a method of a model that is not
/// marked `#[console]`, or a built-in given the wrong arguments. `None` when the error is about
/// anything else.
#[must_use]
pub fn explain(error: &EvalAltResult) -> Option<String> {
    let EvalAltResult::ErrorFunctionNotFound(signature, _) = error.unwrap_inner() else {
        return None;
    };
    let (name, arguments) = signature
        .split_once(" (")
        .unwrap_or((signature.as_str(), ""));
    let receiver = arguments.split([',', ')']).next().unwrap_or_default();
    let receiver = receiver.trim_start_matches("&mut ").trim();
    let models = MODELS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let on_model = name
        .split_once("::")
        .is_some_and(|(namespace, _)| models.contains(namespace))
        || models.contains(receiver.strip_suffix("Query").unwrap_or(receiver));
    drop(models);
    // `Post::group(..)` and `Post::all().group(..)`, not a method of one record.
    let query = name.contains("::") || receiver.ends_with("Query");
    let name = name.rsplit("::").next().unwrap_or(name);
    on_model.then(|| {
        if BUILT_IN.contains(&name) {
            format!("wrong arguments for `{name}`")
        } else {
            let hint = not_callable(name);
            if query {
                format!("{hint}, or ask with sql(\"SELECT ..\")")
            } else {
                hint
            }
        }
    })
}

fn not_callable(name: &str) -> String {
    format!("`{name}` is not callable from the console; mark it #[console]")
}

/// The columns to write, by name.
type Sets = Vec<(&'static str, Bind)>;

/// What the console knows of a model: everything it does with one goes through this table.
struct Kind {
    facts: &'static Facts,
    /// The types of a record and of a query in a script.
    record: TypeId,
    query: TypeId,
    /// `M::query()` with its default scope, without the eager loads the model declares: the
    /// console reads associations when a script asks for them.
    plain: fn() -> SelectAst,
    /// The query of a script value that is one, and back.
    select: fn(&Dynamic) -> Option<SelectAst>,
    wrap: fn(SelectAst) -> Dynamic,
    /// The record of a row, and the script value that holds one.
    found: fn(&Row) -> crate::Result<Box<dyn AnyModel>>,
    hold: fn(Held) -> Dynamic,
    /// Runs the function on a script value that is a record; `false` when it is not one.
    see: fn(&Dynamic, &mut dyn FnMut(&Held)) -> bool,
    edit: fn(&mut Dynamic, &mut dyn FnMut(&mut Held)) -> bool,
    filters: fn() -> Option<&'static [AttrFilter]>,
}

impl std::ops::Deref for Kind {
    type Target = Facts;

    fn deref(&self) -> &Facts {
        self.facts
    }
}

/// The [`Kind`] of every model, and the functions in it.
trait Kinded: Model {
    fn kind() -> &'static Kind;
    fn plain() -> SelectAst;
    fn select(value: &Dynamic) -> Option<SelectAst>;
    fn wrap(ast: SelectAst) -> Dynamic;
    fn found(row: &Row) -> crate::Result<Box<dyn AnyModel>>;
    fn hold(record: Held) -> Dynamic;
    fn see(value: &Dynamic, f: &mut dyn FnMut(&Held)) -> bool;
    fn edit(value: &mut Dynamic, f: &mut dyn FnMut(&mut Held)) -> bool;
}

impl<M: Model> Kinded for M {
    fn kind() -> &'static Kind {
        const {
            &Kind {
                facts: facts::<M>(),
                record: TypeId::of::<ConsoleRecord<M>>(),
                query: TypeId::of::<ConsoleQuery<M>>(),
                plain: <M as Kinded>::plain,
                select: <M as Kinded>::select,
                wrap: <M as Kinded>::wrap,
                found: <M as Kinded>::found,
                hold: <M as Kinded>::hold,
                see: <M as Kinded>::see,
                edit: <M as Kinded>::edit,
                filters: M::__filters,
            }
        }
    }

    fn plain() -> SelectAst {
        M::query().into_ast()
    }

    fn select(value: &Dynamic) -> Option<SelectAst> {
        match value.read_lock::<ConsoleQuery<M>>() {
            Some(query) => Some(query.ast.clone()),
            None => None,
        }
    }

    fn wrap(ast: SelectAst) -> Dynamic {
        Dynamic::from(ScriptQuery::<M::__Tag> {
            ast,
            _model: PhantomData,
        })
    }

    fn found(row: &Row) -> crate::Result<Box<dyn AnyModel>> {
        match M::__found(row, 0) {
            Ok(record) => Ok(Box::new(record)),
            Err(failed) => Err(failed),
        }
    }

    fn hold(held: Held) -> Dynamic {
        Dynamic::from(ScriptRecord::<M::__Tag> {
            held,
            _model: PhantomData,
        })
    }

    fn see(value: &Dynamic, f: &mut dyn FnMut(&Held)) -> bool {
        match value.read_lock::<ConsoleRecord<M>>() {
            Some(record) => {
                f(&record.held);
                true
            }
            None => false,
        }
    }

    fn edit(value: &mut Dynamic, f: &mut dyn FnMut(&mut Held)) -> bool {
        match value.write_lock::<ConsoleRecord<M>>() {
            Some(mut record) => {
                f(&mut record.held);
                true
            }
            None => false,
        }
    }
}

/// A record of any model, by the position of its columns.
trait AnyModel: Any {
    fn bind(&self, at: usize) -> Option<Bind>;
    /// A copy with the columns set.
    fn with(&self, sets: &[(&'static str, Bind)]) -> Box<dyn AnyModel>;
    fn copy(&self) -> Box<dyn AnyModel>;
    fn text(&self) -> String;
}

impl<M: Model> AnyModel for M {
    fn bind(&self, at: usize) -> Option<Bind> {
        self.__bind_at(at)
    }

    fn with(&self, sets: &[(&'static str, Bind)]) -> Box<dyn AnyModel> {
        Box::new(self.__with_binds(sets))
    }

    fn copy(&self) -> Box<dyn AnyModel> {
        Box::new(self.clone())
    }

    fn text(&self) -> String {
        self.inspect()
    }
}

/// What a [`ConsoleRecord`] holds.
struct Held {
    /// The record as the script sees it, with its assignments.
    record: Box<dyn AnyModel>,
    /// The row as it was read or last saved: what `save` compares with, and whose
    /// `lock_version` it checks.
    stored: Box<dyn AnyModel>,
}

impl Clone for Held {
    fn clone(&self) -> Self {
        Self {
            record: self.record.copy(),
            stored: self.stored.copy(),
        }
    }
}

impl Held {
    fn new(record: Box<dyn AnyModel>) -> Self {
        Self {
            stored: record.copy(),
            record,
        }
    }

    /// The column as the script sees it.
    fn now(&self, at: usize) -> Option<Bind> {
        self.record.bind(at)
    }

    /// The column as it is stored.
    fn was(&self, at: usize) -> Option<Bind> {
        self.stored.bind(at)
    }

    /// Sets the columns, when `keep` agrees with what the one at `at` then holds.
    fn set(
        &mut self,
        sets: &[(&'static str, Bind)],
        at: usize,
        keep: &dyn Fn(Option<&Bind>) -> bool,
    ) -> bool {
        let record = self.record.with(sets);
        let kept = keep(record.bind(at).as_ref());
        if kept {
            self.record = record;
        }
        kept
    }

    /// Moves what `save` compares with.
    fn rebase(&mut self, sets: &[(&'static str, Bind)]) {
        self.stored = self.stored.with(sets);
    }

    fn inspect(&self) -> String {
        self.record.text()
    }
}

/// The record of `held`, which is one of `M`.
#[inline(always)]
fn model<M: Model>(held: &dyn AnyModel) -> &M {
    let held: &dyn Any = held;
    match held.downcast_ref() {
        Some(record) => record,
        None => unreachable!("a record holds its own model"),
    }
}

/// A record in a script.
pub type ConsoleRecord<M> = ScriptRecord<<M as Model>::__Tag>;

/// A query in a script: the dynamic query value.
pub type ConsoleQuery<M> = ScriptQuery<<M as Model>::__Tag>;

/// A [`ConsoleRecord`], by the tag of its model: see [`ModelTag`].
pub struct ScriptRecord<T> {
    held: Held,
    _model: PhantomData<fn() -> T>,
}

impl<T> Clone for ScriptRecord<T> {
    fn clone(&self) -> Self {
        Self {
            held: self.held.clone(),
            _model: PhantomData,
        }
    }
}

impl<T: ModelTag> std::fmt::Debug for ScriptRecord<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsoleRecord")
            .field("record", self.record())
            .field("stored", model::<T::Model>(&*self.held.stored))
            .finish()
    }
}

impl<T: ModelTag> ScriptRecord<T> {
    #[must_use]
    pub fn new<M: Model<__Tag = T>>(record: M) -> Self {
        Self {
            held: Held::new(Box::new(record)),
            _model: PhantomData,
        }
    }

    #[must_use]
    pub fn record(&self) -> &T::Model {
        model(&*self.held.record)
    }

    /// The record to change; what changes is what the script sees, and what `save` writes.
    ///
    /// # Panics
    /// Never: a record holds its own model.
    pub fn record_mut(&mut self) -> &mut T::Model {
        let record: &mut dyn Any = &mut *self.held.record;
        record.downcast_mut().expect("a record holds its own model")
    }

    /// After a method that took `&mut self`: what it wrote to the row is now stored. The row is
    /// read again, and each column the record agrees with it on moves the baseline; what differs
    /// is still to be saved. A `lock_version` another writer moved stays, so `save` refuses.
    ///
    /// # Errors
    /// When the row cannot be read.
    pub fn written(&mut self) -> ScriptResult<()> {
        written(<T::Model as Kinded>::kind(), &mut self.held)
    }
}

/// [`ConsoleRecord::written`].
fn written(kind: &'static Kind, record: &mut Held) -> ScriptResult<()> {
    let mut ast = (kind.plain)();
    for (at, info) in kind.columns.iter().enumerate() {
        if info.primary_key {
            let Some(bind) = record.now(at) else {
                return Ok(());
            };
            match matches(kind, info.name, vec![bind]) {
                Some(node) => ast.and_filter(node),
                None => return Ok(()),
            }
        }
    }
    if kind.columns.iter().all(|c| !c.primary_key) {
        return Ok(());
    }
    let Some(row) = kind.load(ast)?.into_iter().next() else {
        return Ok(());
    };
    let agreed: Sets = kind
        .columns
        .iter()
        .enumerate()
        .filter(|(_, info)| !info.primary_key)
        .filter_map(|(at, info)| {
            let now = kind.with(&row, |row| row.now(at))??;
            let here = record.now(at)?;
            same(info, &now, &here).then_some((info.name, now))
        })
        .collect();
    record.rebase(&agreed);
    Ok(())
}

impl Kind {
    /// `f` of a script value that is a record of this model.
    fn with<T>(&self, value: &Dynamic, f: impl FnOnce(&Held) -> T) -> Option<T> {
        let (mut f, mut out) = (Some(f), None);
        (self.see)(value, &mut |record| out = f.take().map(|f| f(record)));
        out
    }

    /// [`with`](Self::with) for the receiver of a method, which the engine picked by its type.
    fn of<T>(&self, it: &Dynamic, f: impl FnOnce(&Held) -> T) -> ScriptResult<T> {
        self.with(it, f).ok_or_else(|| self.not_one(it))
    }

    fn change<T>(&self, it: &mut Dynamic, f: impl FnOnce(&mut Held) -> T) -> ScriptResult<T> {
        let (mut f, mut out) = (Some(f), None);
        (self.edit)(it, &mut |record| out = f.take().map(|f| f(record)));
        out.ok_or_else(|| self.not_one(it))
    }

    fn query_of(&self, it: &Dynamic) -> ScriptResult<SelectAst> {
        (self.select)(it).ok_or_else(|| self.not_one(it))
    }

    #[allow(clippy::unnecessary_box_returns)] // rhai's error type
    fn not_one(&self, it: &Dynamic) -> Box<EvalAltResult> {
        error(format!("a {} is not one of {}", it.type_name(), self.name))
    }

    /// The records of a query.
    fn load(&'static self, ast: SelectAst) -> ScriptResult<rhai::Array> {
        wait(async move {
            let db = Current::get()?;
            let bind = |record: &Dynamic, column: &str| {
                self.with(record, |record| record.now(self.index(column)?))?
            };
            let found = |row: &Row| Ok((self.hold)(Held::new((self.found)(row)?)));
            crate::query::fetch_as(ast, self.name, &found, &bind, &db).await
        })
    }

    /// The first row as the query stands (no ordering added).
    fn one(&'static self, mut ast: SelectAst) -> ScriptResult<Dynamic> {
        ast.cap(1);
        Ok(self.load(ast)?.into_iter().next().unwrap_or(Dynamic::UNIT))
    }

    /// The first or the last row.
    fn end(&'static self, mut ast: SelectAst, last: bool) -> ScriptResult<Dynamic> {
        crate::query::default_order(self.facts, &mut ast);
        if last {
            ast = crate::query::reversed_window(self.facts, ast, 1, 0);
        } else {
            ast.cap(1);
        }
        let found = self.load(ast)?.into_iter().next();
        Ok(found.unwrap_or(Dynamic::UNIT))
    }

    fn count(&'static self, ast: SelectAst) -> ScriptResult<Dynamic> {
        let counted = wait(async move {
            let db = Current::get()?;
            crate::query::count_records(ast, (self.table, self.columns), &db).await
        })?;
        Ok(counted.into())
    }

    fn index(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name == column)
    }

    /// The name a script uses for a column: its field, or the column name when one field has
    /// several (a polymorphic reference's kind and key).
    fn property(&self, info: &ColumnInfo) -> &'static str {
        if self
            .columns
            .iter()
            .filter(|c| c.field == info.field)
            .count()
            > 1
        {
            info.name
        } else {
            info.field
        }
    }

    /// The column the script names, by field or column name.
    fn column(&self, name: &str) -> ScriptResult<&'static ColumnInfo> {
        self.columns
            .iter()
            .find(|c| self.property(c) == name || c.name == name)
            .ok_or_else(|| error(format!("{} has no column `{name}`", self.name)))
    }

    /// Whether `filter_attributes` hides a field.
    fn hides(&self, field: &str) -> bool {
        crate::filter::hides(self.facts, (self.filters)(), field)
    }

    /// Whether a script may not assign the column.
    fn is_fixed(&self, info: &ColumnInfo) -> bool {
        info.primary_key || info.readonly || info.generated || self.lock_version == Some(info.name)
    }
}

/// Assigns a column, refusing a value the model's field cannot hold.
fn assign(
    kind: &Kind,
    record: &mut Held,
    info: &'static ColumnInfo,
    value: &Dynamic,
) -> ScriptResult<()> {
    if kind.is_fixed(info) {
        return Err(error(format!(
            "`{}` of {} cannot be assigned",
            info.field, kind.name
        )));
    }
    let bind = written_bind(kind, info, value)?;
    let at = kind.index(info.name).unwrap_or(usize::MAX);
    let before = record.now(at);
    // A field that cannot hold the value keeps what it had; one that can may give it back in
    // another form (a numeric, a typed JSON document).
    let held = |kept: Option<&Bind>| {
        kept.is_some_and(|kept| {
            same(info, kept, &bind)
                || before.as_ref() != Some(kept)
                || to_dynamic(kept).to_string() == to_dynamic(&bind).to_string()
        })
    };
    if !record.set(&[(info.name, bind.clone())], at, &held) {
        return Err(error(format!(
            "`{}` of {} cannot hold {value:?}",
            info.field, kind.name
        )));
    }
    Ok(())
}

/// The columns that differ from the stored row.
fn changes(kind: &Kind, record: &Held) -> Sets {
    kind.columns
        .iter()
        .enumerate()
        .filter(|(_, info)| !kind.is_fixed(info))
        .filter_map(|(at, info)| {
            let now = record.now(at)?;
            let was = record.was(at)?;
            (!same(info, &now, &was)).then_some((info.name, now))
        })
        .collect()
}

/// The column as the script reads it: an encrypted one as its plaintext.
fn read(kind: &Kind, record: &Held, at: usize, info: &ColumnInfo) -> Dynamic {
    if is_opaque(kind, info) {
        return "[FILTERED]".into();
    }
    record
        .now(at)
        .map_or(Dynamic::UNIT, |bind| shown(kind, info, &bind))
}

/// The value of a column as the script reads it.
fn shown(kind: &Kind, info: &ColumnInfo, bind: &Bind) -> Dynamic {
    if is_opaque(kind, info) {
        return "[FILTERED]".into();
    }
    match plaintext(info, bind) {
        Some(text) => text.into(),
        None => to_dynamic(bind),
    }
}

/// The columns as a script map, with filtered and encrypted ones masked.
fn attributes(kind: &Kind, record: &Held) -> Map {
    kind.columns
        .iter()
        .enumerate()
        .map(|(at, info)| {
            let value = record.now(at).map_or(Dynamic::UNIT, |bind| {
                let null = matches!(bind, Bind::Null(_));
                if is_opaque(kind, info)
                    || !null && (info.encryption.is_some() || kind.hides(info.field))
                {
                    "[FILTERED]".into()
                } else {
                    to_dynamic(&bind)
                }
            });
            (kind.property(info).into(), value)
        })
        .collect()
}

/// The values of `columns`, one entry per row: the value itself for one column, an array for
/// several (Rails `pluck`). Only these columns are selected, unless one has a type that the model alone can read.
fn pluck(kind: &'static Kind, ast: SelectAst, columns: &[Dynamic]) -> ScriptResult<rhai::Array> {
    let columns = columns
        .iter()
        .map(|name| {
            let name = name
                .clone()
                .into_immutable_string()
                .map_err(|_| error("pluck takes column names, as text"))?;
            let info = kind.column(&name)?;
            kind.index(info.name)
                .map(|at| (at, info))
                .ok_or_else(|| error(format!("{} has no column `{name}`", kind.name)))
        })
        .collect::<ScriptResult<Vec<_>>>()?;
    let row = |mut values: Vec<Dynamic>| match (columns.len(), values.pop()) {
        (1, Some(value)) => value,
        (_, last) => {
            values.extend(last);
            values.into()
        }
    };
    if columns.iter().all(|(_, info)| info.logical.is_readable()) {
        let infos: Vec<_> = columns.iter().map(|(_, info)| *info).collect();
        let found = wait(async {
            let db = Current::get()?;
            crate::query::pluck_columns(ast, kind.facts, infos, &db).await
        })?;
        let plucked = |binds: Vec<Bind>| {
            let each = binds.iter().zip(&columns);
            row(each
                .map(|(bind, (_, info))| shown(kind, info, bind))
                .collect())
        };
        return Ok(found.into_iter().map(plucked).collect());
    }
    let values = |record: &Held| {
        let each = columns.iter();
        row(each
            .map(|(at, info)| read(kind, record, *at, info))
            .collect())
    };
    kind.load(ast)?
        .iter()
        .map(|record| kind.of(record, values))
        .collect()
}

/// What the prompt prints for a query: its first records.
fn inspect(kind: &'static Kind, mut ast: SelectAst) -> ScriptResult<Dynamic> {
    ast.cap(SHOWN as u64 + 1);
    let records = kind.load(ast)?;
    let mut text = records
        .iter()
        .take(SHOWN)
        .map(|record| kind.of(record, Held::inspect))
        .collect::<ScriptResult<Vec<String>>>()?;
    if records.len() > SHOWN {
        text.push("..".to_string());
    }
    Ok(format!("[{}]", text.join(", ")).into())
}

/// The first `limit` rows, and how many more there are (counted only then).
fn first_rows(kind: &'static Kind, ast: SelectAst, limit: i64) -> ScriptResult<Dynamic> {
    let page = |found: rhai::Array, more: Dynamic| -> Dynamic {
        let page: Map = [("rows".into(), found.into()), ("more".into(), more)]
            .into_iter()
            .collect();
        page.into()
    };
    if limit == i64::MAX {
        return Ok(page(kind.load(ast)?, 0_i64.into()));
    }
    let limit = rows(limit)?;
    let mut first = ast.clone();
    first.cap(limit.saturating_add(1));
    let mut found = kind.load(first)?;
    let shown = usize::try_from(limit).unwrap_or(usize::MAX);
    if found.len() <= shown {
        return Ok(page(found, 0_i64.into()));
    }
    found.truncate(shown);
    // At least the one that was loaded.
    let all = kind.count(ast)?.as_int().unwrap_or_default();
    let more = (all - i64::try_from(shown).unwrap_or(i64::MAX)).max(1);
    Ok(page(found, more.into()))
}

/// The entered console's database.
fn database() -> ScriptResult<crate::exec::Db> {
    super::HERE
        .with(|here| here.borrow().as_ref().map(|runtime| runtime.db.clone()))
        .ok_or_else(|| error("no console is running on this thread"))
}

fn plaintext(info: &ColumnInfo, bind: &Bind) -> Option<String> {
    let encryption = info.encryption.as_ref()?;
    match bind {
        Bind::Text(text) => (encryption.open)(text),
        _ => None,
    }
}

/// Whether two binds of a column are the same value: encrypted ones by their plaintext, since
/// sealing the same text twice need not give the same bytes.
fn same(info: &ColumnInfo, a: &Bind, b: &Bind) -> bool {
    match (plaintext(info, a), plaintext(info, b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// The bind that writes a script value to a column: an encrypted one is sealed.
fn written_bind(kind: &Kind, info: &ColumnInfo, value: &Dynamic) -> ScriptResult<Bind> {
    refuse_opaque(kind, info)?;
    let bind = from_dynamic(info.logical, value)?;
    let (Some(encryption), Bind::Text(text)) = (&info.encryption, &bind) else {
        return Ok(bind);
    };
    (encryption.unique_forms)(text)
        .into_iter()
        .next()
        .map(Bind::Text)
        .ok_or_else(|| error(format!("`{}` could not be encrypted", info.field)))
}

/// Every bind a stored row may hold for a script value in a condition.
fn matched_binds(kind: &Kind, info: &ColumnInfo, value: &Dynamic) -> ScriptResult<Vec<Bind>> {
    refuse_opaque(kind, info)?;
    let bind = from_dynamic(info.logical, value)?;
    let (Some(encryption), Bind::Text(text)) = (&info.encryption, &bind) else {
        return Ok(vec![bind]);
    };
    if !encryption.deterministic {
        return Err(error(format!(
            "`{}` is encrypted non-deterministically and cannot be queried",
            info.field
        )));
    }
    Ok((encryption.stored_forms)(text)
        .into_iter()
        .map(Bind::Text)
        .collect())
}

/// A [`ConsoleQuery`], by the tag of its model: see [`ModelTag`].
pub struct ScriptQuery<T> {
    ast: SelectAst,
    _model: PhantomData<fn() -> T>,
}

impl<T> Clone for ScriptQuery<T> {
    fn clone(&self) -> Self {
        Self {
            ast: self.ast.clone(),
            _model: PhantomData,
        }
    }
}

impl<T: ModelTag> ScriptQuery<T> {
    #[must_use]
    pub fn new<M: Model<__Tag = T>>(query: Query<M>) -> Self {
        Self {
            ast: query.into_ast(),
            _model: PhantomData,
        }
    }
}

impl<T: ModelTag> IntoIterator for ScriptQuery<T> {
    type Item = ScriptResult<ScriptRecord<T>>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        match <T::Model as Kinded>::kind().load(self.ast) {
            Ok(records) => records
                .into_iter()
                .filter_map(|record| record.try_cast().map(Ok))
                .collect::<Vec<_>>(),
            Err(failed) => vec![Err(failed)],
        }
        .into_iter()
    }
}

/// The `belongs_to`s of a model, shared by every function that takes a map: they are named after
/// those functions are registered.
type Parents = Rc<RefCell<Vec<Parent>>>;

/// What a `belongs_to` turns a record into: the values of its key columns.
struct Parent {
    name: &'static str,
    /// The columns of this model, matched by position with the target's.
    keys: Vec<&'static str>,
    target: &'static Kind,
    columns: Vec<&'static str>,
}

impl Parent {
    fn values(&self, value: &Dynamic) -> Option<Vec<Bind>> {
        self.target.with(value, |parent| {
            let at = |column: &&'static str| parent.now(self.target.index(column)?);
            self.columns.iter().map(at).collect()
        })?
    }
}

/// `#{ title: "x", user: ann }` as columns and values. `None` is SQL `NULL`; an array is kept
/// apart for `IN`.
enum Given {
    /// A value to assign, or the binds a matching row may hold.
    One(&'static str, Dynamic),
    Keys(&'static str, Bind),
    Any(&'static str, rhai::Array),
}

fn given(kind: &Kind, parents: &Parents, map: Map) -> ScriptResult<Vec<Given>> {
    let parents = parents.borrow();
    let mut given = Vec::new();
    for (name, value) in map {
        if let Some(parent) = parents.iter().find(|p| p.name == name.as_str()) {
            let binds = if value.is_unit() {
                parent
                    .keys
                    .iter()
                    .map(|key| Ok(Bind::Null(kind.column(key)?.logical)))
                    .collect::<ScriptResult<Vec<_>>>()?
            } else {
                parent
                    .values(&value)
                    .ok_or_else(|| error(format!("`{name}` takes a record of its association")))?
            };
            given.extend(
                parent
                    .keys
                    .iter()
                    .zip(binds)
                    .map(|(key, bind)| Given::Keys(key, bind)),
            );
            continue;
        }
        let info = kind.column(&name)?;
        match value.clone().try_cast::<rhai::Array>() {
            Some(items) => given.push(Given::Any(info.name, items)),
            None => given.push(Given::One(info.name, value)),
        }
    }
    Ok(given)
}

/// `column IN (binds)`, with `IS NULL` for the `NULL`s; `None` when nothing can match.
fn matches(kind: &Kind, column: &'static str, binds: Vec<Bind>) -> Option<Node> {
    let (nulls, values): (Vec<_>, Vec<_>) = binds
        .into_iter()
        .partition(|bind| matches!(bind, Bind::Null(_)));
    let node = || Node::column(kind.table, column);
    let is_null = (!nulls.is_empty()).then(|| Node::IsNull(Box::new(node())));
    let is_in = match values.len() {
        0 => None,
        1 => values
            .into_iter()
            .next()
            .map(|bind| Node::Binary(Box::new(node()), BinOp::Eq, Box::new(Node::Bind(bind)))),
        _ => Some(Node::within(
            node(),
            values.into_iter().map(Node::Bind).collect(),
            false,
        )),
    };
    match (is_in, is_null) {
        (Some(a), Some(b)) => Some(Node::Binary(Box::new(a), BinOp::Or, Box::new(b))),
        (a, b) => a.or(b),
    }
}

/// `ast` with the rows whose `column` holds one of `binds`.
fn holding(kind: &Kind, ast: &mut SelectAst, column: &'static str, binds: Vec<Bind>) {
    match matches(kind, column, binds) {
        Some(node) => ast.and_filter(node),
        None => ast.match_nothing(),
    }
}

/// `ast` narrowed by `map`, as Rails' `where(hash)`.
fn narrowed(
    kind: &Kind,
    mut ast: SelectAst,
    parents: &Parents,
    map: Map,
) -> ScriptResult<SelectAst> {
    for given in given(kind, parents, map)? {
        let (column, binds) = match given {
            Given::Keys(name, bind) => (name, vec![bind]),
            Given::One(name, value) => (name, matched_binds(kind, kind.column(name)?, &value)?),
            Given::Any(name, items) => {
                let info = kind.column(name)?;
                let mut binds = Vec::new();
                for item in &items {
                    binds.extend(matched_binds(kind, info, item)?);
                }
                (name, binds)
            }
        };
        holding(kind, &mut ast, column, binds);
    }
    Ok(ast)
}

fn push_order(kind: &Kind, ast: &mut SelectAst, name: &str, desc: bool) -> ScriptResult<()> {
    ast.order.push(OrderAst {
        expr: Node::column(kind.table, kind.column(name)?.name),
        desc,
        nulls: None,
        bare: false,
    });
    Ok(())
}

/// `order("title")`, `order("created_at desc, id")`.
fn order_by(kind: &Kind, mut ast: SelectAst, terms: &str) -> ScriptResult<SelectAst> {
    for term in terms.split(',') {
        let mut words = term.split_whitespace();
        let name = words.next().unwrap_or_default();
        let desc = direction(words.next().unwrap_or("asc"))?;
        if words.next().is_some() {
            return Err(error(format!("cannot order by `{term}`")));
        }
        push_order(kind, &mut ast, name, desc)?;
    }
    Ok(ast)
}

/// `order(#{ created_at: "desc" })`.
fn order_by_map(kind: &Kind, mut ast: SelectAst, terms: Map) -> ScriptResult<SelectAst> {
    for (name, way) in terms {
        let way = way
            .into_immutable_string()
            .map_err(|_| error("order takes `\"asc\"` or `\"desc\"`"))?;
        let desc = direction(&way)?;
        push_order(kind, &mut ast, &name, desc)?;
    }
    Ok(ast)
}

fn direction(word: &str) -> ScriptResult<bool> {
    match word.to_ascii_lowercase().as_str() {
        "asc" => Ok(false),
        "desc" => Ok(true),
        other => Err(error(format!("order is `asc` or `desc`, not `{other}`"))),
    }
}

fn rows(n: i64) -> ScriptResult<u64> {
    u64::try_from(n).map_err(|_| error("a row count cannot be negative"))
}

/// The record with the key `id`.
fn find(kind: &'static Kind, mut ast: SelectAst, id: &Dynamic) -> ScriptResult<Dynamic> {
    let keys: Vec<_> = kind.columns.iter().filter(|c| c.primary_key).collect();
    // A composite key is an array, in the key's order.
    let values = match id.clone().try_cast::<rhai::Array>() {
        Some(values) if keys.len() > 1 => values,
        _ => vec![id.clone()],
    };
    if values.len() != keys.len() {
        return Err(error(format!(
            "{} is found by {} key values",
            kind.name,
            keys.len()
        )));
    }
    for (key, value) in keys.iter().zip(&values) {
        holding(kind, &mut ast, key.name, matched_binds(kind, key, value)?);
    }
    let found = kind.one(ast)?;
    if found.is_unit() {
        let names: Vec<_> = keys.iter().map(|k| k.field).collect();
        return Err(error(format!(
            "Couldn't find {} with '{}'={id}",
            kind.name,
            names.join(", ")
        )));
    }
    Ok(found)
}

/// The type of an argument that takes any value.
const ANY: TypeId = TypeId::of::<Dynamic>();

/// A function on a value of the console: the value, then the other arguments.
type Method = Box<dyn Fn(&mut Dynamic, &mut [&mut Dynamic]) -> ScriptResult<Dynamic>>;

/// Adds a method of the type `on` to the engine; `takes` are the types of its other arguments.
fn method(engine: &mut Engine, name: &str, on: TypeId, takes: &[TypeId], method: Method) {
    let types: Vec<TypeId> = std::iter::once(on).chain(takes.iter().copied()).collect();
    engine.register_raw_fn(name, types, move |_, args| match args {
        [it, others @ ..] => method(it, others),
        [] => Err(error("a method needs a receiver")),
    });
}

/// The next argument, of the type the function was registered with.
fn argument<T: Clone + 'static>(args: &mut [&mut Dynamic], at: usize) -> ScriptResult<T> {
    args.get_mut(at)
        .and_then(|value| std::mem::take(&mut **value).try_cast::<T>())
        .ok_or_else(|| error("a function got an argument it does not take"))
}

/// One model being registered. `#[model]` makes one, names what the model has and
/// [finishes](Self::finish) it.
pub struct Registration<'e, M: Model> {
    model: Registering<'e>,
    _model: PhantomData<fn() -> M>,
}

/// A [`Registration`], the model aside.
struct Registering<'e> {
    kind: &'static Kind,
    engine: &'e mut Engine,
    name: &'static str,
    module: Module,
    parents: Parents,
}

/// What a `writable` model does with its rows.
struct Writes {
    defaults: fn() -> Sets,
    /// The row of a record, to write to, and the record of what was then stored.
    edited: fn(&dyn AnyModel) -> Edited,
    saved: fn(Edited) -> crate::Result<Box<dyn AnyModel>>,
    doomed: fn(&dyn AnyModel) -> Doomed,
    made: fn(Sets) -> (Made, Sets),
    created: fn(Made) -> crate::Result<Box<dyn AnyModel>>,
}

/// The functions of [`Writes`], for the models that have them.
trait Stored: Record + Writable {
    fn edited(stored: &dyn AnyModel) -> Edited;
    fn saved(row: Edited) -> crate::Result<Box<dyn AnyModel>>;
    fn doomed(record: &dyn AnyModel) -> Doomed;
    fn made(values: Sets) -> (Made, Sets);
    fn created(row: Made) -> crate::Result<Box<dyn AnyModel>>;
}

impl<M: Record + Writable> Stored for M {
    fn edited(stored: &dyn AnyModel) -> Edited {
        Edited::new(model::<M>(stored).clone())
    }

    fn saved(row: Edited) -> crate::Result<Box<dyn AnyModel>> {
        match row.into_record::<M>() {
            Ok(record) => Ok(Box::new(record)),
            Err(failed) => Err(failed),
        }
    }

    fn doomed(record: &dyn AnyModel) -> Doomed {
        Doomed::new(model::<M>(record))
    }

    fn made(values: Sets) -> (Made, Sets) {
        Made::new::<M>(values)
    }

    fn created(row: Made) -> crate::Result<Box<dyn AnyModel>> {
        match row.into_record::<M>() {
            Ok(record) => Ok(Box::new(record)),
            Err(failed) => Err(failed),
        }
    }
}

/// The query for a record's association, `None` when its key is `NULL`.
trait Related: Relation {
    fn related(owner: &dyn AnyModel) -> Option<SelectAst>;
}

impl<R: Relation> Related for R {
    fn related(owner: &dyn AnyModel) -> Option<SelectAst> {
        let owner = model::<R::Source>(owner);
        #[allow(
            clippy::question_mark,
            reason = "`?` on a type that names the model is one more function per model"
        )]
        let Some(key) = R::source_key(owner) else {
            return None;
        };
        Some(crate::query::related_query_of::<R>(owner, &key).into_ast())
    }
}

impl<'e, M: Model> Registration<'e, M> {
    /// Starts on the model `name` (`"Post"`): its record type and columns.
    #[inline(always)]
    pub fn new(engine: &'e mut Engine, name: &'static str) -> Self {
        engine.register_type_with_name_raw(std::any::type_name::<ConsoleRecord<M>>(), name);
        engine.register_type_with_name_raw(
            std::any::type_name::<ConsoleQuery<M>>(),
            format!("{name}Query"),
        );
        Self {
            model: Registering::new(engine, name, M::kind()),
            _model: PhantomData,
        }
    }

    /// Keeps the console off the column of the field `name`; see `OPAQUE`.
    pub fn opaque(&mut self, name: &'static str) {
        self.model.opaque(name);
    }

    /// An association: `post.comments()` is a query, `post.user()` a record or `()`. A
    /// `belongs_to` can also be named in conditions (`filter(#{ user: ann })`).
    #[inline(always)]
    pub fn relation<R: Relation<Source = M>>(&mut self, _relation: R) {
        self.model.relation(
            R::NAME,
            <R::Card as Cardinality>::SINGLE,
            <R::Target as Kinded>::kind(),
            <R as Related>::related,
        );
        if R::KIND == "belongs_to" {
            self.model
                .parent(R::NAME, <R::Target as Kinded>::kind(), R::hops());
        }
    }

    /// A scope without arguments: `Post::published()` and `query.published()`.
    pub fn scope0(&mut self, name: &'static str, scope: fn(Start<M>) -> Start<M>) {
        self.model.scope(
            name,
            0,
            Rc::new(move |ast, _| Ok(scope(Query::started(ast)).into_ast())),
        );
    }

    /// A scope with one argument.
    pub fn scope1(
        &mut self,
        name: &'static str,
        scope: fn(Start<M>, Dynamic) -> ScriptResult<Start<M>>,
    ) {
        self.model.scope(
            name,
            1,
            Rc::new(move |ast, [a, _]| Ok(scope(Query::started(ast), a)?.into_ast())),
        );
    }

    /// A scope with two arguments.
    pub fn scope2(
        &mut self,
        name: &'static str,
        scope: fn(Start<M>, Dynamic, Dynamic) -> ScriptResult<Start<M>>,
    ) {
        self.model.scope(
            name,
            2,
            Rc::new(move |ast, [a, b]| Ok(scope(Query::started(ast), a, b)?.into_ast())),
        );
    }

    /// A `#[console]` method of a record.
    pub fn method0(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>) -> ScriptResult<Dynamic>,
    ) {
        self.model.method(
            name,
            0,
            Box::new(move |it, _| Some(method(&mut *it.write_lock()?))),
        );
    }

    /// A `#[console]` method of a record with one argument.
    pub fn method1(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.model.method(
            name,
            1,
            Box::new(move |it, [a, _]| Some(method(&mut *it.write_lock()?, a))),
        );
    }

    /// A `#[console]` method of a record with two arguments.
    pub fn method2(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>, Dynamic, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.model.method(
            name,
            2,
            Box::new(move |it, [a, b]| Some(method(&mut *it.write_lock()?, a, b))),
        );
    }

    /// A `#[console]` function of the model: `Post::publish_all()`.
    pub fn function0(&mut self, name: &'static str, function: fn() -> ScriptResult<Dynamic>) {
        self.model.function0(name, function);
    }

    /// A `#[console]` function of the model with one argument.
    pub fn function1(
        &mut self,
        name: &'static str,
        function: fn(Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.model.function1(name, function);
    }

    /// A `#[console]` function of the model with two arguments.
    pub fn function2(
        &mut self,
        name: &'static str,
        function: fn(Dynamic, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.model.function2(name, function);
    }

    /// A method of a `#[console]` block that is not marked: calling it says how to allow it.
    pub fn hidden(&mut self, name: &'static str, arguments: usize) {
        self.model.hidden(name, arguments);
    }

    /// The namespace and the query value. Call last: conditions know the associations named.
    #[inline(always)]
    pub fn finish(self) {
        self.model.finish();
    }
}

impl<M> Registration<'_, M>
where
    M: Record + Writable,
    Current: Executor + Suits<<M as Model>::Write>,
    for<'t> crate::exec::Transaction<'t>: Suits<<M as Model>::Write>,
{
    /// `Post::create(#{ .. })`, `post.save()`, `post.update(#{ .. })` and `post.destroy()`, with
    /// the model's validations and callbacks, and `post.delete()`, without them. `defaults` is what `Post::new()` starts from.
    #[inline(always)]
    pub fn writable(&mut self, defaults: fn() -> Vec<(&'static str, Bind)>) {
        self.model.writable(Writes {
            defaults,
            edited: <M as Stored>::edited,
            saved: <M as Stored>::saved,
            doomed: <M as Stored>::doomed,
            made: <M as Stored>::made,
            created: <M as Stored>::created,
        });
    }
}

/// What a scope does to a query, given up to two arguments.
type Scope = Rc<dyn Fn(SelectAst, [Dynamic; 2]) -> ScriptResult<SelectAst>>;

/// What a `#[console]` method does, given up to two arguments. `None` when the receiver is not a
/// record of the model.
type Marked = Box<dyn Fn(&mut Dynamic, [Dynamic; 2]) -> Option<ScriptResult<Dynamic>>>;

/// The first two arguments of a function that takes them as they are.
fn pair(args: &mut [&mut Dynamic]) -> [Dynamic; 2] {
    let mut args = args.iter_mut().map(|value| std::mem::take(&mut **value));
    [
        args.next().unwrap_or(Dynamic::UNIT),
        args.next().unwrap_or(Dynamic::UNIT),
    ]
}

impl<'e> Registering<'e> {
    fn new(engine: &'e mut Engine, name: &'static str, kind: &'static Kind) -> Self {
        MODELS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(name);
        let mut it = Self {
            kind,
            engine,
            name,
            module: Module::new(),
            parents: Parents::default(),
        };
        for (at, info) in kind.columns.iter().enumerate() {
            let name = kind.property(info);
            it.on_record(&format!("get${name}"), &[], move |it, _| {
                kind.of(it, |record| read(kind, record, at, info))
            });
            // The engine takes a function of this name for one that changes its receiver, and
            // refuses it on a constant.
            it.on_record(&format!("set${name}"), &[ANY], move |it, args| {
                let value = argument(args, 0)?;
                kind.change(it, |record| assign(kind, record, info, &value))??;
                Ok(Dynamic::UNIT)
            });
        }
        for name in ["inspect", "to_string"] {
            it.on_record(name, &[], |it, _| {
                kind.of(it, |record| record.inspect().into())
            });
        }
        for name in ["to_json", "attributes"] {
            it.on_record(name, &[], |it, _| {
                kind.of(it, |record| attributes(kind, record).into())
            });
        }
        it
    }

    /// Adds a method of the model's records.
    fn on_record(
        &mut self,
        name: &str,
        takes: &[TypeId],
        does: impl Fn(&mut Dynamic, &mut [&mut Dynamic]) -> ScriptResult<Dynamic> + 'static,
    ) {
        method(self.engine, name, self.kind.record, takes, Box::new(does));
    }

    /// Adds a method of the model's queries, given the query.
    fn on_query(
        &mut self,
        name: &str,
        takes: &[TypeId],
        does: impl Fn(SelectAst, &mut [&mut Dynamic]) -> ScriptResult<Dynamic> + 'static,
    ) {
        let kind = self.kind;
        method(
            self.engine,
            name,
            kind.query,
            takes,
            Box::new(move |it, args| does(kind.query_of(it)?, args)),
        );
    }

    fn opaque(&self, name: &str) {
        if let Some(info) = self.kind.columns.iter().find(|c| c.field == name) {
            OPAQUE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((self.kind.table, info.name));
        }
    }

    /// `related` is the query for a record's association, `None` when its key is `NULL`.
    fn relation(
        &mut self,
        name: &'static str,
        single: bool,
        target: &'static Kind,
        related: fn(&dyn AnyModel) -> Option<SelectAst>,
    ) {
        let kind = self.kind;
        self.on_record(name, &[], move |it, _| {
            let query = kind
                .of(it, |record| related(&*record.record))?
                .unwrap_or_else(|| {
                    let mut none = (target.plain)();
                    none.match_nothing();
                    none
                });
            if single {
                target.one(query)
            } else {
                Ok((target.wrap)(query))
            }
        });
    }

    fn parent(&self, name: &'static str, target: &'static Kind, hops: Vec<crate::load::Hop>) {
        if let Some(hop) = hops.into_iter().next() {
            self.parents.borrow_mut().push(Parent {
                name,
                keys: hop.source_cols(),
                target,
                columns: hop.to_cols(),
            });
        }
    }

    fn scope(&mut self, name: &'static str, takes: usize, scope: Scope) {
        let kind = self.kind;
        let on_query = scope.clone();
        self.on_query(name, &[ANY, ANY][..takes], move |ast, args| {
            Ok((kind.wrap)(on_query(ast, pair(args))?))
        });
        let all = move |args| Ok((kind.wrap)(scope((kind.plain)(), args)?));
        match takes {
            0 => self
                .module
                .set_native_fn(name, move || all([Dynamic::UNIT, Dynamic::UNIT])),
            1 => self
                .module
                .set_native_fn(name, move |a: Dynamic| all([a, Dynamic::UNIT])),
            _ => self
                .module
                .set_native_fn(name, move |a: Dynamic, b: Dynamic| all([a, b])),
        };
    }

    fn method(&mut self, name: &'static str, takes: usize, marked: Marked) {
        let kind = self.kind;
        self.on_record(name, &[ANY, ANY][..takes], move |it, args| {
            marked(it, pair(args)).unwrap_or_else(|| Err(kind.not_one(it)))
        });
    }

    fn function0(&mut self, name: &'static str, function: fn() -> ScriptResult<Dynamic>) {
        self.module.set_native_fn(name, function);
    }

    fn function1(&mut self, name: &'static str, function: fn(Dynamic) -> ScriptResult<Dynamic>) {
        self.module.set_native_fn(name, function);
    }

    fn function2(
        &mut self,
        name: &'static str,
        function: fn(Dynamic, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.module.set_native_fn(name, function);
    }

    fn hidden(&mut self, name: &'static str, arguments: usize) {
        self.on_record(name, &[ANY, ANY][..arguments.min(2)], move |_, _| {
            Err(error(not_callable(name)))
        });
    }

    fn finish(mut self) {
        self.queries();
        self.conditions();
        self.engine
            .register_static_module(self.name, self.module.into());
    }

    fn queries(&mut self) {
        let kind = self.kind;
        let all = move || (kind.plain)();
        let query = move |ast| -> ScriptResult<Dynamic> { Ok((kind.wrap)(ast)) };
        self.module.set_native_fn("query", move || query(all()));
        self.module.set_native_fn("all", move || kind.load(all()));
        self.module
            .set_native_fn("count", move || kind.count(all()));
        let limit = move |mut ast: SelectAst, n: i64| {
            ast.limit = Some(rows(n)?);
            query(ast)
        };
        self.module
            .set_native_fn("limit", move |n: i64| limit(all(), n));
        self.module
            .set_native_fn("order", move |terms: ImmutableString| {
                query(order_by(kind, all(), &terms)?)
            });
        self.module.set_native_fn("order", move |terms: Map| {
            query(order_by_map(kind, all(), terms)?)
        });
        self.module
            .set_native_fn("pluck", move |name: ImmutableString| {
                pluck(kind, all(), &[name.into()])
            });
        self.module
            .set_native_fn("pluck", move |names: rhai::Array| {
                pluck(kind, all(), &names)
            });

        let (text, map) = (TypeId::of::<ImmutableString>(), TypeId::of::<Map>());
        let (array, number) = (TypeId::of::<rhai::Array>(), TypeId::of::<i64>());
        self.on_query("pluck", &[text], move |ast, args| {
            Ok(pluck(kind, ast, &[argument(args, 0)?])?.into())
        });
        self.on_query("pluck", &[array], move |ast, args| {
            Ok(pluck(kind, ast, &argument::<rhai::Array>(args, 0)?)?.into())
        });
        for name in ["all", "to_a", "to_json"] {
            self.on_query(name, &[], move |ast, _| Ok(kind.load(ast)?.into()));
        }
        for name in ["count", "len"] {
            self.on_query(name, &[], move |ast, _| kind.count(ast));
        }
        self.on_query("exists", &[], |ast, _| Ok(exists(ast)?.into()));
        self.on_query("is_empty", &[], |ast, _| Ok((!exists(ast)?).into()));
        self.on_query("limit", &[number], move |ast, args| {
            limit(ast, argument(args, 0)?)
        });
        self.on_query("offset", &[number], move |mut ast, args| {
            ast.offset = Some(rows(argument(args, 0)?)?);
            query(ast)
        });
        self.on_query("order", &[text], move |ast, args| {
            query(order_by(kind, ast, &argument::<ImmutableString>(args, 0)?)?)
        });
        self.on_query("order", &[map], move |ast, args| {
            query(order_by_map(kind, ast, argument(args, 0)?)?)
        });
        self.on_query("inspect", &[], move |ast, _| inspect(kind, ast));
        self.on_query("first_rows", &[number], move |ast, args| {
            first_rows(kind, ast, argument(args, 0)?)
        });

        let mut iterated = Module::new();
        iterated.set_iter_result(kind.query, move |it| {
            match kind.query_of(&it).and_then(|ast| kind.load(ast)) {
                Ok(records) => Box::new(records.into_iter().map(Ok)),
                Err(failed) => Box::new(std::iter::once(Err(failed))),
            }
        });
        self.engine.register_global_module(iterated.into());
    }

    fn conditions(&mut self) {
        let kind = self.kind;
        let map = TypeId::of::<Map>();
        let all = move || (kind.plain)();
        let by = self.parents.clone();
        let filter = move |ast, map| Ok((kind.wrap)(narrowed(kind, ast, &by, map)?));
        let by = self.parents.clone();
        let find_by = move |ast, map| kind.one(narrowed(kind, ast, &by, map)?);
        let (filter, find_by) = (Rc::new(filter), Rc::new(find_by));

        let on_query = filter.clone();
        self.module
            .set_native_fn("filter", move |map: Map| filter(all(), map));
        self.on_query("filter", &[map], move |ast, args| {
            on_query(ast, argument(args, 0)?)
        });
        let on_query = find_by.clone();
        self.module
            .set_native_fn("find_by", move |map: Map| find_by(all(), map));
        self.on_query("find_by", &[map], move |ast, args| {
            on_query(ast, argument(args, 0)?)
        });
        if kind.columns.iter().any(|c| c.primary_key) {
            self.module
                .set_native_fn("find", move |id: Dynamic| find(kind, all(), &id));
            self.on_query("find", &[ANY], move |ast, args| {
                find(kind, ast, &argument(args, 0)?)
            });
        }
        for (name, last) in [("first", false), ("last", true)] {
            self.module
                .set_native_fn(name, move || kind.end(all(), last));
            self.on_query(name, &[], move |ast, _| kind.end(ast, last));
        }
    }

    fn writable(&mut self, writes: Writes) {
        let kind = self.kind;
        let writes = Rc::new(writes);
        let with = writes.clone();
        self.on_record("save", &[], move |it, _| {
            kind.change(it, |record| save(kind, &with, record))??;
            Ok(true.into())
        });
        let (with, parents) = (writes.clone(), self.parents.clone());
        self.on_record("update", &[TypeId::of::<Map>()], move |it, args| {
            let mut next = kind.of(it, Held::clone)?;
            for given in given(kind, &parents, argument(args, 0)?)? {
                let (name, value) = match given {
                    Given::One(name, value) => (name, value),
                    Given::Keys(name, bind) => (name, to_dynamic(&bind)),
                    Given::Any(name, _) => return Err(one_value(name)),
                };
                let info = kind.column(name)?;
                assign(kind, &mut next, info, &value)?;
            }
            save(kind, &with, &mut next)?;
            kind.change(it, |record| *record = next)?;
            Ok(true.into())
        });
        let with = writes.clone();
        self.on_record("destroy", &[], move |it, _| {
            wait(
                kind.of(it, |record| (with.doomed)(&*record.record))?
                    .destroy(),
            )?;
            Ok(true.into())
        });
        let with = writes.clone();
        self.on_record("delete", &[], move |it, _| {
            wait(
                kind.of(it, |record| (with.doomed)(&*record.record))?
                    .delete(),
            )?;
            Ok(true.into())
        });

        let parents = self.parents.clone();
        self.module.set_native_fn("create", move |map: Map| {
            let mut values = (writes.defaults)();
            for given in given(kind, &parents, map)? {
                match given {
                    Given::One(name, value) => {
                        let info = kind.column(name)?;
                        if kind.lock_version == Some(info.name) || info.generated {
                            return Err(error(format!("`{name}` cannot be assigned")));
                        }
                        values.push((info.name, written_bind(kind, info, &value)?));
                    }
                    Given::Keys(name, bind) => values.push((name, bind)),
                    Given::Any(name, _) => return Err(one_value(name)),
                }
            }
            let (db, created) = (database()?, writes.created);
            let (row, values) = (writes.made)(values);
            // In a transaction: a value the model cannot read back (an unknown enum label)
            // fails the insert's `RETURNING`, and no row is left behind.
            wait(async move {
                db.transaction(async |tx| {
                    let record = created(row.insert(values, Erased::new(tx)).await?)?;
                    Ok::<_, crate::Error>((kind.hold)(Held::new(record)))
                })
                .await
            })
        });
    }
}

fn exists(ast: SelectAst) -> ScriptResult<bool> {
    wait(async move {
        let db = Current::get()?;
        crate::query::exists_rows(ast, false, &db).await
    })
}

#[allow(clippy::unnecessary_box_returns)] // rhai's error type
fn one_value(name: &str) -> Box<EvalAltResult> {
    error(format!("`{name}` takes one value"))
}

fn save(kind: &Kind, writes: &Writes, record: &mut Held) -> ScriptResult<()> {
    let sets = changes(kind, record);
    if sets.is_empty() {
        return Ok(());
    }
    // The row as this record read it is the baseline, so a `lock_version` refuses a stale write.
    let row = (writes.edited)(&*record.stored);
    let saved = (writes.saved)(wait(row.update(sets))?).map_err(error)?;
    *record = Held::new(saved);
    Ok(())
}

/// What a `#[console]` method returns, as the script sees it.
pub trait ConsoleValue {
    fn into_script(self) -> Dynamic;
}

impl<M: Model> ConsoleValue for M {
    fn into_script(self) -> Dynamic {
        M::hold(Held::new(Box::new(self)))
    }
}

macro_rules! plain_values {
    ($($ty:ty),*) => {$(
        impl ConsoleValue for $ty {
            fn into_script(self) -> Dynamic {
                Dynamic::from(self)
            }
        }
    )*};
}
plain_values!((), bool, i64, f64, String);

macro_rules! narrow_values {
    ($($ty:ty),*) => {$(
        impl ConsoleValue for $ty {
            fn into_script(self) -> Dynamic {
                i64::try_from(self).map_or_else(|_| Dynamic::from(self.to_string()), Dynamic::from)
            }
        }
    )*};
}
narrow_values!(i8, i16, i32, u8, u16, u32, u64, usize, isize);

impl<M: Model> ConsoleValue for Query<M> {
    fn into_script(self) -> Dynamic {
        M::wrap(self.into_ast())
    }
}

impl<T: ConsoleValue> ConsoleValue for Option<T> {
    fn into_script(self) -> Dynamic {
        self.map_or(Dynamic::UNIT, ConsoleValue::into_script)
    }
}

impl<T: ConsoleValue> ConsoleValue for Vec<T> {
    fn into_script(self) -> Dynamic {
        Dynamic::from_array(self.into_iter().map(ConsoleValue::into_script).collect())
    }
}

/// How `#[console]` turns a return value into a script value, for whatever type it is: a record or
/// plain value, else what serializes, else its `Debug` text. Method resolution picks the first
/// that applies.
pub struct Returned<T>(pub T);

pub trait ReturnedValue {
    fn script(self) -> Dynamic;
}

impl<T: ConsoleValue> ReturnedValue for Returned<T> {
    fn script(self) -> Dynamic {
        self.0.into_script()
    }
}

pub trait ReturnedSerialize {
    fn script(&self) -> Dynamic;
}

impl<T: serde::Serialize> ReturnedSerialize for Returned<T> {
    fn script(&self) -> Dynamic {
        rhai::serde::to_dynamic(&self.0).unwrap_or(Dynamic::UNIT)
    }
}

pub trait ReturnedDebug {
    fn script(&mut self) -> Dynamic;
}

impl<T: std::fmt::Debug> ReturnedDebug for Returned<T> {
    fn script(&mut self) -> Dynamic {
        format!("{:?}", self.0).into()
    }
}

/// How a script value becomes an argument of type `T`, when `T` can be deserialized.
pub struct Argument<T>(PhantomData<T>);

impl<T> Argument<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Default for Argument<T> {
    fn default() -> Self {
        Self::new()
    }
}

pub trait ArgumentDeserialize<T> {
    /// # Errors
    /// When the value is not a `T`.
    fn read(&self, value: &Dynamic) -> ScriptResult<T>;
}

impl<T: serde::de::DeserializeOwned> ArgumentDeserialize<T> for &Argument<T> {
    fn read(&self, value: &Dynamic) -> ScriptResult<T> {
        rhai::serde::from_dynamic(value)
    }
}

pub trait ArgumentOther<T> {
    /// # Errors
    /// Always: the console has no way to make a `T`.
    fn read(&self, value: &Dynamic) -> ScriptResult<T>;
}

impl<T> ArgumentOther<T> for Argument<T> {
    fn read(&self, _value: &Dynamic) -> ScriptResult<T> {
        Err(error(format!(
            "a `{}` cannot be passed from the console",
            std::any::type_name::<T>()
        )))
    }
}

/// What `#[scopes]` and `#[console]` add to a model, when it has neither. Their inherent functions
/// of the same names are picked before these.
pub trait NoHooks<M: Model> {
    fn __console_scopes(_registration: &mut Registration<'_, M>) {}
    fn __console_methods(_registration: &mut Registration<'_, M>) {}
}

impl<M: Model> NoHooks<M> for M {}
