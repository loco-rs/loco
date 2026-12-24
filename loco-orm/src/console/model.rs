//! What `#[model]` registers on the console's engine, written once for every model.
//!
//! A model is a namespace (`Post::find(1)`, `Post::find_by(#{ email: .. })`, `Post::query()`), its
//! records have their columns as properties and their associations as functions
//! (`for c in p.comments() { .. }`), and a query is a value that filters, orders, limits, counts
//! and loads. `#[scopes]` adds its scopes and `#[console]` its marked methods.
//!
//! The generated code only lists what a model has; everything here is generic over the model.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Mutex;

use rhai::{Dynamic, Engine, EvalAltResult, Module};

use super::{error, from_dynamic, to_dynamic, wait, ScriptResult};
use crate::ast::{BinOp, Node, OrderAst};
use crate::exec::{Current, Executor, Suits};
use crate::load::{Cardinality, Relation};
use crate::model::{ColumnInfo, Model, Record, Writable};
use crate::query::Query;
use crate::types::Bind;
use crate::write::{Build, Changes};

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

fn is_opaque<M: Model>(info: &ColumnInfo) -> bool {
    OPAQUE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&(M::TABLE, info.name))
}

fn refuse_opaque<M: Model>(info: &ColumnInfo) -> ScriptResult<()> {
    if is_opaque::<M>(info) {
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
    let name = name.rsplit("::").next().unwrap_or(name);
    on_model.then(|| {
        if BUILT_IN.contains(&name) {
            format!("wrong arguments for `{name}`")
        } else {
            not_callable(name)
        }
    })
}

fn not_callable(name: &str) -> String {
    format!("`{name}` is not callable from the console; mark it #[console]")
}

/// A record in a script.
#[derive(Clone, Debug)]
pub struct ConsoleRecord<M: Model> {
    /// The record as the script sees it, with its assignments.
    record: M,
    /// The row as it was read or last saved: what `save` compares with, and whose
    /// `lock_version` it checks.
    stored: M,
}

impl<M: Model> ConsoleRecord<M> {
    #[must_use]
    pub fn new(record: M) -> Self {
        Self {
            stored: record.clone(),
            record,
        }
    }

    #[must_use]
    pub const fn record(&self) -> &M {
        &self.record
    }

    /// Runs `f` on the record; what it changes is what the script sees, and what `save` writes.
    pub const fn record_mut(&mut self) -> &mut M {
        &mut self.record
    }

    /// After a method that took `&mut self`: what it wrote to the row is now stored. The row is
    /// read again, and each column the record agrees with it on moves the baseline; what differs
    /// is still to be saved. A `lock_version` another writer moved stays, so `save` refuses.
    ///
    /// # Errors
    /// When the row cannot be read.
    pub fn written(&mut self) -> ScriptResult<()> {
        let mut query = ConsoleQuery::new(Query::<M>::new());
        for (at, info) in M::COLUMNS.iter().enumerate() {
            if info.primary_key {
                let Some(bind) = self.record.__bind_at(at) else {
                    return Ok(());
                };
                query = match matches::<M>(info.name, vec![bind]) {
                    Some(node) => query.and(node),
                    None => return Ok(()),
                };
            }
        }
        if M::COLUMNS.iter().all(|c| !c.primary_key) {
            return Ok(());
        }
        let Some(row) = query.load()?.into_iter().next() else {
            return Ok(());
        };
        let agreed: Vec<(&'static str, Bind)> = M::COLUMNS
            .iter()
            .enumerate()
            .filter(|(_, info)| !info.primary_key)
            .filter_map(|(at, info)| {
                let now = row.record.__bind_at(at)?;
                let here = self.record.__bind_at(at)?;
                same(info, &now, &here).then_some((info.name, now))
            })
            .collect();
        self.stored = self.stored.__with_binds(&agreed);
        Ok(())
    }

    fn bind(&self, column: &str) -> Option<Bind> {
        self.record.__bind_at(index::<M>(column)?)
    }

    /// Assigns a column, refusing a value the model's field cannot hold.
    fn assign(&mut self, info: &'static ColumnInfo, value: &Dynamic) -> ScriptResult<()> {
        if info.primary_key || info.readonly || info.generated || M::LOCK_VERSION == Some(info.name)
        {
            return Err(error(format!(
                "`{}` of {} cannot be assigned",
                info.field,
                M::NAME
            )));
        }
        let bind = written_bind::<M>(info, value)?;
        let before = self.bind(info.name);
        let record = self.record.__with_binds(&[(info.name, bind.clone())]);
        let kept = index::<M>(info.name).and_then(|at| record.__bind_at(at));
        // A field that cannot hold the value keeps what it had; one that can may give it back in
        // another form (a numeric, a typed JSON document).
        let refused = kept.as_ref().is_none_or(|kept| {
            !same(info, kept, &bind)
                && before.as_ref() == Some(kept)
                && to_dynamic(kept).to_string() != to_dynamic(&bind).to_string()
        });
        if refused {
            return Err(error(format!(
                "`{}` of {} cannot hold {value:?}",
                info.field,
                M::NAME
            )));
        }
        self.record = record;
        Ok(())
    }

    /// The columns that differ from the stored row.
    fn changes(&self) -> Vec<(&'static str, Bind)> {
        M::COLUMNS
            .iter()
            .enumerate()
            .filter(|(_, info)| {
                !info.primary_key
                    && !info.readonly
                    && !info.generated
                    && M::LOCK_VERSION != Some(info.name)
            })
            .filter_map(|(at, info)| {
                let now = self.record.__bind_at(at)?;
                let was = self.stored.__bind_at(at)?;
                (!same(info, &now, &was)).then_some((info.name, now))
            })
            .collect()
    }

    /// The column as the script reads it: an encrypted one as its plaintext.
    fn read(&self, at: usize, info: &ColumnInfo) -> Dynamic {
        if is_opaque::<M>(info) {
            return "[FILTERED]".into();
        }
        let Some(bind) = self.record.__bind_at(at) else {
            return Dynamic::UNIT;
        };
        match plaintext(info, &bind) {
            Some(text) => text.into(),
            None => to_dynamic(&bind),
        }
    }

    /// The columns as a script map, with filtered and encrypted ones masked.
    fn attributes(&self) -> rhai::Map {
        M::COLUMNS
            .iter()
            .enumerate()
            .map(|(at, info)| {
                let value = self.record.__bind_at(at).map_or(Dynamic::UNIT, |bind| {
                    let hidden = is_opaque::<M>(info)
                        || info.encryption.is_some() && !matches!(bind, Bind::Null(_))
                        || crate::inspect::attribute::<M>(info.field, &bind) == "[FILTERED]";
                    if hidden {
                        "[FILTERED]".into()
                    } else {
                        to_dynamic(&bind)
                    }
                });
                (property::<M>(info).into(), value)
            })
            .collect()
    }
}

/// The entered console's database.
fn database() -> ScriptResult<crate::exec::Db> {
    super::HERE
        .with(|here| here.borrow().as_ref().map(|runtime| runtime.db.clone()))
        .ok_or_else(|| error("no console is running on this thread"))
}

fn index<M: Model>(column: &str) -> Option<usize> {
    M::COLUMNS.iter().position(|c| c.name == column)
}

/// The name a script uses for a column: its field, or the column name when one field has several
/// (a polymorphic reference's kind and key).
fn property<M: Model>(info: &ColumnInfo) -> &'static str {
    if M::COLUMNS.iter().filter(|c| c.field == info.field).count() > 1 {
        info.name
    } else {
        info.field
    }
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
fn written_bind<M: Model>(info: &ColumnInfo, value: &Dynamic) -> ScriptResult<Bind> {
    refuse_opaque::<M>(info)?;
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
fn matched_binds<M: Model>(info: &ColumnInfo, value: &Dynamic) -> ScriptResult<Vec<Bind>> {
    refuse_opaque::<M>(info)?;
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

/// A query in a script: the dynamic query value.
#[derive(Clone)]
pub struct ConsoleQuery<M: Model>(Query<M>);

impl<M: Model> ConsoleQuery<M> {
    #[must_use]
    pub const fn new(query: Query<M>) -> Self {
        Self(query)
    }

    fn load(self) -> ScriptResult<Vec<ConsoleRecord<M>>> {
        Ok(wait(self.0.all())?
            .into_iter()
            .map(ConsoleRecord::new)
            .collect())
    }

    fn array(self) -> ScriptResult<rhai::Array> {
        Ok(self.load()?.into_iter().map(Dynamic::from).collect())
    }

    /// The first `limit` rows, and how many more there are (counted only then).
    fn first_rows(self, limit: i64) -> ScriptResult<rhai::Map> {
        if limit == i64::MAX {
            return Ok([
                ("rows".into(), self.array()?.into()),
                ("more".into(), 0_i64.into()),
            ]
            .into_iter()
            .collect());
        }
        let limit = rows(limit)?;
        let own = self.0.clone().into_ast().limit;
        let one_more = limit.saturating_add(1);
        let mut found = self
            .clone()
            .limit(own.map_or(one_more, |own| own.min(one_more)))
            .array()?;
        let shown = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = if found.len() > shown {
            found.truncate(shown);
            // At least the one that was loaded.
            (self.count()? - i64::try_from(shown).unwrap_or(i64::MAX)).max(1)
        } else {
            0
        };
        Ok(
            [("rows".into(), found.into()), ("more".into(), more.into())]
                .into_iter()
                .collect(),
        )
    }

    /// The first row as the query stands (no ordering added).
    fn one(self) -> ScriptResult<Dynamic> {
        let mut ast = self.0.into_ast();
        ast.cap(1);
        Ok(Self(Query::from_ast(ast))
            .load()?
            .into_iter()
            .next()
            .map_or(Dynamic::UNIT, Dynamic::from))
    }

    fn end(self, last: bool) -> ScriptResult<Dynamic> {
        let db = database()?;
        let found = if last {
            wait(self.0.last_unchecked(&db))?
        } else {
            wait(self.0.first_unchecked(&db))?
        };
        Ok(found.map_or(Dynamic::UNIT, |record| {
            Dynamic::from(ConsoleRecord::new(record))
        }))
    }

    /// The values of `columns`, one entry per row: the value itself for one column, an array for
    /// several (Rails `pluck`). The rows are read whole, so a value is what the record shows.
    fn pluck(self, columns: &[Dynamic]) -> ScriptResult<rhai::Array> {
        let columns = columns
            .iter()
            .map(|name| {
                let name = name
                    .clone()
                    .into_immutable_string()
                    .map_err(|_| error("pluck takes column names, as text"))?;
                let info = column::<M>(&name)?;
                index::<M>(info.name)
                    .map(|at| (at, info))
                    .ok_or_else(|| error(format!("{} has no column `{name}`", M::NAME)))
            })
            .collect::<ScriptResult<Vec<_>>>()?;
        let values = |record: &ConsoleRecord<M>| match columns.as_slice() {
            [(at, info)] => record.read(*at, info),
            several => several
                .iter()
                .map(|(at, info)| record.read(*at, info))
                .collect::<Vec<_>>()
                .into(),
        };
        Ok(self.load()?.iter().map(values).collect())
    }

    fn none(self) -> Self {
        Self(self.0.none())
    }

    fn count(self) -> ScriptResult<i64> {
        wait(self.0.count())
    }

    fn and(self, node: Node) -> Self {
        let mut ast = self.0.into_ast();
        ast.and_filter(node);
        Self(Query::from_ast(ast))
    }

    fn ordered(self, column: &'static str, desc: bool) -> Self {
        let mut ast = self.0.into_ast();
        ast.order.push(OrderAst {
            expr: column_node::<M>(column),
            desc,
            nulls: None,
            bare: false,
        });
        Self(Query::from_ast(ast))
    }

    fn limit(self, rows: u64) -> Self {
        Self(self.0.limit(rows))
    }

    fn offset(self, rows: u64) -> Self {
        let mut ast = self.0.into_ast();
        ast.offset = Some(rows);
        Self(Query::from_ast(ast))
    }
}

impl<M: Model> IntoIterator for ConsoleQuery<M> {
    type Item = ScriptResult<ConsoleRecord<M>>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        match self.load() {
            Ok(records) => records.into_iter().map(Ok).collect::<Vec<_>>(),
            Err(failed) => vec![Err(failed)],
        }
        .into_iter()
    }
}

/// `M::query()` with its default scope, without the eager loads the model declares: the console
/// reads associations when a script asks for them.
fn plain<M: Model>() -> Query<M> {
    Query::from_ast(M::query().into_ast())
}

const fn column_node<M: Model>(column: &'static str) -> Node {
    Node::Column {
        table: M::TABLE,
        column,
    }
}

/// The column of `M` the script names, by field or column name.
fn column<M: Model>(name: &str) -> ScriptResult<&'static ColumnInfo> {
    M::COLUMNS
        .iter()
        .find(|c| property::<M>(c) == name || c.name == name)
        .ok_or_else(|| error(format!("{} has no column `{name}`", M::NAME)))
}

/// The `belongs_to`s of a model, shared by every function that takes a map: they are named after
/// those functions are registered.
type Parents = Rc<RefCell<Vec<Parent>>>;

/// What a `belongs_to` turns a record into: the values of its key columns.
struct Parent {
    name: &'static str,
    /// The columns of this model, matched by position with the values.
    keys: Vec<&'static str>,
    #[allow(clippy::type_complexity)]
    values: Box<dyn Fn(&Dynamic) -> Option<Vec<Bind>>>,
}

/// `#{ title: "x", user: ann }` as columns and values. `None` is SQL `NULL`; an array is kept
/// apart for `IN`.
enum Given {
    /// A value to assign, or the binds a matching row may hold.
    One(&'static str, Dynamic),
    Keys(&'static str, Bind),
    Any(&'static str, rhai::Array),
}

fn given<M: Model>(parents: &Parents, map: rhai::Map) -> ScriptResult<Vec<Given>> {
    let parents = parents.borrow();
    let mut given = Vec::new();
    for (name, value) in map {
        if let Some(parent) = parents.iter().find(|p| p.name == name.as_str()) {
            let binds = if value.is_unit() {
                parent
                    .keys
                    .iter()
                    .map(|key| Ok(Bind::Null(column::<M>(key)?.logical)))
                    .collect::<ScriptResult<Vec<_>>>()?
            } else {
                (parent.values)(&value)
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
        let info = column::<M>(&name)?;
        match value.clone().try_cast::<rhai::Array>() {
            Some(items) => given.push(Given::Any(info.name, items)),
            None => given.push(Given::One(info.name, value)),
        }
    }
    Ok(given)
}

/// `column IN (binds)`, with `IS NULL` for the `NULL`s; `None` when nothing can match.
fn matches<M: Model>(column: &'static str, binds: Vec<Bind>) -> Option<Node> {
    let (nulls, values): (Vec<_>, Vec<_>) = binds
        .into_iter()
        .partition(|bind| matches!(bind, Bind::Null(_)));
    let node = || column_node::<M>(column);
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

/// `query` narrowed by `map`, as Rails' `where(hash)`.
fn narrowed<M: Model>(
    mut query: ConsoleQuery<M>,
    parents: &Parents,
    map: rhai::Map,
) -> ScriptResult<ConsoleQuery<M>> {
    for given in given::<M>(parents, map)? {
        let (column_name, binds) = match given {
            Given::Keys(name, bind) => (name, vec![bind]),
            Given::One(name, value) => (name, matched_binds::<M>(column::<M>(name)?, &value)?),
            Given::Any(name, items) => {
                let info = column::<M>(name)?;
                let mut binds = Vec::new();
                for item in &items {
                    binds.extend(matched_binds::<M>(info, item)?);
                }
                (name, binds)
            }
        };
        query = match matches::<M>(column_name, binds) {
            Some(node) => query.and(node),
            None => query.none(),
        };
    }
    Ok(query)
}

/// `order("title")`, `order("created_at desc, id")`.
fn order_by<M: Model>(mut query: ConsoleQuery<M>, terms: &str) -> ScriptResult<ConsoleQuery<M>> {
    for term in terms.split(',') {
        let mut words = term.split_whitespace();
        let name = words.next().unwrap_or_default();
        let desc = direction(words.next().unwrap_or("asc"))?;
        if words.next().is_some() {
            return Err(error(format!("cannot order by `{term}`")));
        }
        query = query.ordered(column::<M>(name)?.name, desc);
    }
    Ok(query)
}

/// `order(#{ created_at: "desc" })`.
fn order_by_map<M: Model>(
    mut query: ConsoleQuery<M>,
    terms: rhai::Map,
) -> ScriptResult<ConsoleQuery<M>> {
    for (name, way) in terms {
        let way = way
            .into_immutable_string()
            .map_err(|_| error("order takes `\"asc\"` or `\"desc\"`"))?;
        query = query.ordered(column::<M>(&name)?.name, direction(&way)?);
    }
    Ok(query)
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

fn record_of<M: Model>(value: &Dynamic) -> Option<ConsoleRecord<M>> {
    value.clone().try_cast::<ConsoleRecord<M>>()
}

/// One model being registered. `#[model]` makes one, names what the model has and
/// [finishes](Self::finish) it.
pub struct Registration<'e, M: Model> {
    engine: &'e mut Engine,
    name: &'static str,
    module: Module,
    parents: Parents,
    _model: PhantomData<fn() -> M>,
}

impl<'e, M: Model> Registration<'e, M> {
    /// Starts on the model `name` (`"Post"`): its record type and columns.
    pub fn new(engine: &'e mut Engine, name: &'static str) -> Self {
        MODELS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(name);
        engine.register_type_with_name::<ConsoleRecord<M>>(name);
        engine.register_type_with_name::<ConsoleQuery<M>>(&format!("{name}Query"));
        for (at, info) in M::COLUMNS.iter().enumerate() {
            let name = property::<M>(info);
            engine.register_get(name, move |it: &mut ConsoleRecord<M>| it.read(at, info));
            engine.register_set(name, move |it: &mut ConsoleRecord<M>, value: Dynamic| {
                it.assign(info, &value)
            });
        }
        engine
            .register_fn("inspect", |it: &mut ConsoleRecord<M>| it.record.inspect())
            .register_fn("to_string", |it: &mut ConsoleRecord<M>| it.record.inspect())
            .register_fn("to_json", |it: &mut ConsoleRecord<M>| it.attributes())
            .register_fn("attributes", |it: &mut ConsoleRecord<M>| it.attributes());
        Self {
            engine,
            name,
            module: Module::new(),
            parents: Parents::default(),
            _model: PhantomData,
        }
    }

    /// Keeps the console off the column of the field `name`; see [`OPAQUE`].
    pub fn opaque(&mut self, name: &'static str) {
        if let Some(info) = M::COLUMNS.iter().find(|c| c.field == name) {
            OPAQUE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert((M::TABLE, info.name));
        }
    }

    /// An association: `post.comments()` is a query, `post.user()` a record or `()`. A
    /// `belongs_to` can also be named in conditions (`filter(#{ user: ann })`).
    pub fn relation<R: Relation<Source = M>>(&mut self, _relation: R) {
        let single = <R::Card as Cardinality>::SINGLE;
        self.engine.register_fn(
            R::NAME,
            move |it: &mut ConsoleRecord<M>| -> ScriptResult<Dynamic> {
                let query = match R::source_key(&it.record) {
                    Some(key) => crate::query::related_query_of::<R>(&it.record, &key),
                    None => Query::<R::Target>::new().none(),
                };
                let query = ConsoleQuery::new(query);
                if single {
                    query.one()
                } else {
                    Ok(Dynamic::from(query))
                }
            },
        );
        if R::KIND != "belongs_to" {
            return;
        }
        let Some(hop) = R::hops().into_iter().next() else {
            return;
        };
        let targets = hop.to_cols();
        self.parents.borrow_mut().push(Parent {
            name: R::NAME,
            keys: hop.source_cols(),
            values: Box::new(move |value| {
                let parent = record_of::<R::Target>(value)?;
                targets.iter().map(|column| parent.bind(column)).collect()
            }),
        });
    }

    /// A scope without arguments: `Post::published()` and `query.published()`.
    pub fn scope0(&mut self, name: &'static str, scope: fn(Query<M>) -> Query<M>) {
        self.module
            .set_native_fn(name, move || Ok(ConsoleQuery::new(scope(plain::<M>()))));
        self.engine
            .register_fn(name, move |it: &mut ConsoleQuery<M>| {
                ConsoleQuery(scope(it.0.clone()))
            });
    }

    /// A scope with one argument.
    pub fn scope1(
        &mut self,
        name: &'static str,
        scope: fn(Query<M>, Dynamic) -> ScriptResult<Query<M>>,
    ) {
        self.module.set_native_fn(name, move |a: Dynamic| {
            scope(plain::<M>(), a).map(ConsoleQuery::new)
        });
        self.engine
            .register_fn(name, move |it: &mut ConsoleQuery<M>, a: Dynamic| {
                scope(it.0.clone(), a).map(ConsoleQuery::new)
            });
    }

    /// A scope with two arguments.
    pub fn scope2(
        &mut self,
        name: &'static str,
        scope: fn(Query<M>, Dynamic, Dynamic) -> ScriptResult<Query<M>>,
    ) {
        self.module
            .set_native_fn(name, move |a: Dynamic, b: Dynamic| {
                scope(plain::<M>(), a, b).map(ConsoleQuery::new)
            });
        self.engine.register_fn(
            name,
            move |it: &mut ConsoleQuery<M>, a: Dynamic, b: Dynamic| {
                scope(it.0.clone(), a, b).map(ConsoleQuery::new)
            },
        );
    }

    /// A `#[console]` method of a record.
    pub fn method0(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>) -> ScriptResult<Dynamic>,
    ) {
        self.engine.register_fn(name, method);
    }

    /// A `#[console]` method of a record with one argument.
    pub fn method1(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.engine.register_fn(name, method);
    }

    /// A `#[console]` method of a record with two arguments.
    pub fn method2(
        &mut self,
        name: &'static str,
        method: fn(&mut ConsoleRecord<M>, Dynamic, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.engine.register_fn(name, method);
    }

    /// A `#[console]` function of the model: `Post::publish_all()`.
    pub fn function0(&mut self, name: &'static str, function: fn() -> ScriptResult<Dynamic>) {
        self.module.set_native_fn(name, function);
    }

    /// A `#[console]` function of the model with one argument.
    pub fn function1(
        &mut self,
        name: &'static str,
        function: fn(Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.module.set_native_fn(name, function);
    }

    /// A `#[console]` function of the model with two arguments.
    pub fn function2(
        &mut self,
        name: &'static str,
        function: fn(Dynamic, Dynamic) -> ScriptResult<Dynamic>,
    ) {
        self.module.set_native_fn(name, function);
    }

    /// A method of a `#[console]` block that is not marked: calling it says how to allow it.
    pub fn hidden(&mut self, name: &'static str, arguments: usize) {
        let refuse = move || -> ScriptResult<Dynamic> { Err(error(not_callable(name))) };
        match arguments {
            0 => {
                self.engine
                    .register_fn(name, move |_: &mut ConsoleRecord<M>| refuse());
            }
            1 => {
                self.engine
                    .register_fn(name, move |_: &mut ConsoleRecord<M>, _: Dynamic| refuse());
            }
            _ => {
                self.engine.register_fn(
                    name,
                    move |_: &mut ConsoleRecord<M>, _: Dynamic, _: Dynamic| refuse(),
                );
            }
        }
    }

    /// The namespace and the query value. Call last: conditions know the associations named.
    pub fn finish(mut self) {
        self.queries();
        self.conditions();
        self.engine
            .register_static_module(self.name, self.module.into());
    }

    fn queries(&mut self) {
        let all = || ConsoleQuery::new(plain::<M>());
        self.module.set_native_fn("query", move || Ok(all()));
        self.module.set_native_fn("all", move || all().array());
        self.module.set_native_fn("count", move || all().count());
        self.module
            .set_native_fn("limit", move |n: i64| Ok(all().limit(rows(n)?)));
        self.module
            .set_native_fn("order", move |terms: rhai::ImmutableString| {
                order_by(all(), &terms)
            });
        self.module
            .set_native_fn("order", move |terms: rhai::Map| order_by_map(all(), terms));
        self.module
            .set_native_fn("pluck", move |name: rhai::ImmutableString| {
                all().pluck(&[name.into()])
            });
        self.module
            .set_native_fn("pluck", move |names: rhai::Array| all().pluck(&names));
        self.engine
            .register_fn(
                "pluck",
                |it: &mut ConsoleQuery<M>, name: rhai::ImmutableString| {
                    it.clone().pluck(&[name.into()])
                },
            )
            .register_fn("pluck", |it: &mut ConsoleQuery<M>, names: rhai::Array| {
                it.clone().pluck(&names)
            });
        self.engine
            .register_iterator_result::<ConsoleQuery<M>, ConsoleRecord<M>>();
        self.engine
            .register_fn("all", |it: &mut ConsoleQuery<M>| it.clone().array())
            .register_fn("to_a", |it: &mut ConsoleQuery<M>| it.clone().array())
            .register_fn("count", |it: &mut ConsoleQuery<M>| it.clone().count())
            .register_fn("len", |it: &mut ConsoleQuery<M>| it.clone().count())
            .register_fn("exists", |it: &mut ConsoleQuery<M>| {
                wait(it.0.clone().exists())
            })
            .register_fn("is_empty", |it: &mut ConsoleQuery<M>| {
                wait(it.0.clone().exists()).map(|exists| !exists)
            })
            .register_fn("limit", |it: &mut ConsoleQuery<M>, n: i64| {
                rows(n).map(|n| it.clone().limit(n))
            })
            .register_fn("offset", |it: &mut ConsoleQuery<M>, n: i64| {
                rows(n).map(|n| it.clone().offset(n))
            })
            .register_fn(
                "order",
                |it: &mut ConsoleQuery<M>, terms: rhai::ImmutableString| {
                    order_by(it.clone(), &terms)
                },
            )
            .register_fn("order", |it: &mut ConsoleQuery<M>, terms: rhai::Map| {
                order_by_map(it.clone(), terms)
            })
            .register_fn(
                "inspect",
                |it: &mut ConsoleQuery<M>| -> ScriptResult<String> {
                    let limit = it.0.clone().into_ast().limit;
                    let shown = SHOWN as u64 + 1;
                    let records = it
                        .clone()
                        .limit(limit.map_or(shown, |limit| limit.min(shown)))
                        .load()?;
                    let mut text: Vec<String> = records
                        .iter()
                        .take(SHOWN)
                        .map(|it| it.record.inspect())
                        .collect();
                    if records.len() > SHOWN {
                        text.push("..".to_string());
                    }
                    Ok(format!("[{}]", text.join(", ")))
                },
            )
            .register_fn("first_rows", |it: &mut ConsoleQuery<M>, limit: i64| {
                it.clone().first_rows(limit)
            })
            .register_fn("to_json", |it: &mut ConsoleQuery<M>| it.clone().array());
    }

    fn conditions(&mut self) {
        let parents = &self.parents;
        let all = || ConsoleQuery::new(plain::<M>());
        let by = parents.clone();
        self.module
            .set_native_fn("filter", move |map: rhai::Map| narrowed(all(), &by, map));
        let by = parents.clone();
        self.module.set_native_fn("find_by", move |map: rhai::Map| {
            narrowed(all(), &by, map)?.one()
        });
        let by = parents.clone();
        self.engine
            .register_fn("filter", move |it: &mut ConsoleQuery<M>, map: rhai::Map| {
                narrowed(it.clone(), &by, map)
            });
        let by = parents.clone();
        self.engine.register_fn(
            "find_by",
            move |it: &mut ConsoleQuery<M>, map: rhai::Map| narrowed(it.clone(), &by, map)?.one(),
        );
        let keys: Vec<&'static ColumnInfo> = M::COLUMNS.iter().filter(|c| c.primary_key).collect();
        if !keys.is_empty() {
            let keys = Rc::new(keys);
            let find = move |mut query: ConsoleQuery<M>, id: Dynamic| -> ScriptResult<Dynamic> {
                // A composite key is an array, in the key's order.
                let values = match id.clone().try_cast::<rhai::Array>() {
                    Some(values) if keys.len() > 1 => values,
                    _ => vec![id.clone()],
                };
                if values.len() != keys.len() {
                    return Err(error(format!(
                        "{} is found by {} key values",
                        M::NAME,
                        keys.len()
                    )));
                }
                for (key, value) in keys.iter().zip(&values) {
                    query = match matches::<M>(key.name, matched_binds::<M>(key, value)?) {
                        Some(node) => query.and(node),
                        None => query.none(),
                    };
                }
                let found = query.one()?;
                if found.is_unit() {
                    let names: Vec<_> = keys.iter().map(|k| k.field).collect();
                    return Err(error(format!(
                        "Couldn't find {} with '{}'={id}",
                        M::NAME,
                        names.join(", ")
                    )));
                }
                Ok(found)
            };
            let on_query = find.clone();
            self.module
                .set_native_fn("find", move |id: Dynamic| find(all(), id));
            self.engine
                .register_fn("find", move |it: &mut ConsoleQuery<M>, id: Dynamic| {
                    on_query(it.clone(), id)
                });
        }
        self.module.set_native_fn("first", move || all().end(false));
        self.module.set_native_fn("last", move || all().end(true));
        self.engine
            .register_fn("first", |it: &mut ConsoleQuery<M>| it.clone().end(false))
            .register_fn("last", |it: &mut ConsoleQuery<M>| it.clone().end(true));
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
    pub fn writable(&mut self, defaults: fn() -> Vec<(&'static str, Bind)>) {
        self.engine
            .register_fn("save", |it: &mut ConsoleRecord<M>| -> ScriptResult<bool> {
                save(it)?;
                Ok(true)
            });
        let parents = self.parents.clone();
        self.engine.register_fn(
            "update",
            move |it: &mut ConsoleRecord<M>, map: rhai::Map| -> ScriptResult<bool> {
                let mut next = it.clone();
                for given in given::<M>(&parents, map)? {
                    match given {
                        Given::One(name, value) => next.assign(column::<M>(name)?, &value)?,
                        Given::Keys(name, bind) => {
                            next.assign(column::<M>(name)?, &to_dynamic(&bind))?;
                        }
                        Given::Any(name, _) => {
                            return Err(error(format!("`{name}` takes one value")))
                        }
                    }
                }
                save(&mut next)?;
                *it = next;
                Ok(true)
            },
        );
        self.engine.register_fn(
            "destroy",
            |it: &mut ConsoleRecord<M>| -> ScriptResult<bool> {
                wait(it.record.clone().destroy())?;
                Ok(true)
            },
        );
        self.engine.register_fn(
            "delete",
            |it: &mut ConsoleRecord<M>| -> ScriptResult<bool> {
                wait(it.record.clone().delete())?;
                Ok(true)
            },
        );
        let parents = self.parents.clone();
        self.module.set_native_fn(
            "create",
            move |map: rhai::Map| -> ScriptResult<ConsoleRecord<M>> {
                let mut values = defaults();
                for given in given::<M>(&parents, map)? {
                    match given {
                        Given::One(name, value) => {
                            let info = column::<M>(name)?;
                            if M::LOCK_VERSION == Some(info.name) || info.generated {
                                return Err(error(format!("`{name}` cannot be assigned")));
                            }
                            values.push((info.name, written_bind::<M>(info, &value)?));
                        }
                        Given::Keys(name, bind) => values.push((name, bind)),
                        Given::Any(name, _) => {
                            return Err(error(format!("`{name}` takes one value")))
                        }
                    }
                }
                // In a transaction: a value the model cannot read back (an unknown enum label)
                // fails the insert's `RETURNING`, and no row is left behind.
                let db = database()?;
                wait(async {
                    db.transaction(async |tx| Build::<M>::__start(values).create().on(tx).await)
                        .await
                })
                .map(ConsoleRecord::new)
            },
        );
    }
}

fn save<M>(it: &mut ConsoleRecord<M>) -> ScriptResult<()>
where
    M: Record + Writable,
    Current: Executor + Suits<<M as Model>::Write>,
{
    let sets = it.changes();
    if sets.is_empty() {
        return Ok(());
    }
    // The row as this record read it is the baseline, so a `lock_version` refuses a stale write.
    let mut changes = Changes::<M, crate::write::OneRow>::for_record(it.stored.clone());
    for (column, bind) in sets {
        changes = changes.set_named(column, bind);
    }
    *it = ConsoleRecord::new(wait(changes.update())?);
    Ok(())
}

/// What a `#[console]` method returns, as the script sees it.
pub trait ConsoleValue {
    fn into_script(self) -> Dynamic;
}

impl<M: Model> ConsoleValue for M {
    fn into_script(self) -> Dynamic {
        Dynamic::from(ConsoleRecord::new(self))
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
        Dynamic::from(ConsoleQuery::new(self))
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
