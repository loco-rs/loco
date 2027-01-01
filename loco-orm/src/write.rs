//! Writes: create, update and delete. Every statement is built from the
//! model's metadata; values are always binds.

mod build;
mod row;
mod steps;
pub use build::{put_morph, Build, BuildValue, SetKey};
mod changeset;
mod input;
pub use changeset::{ChangeSet, ChangeSetMany, ChangeSetOne};
pub use input::{cast_enum, AssembledInput, CastInput, ComposedParts};
mod assoc;
pub(crate) mod counters;
pub(crate) mod fields;
pub use counters::{CounterCache, CounterReset, Counters};
pub(crate) mod graph;
#[cfg(feature = "console")]
pub(crate) mod held;
mod nested;
pub(crate) mod probe;
mod shapes;
pub(crate) mod unsaved;
mod watch;
pub(crate) use assoc::create_via;
pub use assoc::{
    Assoc, BelongsToOf, Built, Collection, CollectionIds, Entry, HabtmOf, HasManyOf, HasOneOf,
    HookedRows, JoinHooks, JoinRows, Joined, KeyedRows, MorphOf, MorphVia, Owns, PartialRow, RelOf,
    ScopedMany, Strictly, TargetMember, ThroughJoin, ThroughManyOf, ThroughOneOf, ThroughSource,
    UnkeyedRows,
};
pub use assoc::{CreateVia, LinkFn, LinkHabtm, LinkOf, NoLink};
pub(crate) use graph::validates as validates_children;

pub use graph::{
    index_nested_attribute_errors, set_index_nested_attribute_errors, Attached, Belongs,
    BelongsBoth, BelongsMorph, Destroy, Destroyed, Graph, HabtmKid, Has, InnerError, IntoChild,
    Kid, Kids, LoadedTarget, Member, NestedError, NewValues, Owner, Parent, Pending, RawTarget,
    SetIds, Shared, Sibling, SiblingMark, Through,
};
pub use nested::{
    __validate_entries, nested_flag, nested_key, nested_nullable, IntoEntries, Nested, NestedMany,
    NestedModel, NestedParams, NestedRel, ScopedGraph,
};
pub use unsaved::Unsaved;
pub mod callbacks;
pub mod dirty;
pub mod tracked;

use std::marker::PhantomData;
use std::sync::OnceLock;

use crate::ast::{BinOp, DeleteAst, Func, InsertAst, Node, SelectAst, Statement, UpdateAst};
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::exec::{AsPrimary, Deferred, Erased, Executor, MultiStatement, Suits};
use crate::expr::morph_id_columns;
use crate::model::{
    key_filter, Column, Draft, DraftCore, DraftSlot, Keyed, Model, Morph, Op, Prepared, StaticKind,
    Writable,
};
use crate::names::Names;
use crate::query::Projection;
use crate::types::{AttributeInput, Bind, EnumLabels, LogicalType, SqlType, Timestamp};
use crate::validate::{DecimalInput, Number};
use dirty::{AttributeChange, ColumnRef, Key, Saved, Wrote};
use row::{
    Begun, Create, Creating, Destroys, Edit, KeyedRow, Kind, New, Row, Sets, Update, Updating,
    Values,
};

pub(crate) fn column_names(model: &crate::facts::Facts) -> Vec<&'static str> {
    if model.select_star {
        // Every column the table has now (a removed column reads as NULL).
        return vec!["*"];
    }
    model
        .columns
        .iter()
        .map(|c| crate::pg_value::returning_name(c.name, c.logical))
        .collect()
}

/// The clock reading as the bind a managed timestamp column stores: a `Timestamp`
/// column gets the instant, a `NaiveDateTime` column its UTC wall clock, a `Date` column
/// (Rails' `updated_on` on a date column) its UTC date.
pub(crate) fn stamp_bind(model: &crate::facts::Facts, column: &str, now: Timestamp) -> Bind {
    crate::model::column_info(model.columns, column)
        .map_or_else(|| now.to_bind(), |c| stamp_of(c.logical, now))
}

/// `now` as a value of a timestamp column of this type.
fn stamp_of(logical: LogicalType, now: Timestamp) -> Bind {
    match logical {
        LogicalType::NaiveDateTime => Bind::NaiveDateTime(now.naive_utc()),
        LogicalType::Date => Bind::Date(now.date_naive()),
        _ => now.to_bind(),
    }
}

/// `column = column + 1` for a lock version or a counter. A nullable lock column holding
/// NULL counts as 0 (Rails' lock type reads NULL as 0): `COALESCE(column, 0) + 1`.
fn bumped(model: &crate::facts::Facts, column: &'static str, current: &Bind) -> Node {
    let (one, zero) = match current {
        Bind::I64(_) | Bind::Null(LogicalType::BigInt) => (Bind::I64(1), Bind::I64(0)),
        _ => (Bind::I32(1), Bind::I32(0)),
    };
    let base = Node::column(model.table, column);
    let base = if matches!(current, Bind::Null(_)) {
        Node::Func(Func::Coalesce, vec![base, Node::Bind(zero)])
    } else {
        base
    };
    base.binary(BinOp::Add, Node::Bind(one))
}

/// The `SET` a write of rows it has not read adds for a locked model, as Rails' `update_all` does
/// (`COALESCE(lock, 0) + 1`; the `COALESCE` only when the column can hold NULL). `None` for a
/// model without `#[lock_version]`.
fn lock_moved(model: &crate::facts::Facts) -> Option<(&'static str, Node)> {
    let column = model.lock_version?;
    let info = crate::model::column_info(model.columns, column);
    let logical = info.map_or(LogicalType::Integer, |c| c.logical);
    let current = match (info.is_some_and(|c| c.nullable), logical) {
        (true, logical) => Bind::Null(logical),
        (false, LogicalType::BigInt) => Bind::I64(0),
        _ => Bind::I32(0),
    };
    Some((column, bumped(model, column, &current)))
}

/// The value [`bumped`] leaves in a lock column that held `current` (NULL counts as 0); `None`
/// when it would overflow.
fn bumped_value(current: &Bind) -> Option<Bind> {
    match current {
        Bind::I64(v) => v.checked_add(1).map(Bind::I64),
        Bind::I32(v) => v.checked_add(1).map(Bind::I32),
        Bind::Null(LogicalType::BigInt) => Some(Bind::I64(1)),
        Bind::Null(_) => Some(Bind::I32(1)),
        _ => None,
    }
}

/// The record a `RETURNING`-free update of `sets` leaves, worked out in memory: each bind set
/// applied, and the lock column at `bump`. `None` when a set is an expression other than the
/// lock bump, or a set value does not read back from the record as it was written (a column
/// the record holds in another form): that update reads its row back instead.
#[cfg(test)]
fn updated_in_memory<M: Model>(
    record: &M,
    sets: &[(&'static str, Node)],
    bump: Option<(&'static str, Bind)>,
) -> Option<M> {
    let binds = memory_binds(sets, bump)?;
    let mut row = record.clone();
    put_in_memory(&mut row, &binds).then_some(row)
}

/// Set `binds` on a record: `false` when it reads one of them back in another form.
fn put_in_memory(record: &mut dyn Row, binds: &[(&'static str, Bind)]) -> bool {
    row::put_all(record, binds);
    let kind = record.kind();
    held_as_written(
        kind.facts,
        binds.iter().map(|(name, bind)| (*name, bind)),
        &|at| record.bound(at),
        kind.normalize,
    )
}

/// The binds an update of the record in memory applies, `None` when a set is not a plain value.
fn memory_binds(
    sets: &[(&'static str, Node)],
    bump: Option<(&'static str, Bind)>,
) -> Option<Vec<(&'static str, Bind)>> {
    let mut binds: Vec<(&'static str, Bind)> = Vec::with_capacity(sets.len());
    for (name, node) in sets {
        match node {
            Node::Bind(bind) if canonicalised_by_the_server(bind) => return None,
            Node::Bind(bind) => binds.push((name, bind.clone())),
            _ if bump.as_ref().is_some_and(|(column, _)| column == name) => {}
            _ => return None,
        }
    }
    binds.extend(bump);
    Some(binds)
}

/// An update of the record itself, as [`put_in_memory`] on a copy. `false` when the row has to be read back: the
/// columns `sets` names may then hold anything.
fn updated_in_place(record: &mut dyn Row, sets: &[(&'static str, Node)]) -> bool {
    for (name, node) in sets {
        match node {
            Node::Bind(bind) if !canonicalised_by_the_server(bind) => record.put(name, bind),
            _ => return false,
        }
    }
    let kind = record.kind();
    held_as_written(
        kind.facts,
        sets.iter().filter_map(|(name, node)| match node {
            Node::Bind(bind) => Some((*name, bind)),
            _ => None,
        }),
        &|at| record.bound(at),
        kind.normalize,
    )
}

/// Whether a record reads every bind back as it was written.
fn held_as_written<'a>(
    model: &crate::facts::Facts,
    mut binds: impl Iterator<Item = (&'static str, &'a Bind)>,
    held: &dyn Fn(usize) -> Option<Bind>,
    normalize: Option<fn(&str, Bind) -> Bind>,
) -> bool {
    binds.all(|(name, bind)| {
        crate::model::column_index(model.columns, name)
            .and_then(held)
            .is_some_and(|held| {
                same_value(model, name, &held, bind)
                    || normalize.is_some_and(|normalize| normalize(name, held) == *bind)
            })
    })
}

/// The sets that differ from what the record holds (`held`, by column position), a `forced`
/// column always among them.
fn differing_sets(
    model: &crate::facts::Facts,
    sets: Vec<(&'static str, Node)>,
    forced: &[(&'static str, Bind)],
    held: &dyn Fn(usize) -> Option<Bind>,
) -> Vec<(&'static str, Node)> {
    sets.into_iter()
        .map(|(name, mut node)| {
            // The record holds what is stored: a time without what is finer than a microsecond.
            match &mut node {
                Node::Bind(Bind::Time(v)) => *v = crate::types::whole_micros(*v),
                Node::Bind(Bind::NaiveDateTime(v)) => *v = crate::types::whole_micros(*v),
                _ => {}
            }
            (name, node)
        })
        .filter(|(name, node)| match node {
            Node::Bind(bind) => {
                let at = crate::model::column_index(model.columns, name);
                match at.and_then(held) {
                    Some(existing) => {
                        !same_value(model, name, &existing, bind)
                            || forced.iter().any(|(forced, _)| forced == name)
                    }
                    None => true,
                }
            }
            _ => true,
        })
        .collect()
}

/// `updated_at = now` for the managed columns the write does not set itself. Rails assigns
/// `updated_at` like any attribute: the same reading as the stored one (a frozen clock) is not a
/// change, so it is not in the `SET`.
fn stamp_sets(
    model: &crate::facts::Facts,
    sets: &mut Vec<(&'static str, Node)>,
    now: Timestamp,
    held: &dyn Fn(usize) -> Option<Bind>,
) {
    for updated_at in model.updated_at.iter().copied() {
        if !sets.iter().any(|(name, _)| *name == updated_at) {
            let stamp = stamp_bind(model, updated_at, now);
            let held = crate::model::column_index(model.columns, updated_at).and_then(held);
            if held.is_some_and(|held| same_value(model, updated_at, &held, &stamp)) {
                continue;
            }
            sets.push((updated_at, Node::Bind(stamp)));
        }
    }
}

/// Rails writes the changed columns in the table's attribute order, not in the order they were
/// assigned (`_update_record` over `attribute_names_for_partial_updates`).
fn order_sets(model: &crate::facts::Facts, sets: &mut Vec<(&'static str, Node)>) {
    sets.sort_by_key(|(name, _)| {
        crate::model::column_index(model.columns, name).unwrap_or(usize::MAX)
    });
    crate::ast::narrow(sets, model.columns);
}

/// Whether the table has a generated column.
const fn generates(columns: &[crate::model::ColumnInfo]) -> bool {
    let mut at = 0;
    while at < columns.len() {
        if columns[at].generated {
            return true;
        }
        at += 1;
    }
    false
}

/// The value an assignment leaves in the column: normalized (Rails `normalizes` runs when the
/// attribute is assigned).
fn assigned<M: Model, C: Column<Model = M>>(bind: &Bind) -> Option<C::Type> {
    <C::Type as SqlType>::from_bind(&M::__normalize(C::NAME, bind.clone()))
}

/// A value the database may store as another one, by what the column declares and the field does not
/// say: `numeric(10, 2)` rounds a decimal with more places, `varchar(5)` drops trailing spaces
/// past its limit, `char(4)` pads. The update reads its row back, so the record holds what is
/// stored. A field that casts for itself (`#[column(decimal(P, S))]`) already holds that. A JSON
/// column of SQLite keeps the document `1.0` as the number 1, and `jsonb` keeps `1.0e+16` as an
/// integer.
fn recast_by_the_column(
    sets: &[(&'static str, Node)],
    dialect: Dialect,
    normalize: Option<fn(&str, Bind) -> Bind>,
) -> bool {
    let postgres = dialect == Dialect::Postgres;
    sets.iter().any(|(name, node)| match node {
        Node::Bind(Bind::Json(document)) if postgres => holds_a_large_float(document),
        Node::Bind(Bind::Json(serde_json::Value::Number(v))) => v.is_f64(),
        Node::Bind(Bind::Decimal(value)) if postgres && value.scale() > 0 => {
            let fine = Bind::Decimal(rust_decimal::Decimal::new(1, 28));
            normalize.is_none_or(|normalize| normalize(name, fine.clone()) == fine)
        }
        // A field that pads (`#[column(char = N)]`) knows what the column does.
        Node::Bind(Bind::Text(text)) if postgres && text.ends_with(' ') => {
            let empty = Bind::Text(String::new());
            normalize.is_none_or(|normalize| normalize(name, empty.clone()) == empty)
        }
        _ => false,
    })
}

/// Whether the JSON document has a float that is written with a positive exponent.
fn holds_a_large_float(document: &serde_json::Value) -> bool {
    use serde_json::Value;
    match document {
        Value::Number(n) => n.is_f64() && n.as_f64().is_some_and(|f| f.abs() >= 1e16),
        Value::Array(items) => items.iter().any(holds_a_large_float),
        Value::Object(fields) => fields.values().any(holds_a_large_float),
        _ => false,
    }
}

/// A value the server stores in another form than it was sent: a PostgreSQL range is
/// canonicalised (`[3,3)` is `empty`, `[1,5]` of integers is `[1,6)`), so its update reads the
/// row back.
fn canonicalised_by_the_server(bind: &Bind) -> bool {
    use crate::pg_value::PgKind;
    fn range(kind: &PgKind) -> bool {
        match kind {
            PgKind::Int4Range
            | PgKind::Int8Range
            | PgKind::NumRange
            | PgKind::DateRange
            | PgKind::TsRange
            | PgKind::TstzRange
            | PgKind::Int4Multirange
            | PgKind::Int8Multirange
            | PgKind::NumMultirange
            | PgKind::DateMultirange
            | PgKind::TsMultirange
            | PgKind::TstzMultirange
            | PgKind::CustomRange(_)
            | PgKind::CustomMultirange(_) => true,
            PgKind::Array(inner) => range(inner),
            _ => false,
        }
    }
    matches!(bind, Bind::Pg(kind, _) if range(kind))
}

/// The value of the `#[lock_version]` column in a record, as a bind.
fn lock_value(record: &dyn Row) -> Option<(&'static str, Bind)> {
    let model = record.kind().facts;
    let column = model.lock_version?;
    let at = crate::model::column_index(model.columns, column)?;
    record.bound(at).map(|bind| (column, bind))
}

/// The lock version a write expects: `expect` (as the column's integer width) when the caller
/// named one, else the version the record holds. 0 over a NULL is that NULL, which counts as 0.
fn lock_expected(
    model: &crate::facts::Facts,
    column: &'static str,
    held: Bind,
    expect: Option<i64>,
) -> Bind {
    let Some(value) = expect.filter(|v| *v != 0 || !matches!(held, Bind::Null(_))) else {
        return held;
    };
    let wide = model
        .columns
        .iter()
        .any(|c| c.name == column && c.logical == LogicalType::BigInt);
    if wide {
        Bind::I64(value)
    } else {
        Bind::I32(i32::try_from(value).unwrap_or_default())
    }
}

/// `Error::Stale` for a record whose locked write matched no row.
fn stale(record: &dyn KeyedRow, action: &'static str) -> Error {
    Error::Stale {
        model: record.kind().facts.name,
        key: record.key_text(),
        action,
    }
}

/// [`record_gone`](crate::model::record_gone) for a record without its type.
fn gone(record: &dyn KeyedRow) -> Error {
    crate::model::values_not_found(
        record.kind().facts.name,
        record.key_columns().to_vec(),
        &[record.key_bind()],
        0,
        None,
    )
}

/// The `WHERE` of a write to one record: its key, and its lock version when the model
/// has one.
fn record_filter(record: &dyn KeyedRow) -> Node {
    record_filter_expecting(record, None)
}

/// The condition a default scope adds to a write of one row. A scope that joins reads
/// its conditions over the joined tables, which an `UPDATE` or `DELETE` of one table cannot: the
/// condition becomes `key IN (SELECT key FROM t <joins> WHERE <scope>)`, the form `update_all`
/// and `delete_all` use for a joined query.
pub(crate) fn scope_condition(model: &crate::facts::Facts, mut scope: SelectAst) -> Option<Node> {
    if scope.joins.is_empty() && scope.raw_joins.is_empty() {
        return scope.filter;
    }
    let keys: Vec<Node> = model
        .columns
        .iter()
        .filter(|column| column.primary_key)
        .map(|column| Node::column(model.table, column.name))
        .collect();
    if keys.is_empty() {
        return scope.filter;
    }
    let key = if keys.len() == 1 {
        keys[0].clone()
    } else {
        Node::Row(keys.clone())
    };
    scope.columns = keys;
    scope.lock = None;
    Some(Node::InQuery {
        expr: Box::new(key),
        query: Box::new(scope),
        negated: false,
    })
}

/// [`record_filter`] with the lock version the write expects named by the caller
/// (`expect_lock_version`), not the one the record holds.
fn record_filter_expecting(record: &dyn KeyedRow, expect: Option<i64>) -> Node {
    filter_of(record, expect, true)
}

/// The `WHERE` of a write to one record; `with_lock` leaves the lock version out (a delete
/// that already checked it before its dependents moved it).
fn row_filter(record: &dyn KeyedRow) -> Node {
    let table = record.kind().facts.table;
    match record.address() {
        Some(pairs) => crate::model::address_condition(table, pairs),
        None => crate::model::key_condition(table, record.key_columns(), normalized_key(record)),
    }
}

/// The key as the database holds it.
fn normalized_key(record: &dyn KeyedRow) -> Bind {
    let key = record.key_bind();
    match record.kind().normalize {
        Some(normalize) => crate::model::normalized_key(record.key_columns(), normalize, key),
        None => key,
    }
}

fn filter_of(record: &dyn KeyedRow, expect: Option<i64>, with_lock: bool) -> Node {
    let model = record.kind().facts;
    let mut key = row_filter(record);
    // A default scope declared `all_queries` reaches the record's own writes.
    if let Some(scope) = record.scope() {
        key = key.and(scope);
    }
    match lock_value(record)
        .filter(|_| with_lock)
        .map(|(column, held)| (column, lock_expected(model, column, held, expect)))
    {
        // A nullable lock column holding NULL is matched with `IS NULL`: `= NULL` never is.
        Some((column, Bind::Null(_))) => {
            key.and(Node::IsNull(Box::new(Node::column(model.table, column))))
        }
        Some((column, bind)) => {
            key.and(Node::column(model.table, column).binary(BinOp::Eq, Node::Bind(bind)))
        }
        None => key,
    }
}

/// The decimals an insert was given, on SQLite. Its NUMERIC affinity stores a decimal as a
/// REAL, so the `RETURNING` row holds the float's shortest form; Rails' created object keeps
/// the assigned `BigDecimal`. The record the insert hands back keeps them too, and a
/// reload reads the stored value as before. Postgres' `numeric` round-trips: nothing to keep.
fn kept_decimals(
    columns: &[&'static str],
    binds: &[Bind],
    dialect: Dialect,
) -> Vec<(&'static str, Bind)> {
    if dialect != Dialect::Sqlite {
        return Vec::new();
    }
    columns
        .iter()
        .zip(binds)
        .filter(|(_, bind)| matches!(bind, Bind::Decimal(_)))
        .map(|(column, bind)| (*column, bind.clone()))
        .collect()
}

#[inline(always)]
fn decode_returned<M: Model>(rows: Vec<crate::driver::Row>) -> Result<M> {
    match rows.into_iter().next() {
        Some(row) => M::__from_row(&Names::whole::<M>().row(row)?, 0),
        None => Err(Error::not_found(M::NAME)),
    }
}

/// `INSERT … RETURNING` one row. Columns that were not given are left to the
/// database default; `created_at` and `updated_at` are set from the executor's clock.
#[doc(hidden)]
pub async fn insert<M, E>(mut given: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    scope_defaults::<M>(&mut given);
    insert_given::<M, E>(given, db).await
}

/// [`insert`], and what the insert changed (Rails `saved_changes` after `create`): the
/// columns the row was given, its key and its managed timestamps, from NULL to the stored
/// value. A column the database defaulted and the row did not set is not a change.
#[doc(hidden)]
pub async fn insert_saved<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<Saved<M>>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    let given = crate::password::settled::<M, _>(given).await?;
    let names: Vec<&'static str> = given.iter().map(|(name, _)| *name).collect();
    let stored = insert::<M, E>(given, db).await?;
    Ok(saved_of_insert::<M>(&names, stored).on(db))
}

/// What an insert of a row given `names` changed (Rails `saved_changes` after `create`).
pub(crate) fn saved_of_insert<M: Model>(names: &[&'static str], stored: M) -> Saved<M> {
    let nulls: Vec<Bind> = M::COLUMNS.iter().map(|c| Bind::Null(c.logical)).collect();
    let now = stored.__binds();
    let changes = dirty::diff::<M>(
        &nulls,
        M::COLUMNS
            .iter()
            .zip(now)
            .filter(|(c, bind)| {
                // A lock column that starts at 0 is no change (Rails' lock type reads NULL as 0).
                let zero_lock =
                    M::LOCK_VERSION == Some(c.name) && matches!(bind, Bind::I32(0) | Bind::I64(0));
                !zero_lock
                    && (c.primary_key
                        || names.contains(&c.name)
                        || M::CREATED_AT.contains(&c.name)
                        || M::UPDATED_AT.contains(&c.name))
            })
            .map(|(c, bind)| (c.name, Some(bind))),
    );
    Saved::new(stored, changes, Wrote::Created)
}

/// [`insert`] without the default scope's values: the caller has settled every column
/// (`Query::create`, whose own filter already holds the scope).
pub(crate) async fn insert_given<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    insert_given_in::<M, E>(given, db).await
}

/// [`insert_given`] on an executor whose caller settled that it may write.
pub(crate) async fn insert_given_in<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
where
    M: Model,
    E: Executor,
{
    insert_boxed(New::of::<M>(), false, given, Erased::new(db))
        .await?
        .taken()
}

/// What a builder's row takes before the write: the mark that every required column needs a value
/// ([`REQUIRED`]), and the scope's values.
fn started(kind: &Kind, values: &mut Values) {
    values.push((REQUIRED, Bind::Bool(true)));
    if let Some(scope) = kind.scope {
        scope(values);
    }
}

/// [`insert_given`] without its model. `built`: the values come from a builder that has not been
/// checked.
fn insert_boxed(new: New, built: bool, given: Values, db: Erased<'_>) -> steps::DynFuture<'_, New> {
    let kind = new.kind();
    let flow = insert_flow(new, built, given, db);
    if !kind.hooked {
        return flow;
    }
    Box::pin(async move {
        let watch = watch::Watch::new(kind.facts.type_id);
        let mut new = watch.over(flow).await?;
        let written = watch.written(new.stored()?);
        new.put_back(&written);
        Ok(new)
    })
}

/// [`insert_boxed`] without what callbacks write to the row.
fn insert_flow(
    mut new: New,
    built: bool,
    given: Values,
    db: Erased<'_>,
) -> steps::DynFuture<'_, New> {
    Box::pin(async move {
        let kind = new.kind();
        // Before the transaction, so that no connection waits for the hashing.
        let mut given = match kind.hash {
            Some(hash) => hash(given).await?,
            None => given,
        };
        if built {
            started(kind, &mut given);
        }
        let pool = if kind.multi {
            pool_for(kind.facts.name, &db)?
        } else {
            None
        };
        // One statement needs no transaction: nothing after it can fail it or wait for a commit.
        let alone = match pool {
            None => match probe::listened(kind, &db) {
                Some(pool) => return insert_carried(new, given, pool).await,
                None => Some(db),
            },
            Some(_) => match probe::bare(kind, &db, Op::Create) {
                Some(bare) if bare.carried => return insert_carried(new, given, bare.pool).await,
                bare => bare.map(|bare| Erased::new(bare.pool)),
            },
        };
        let Some(pool) = pool.filter(|_| alone.is_none()) else {
            let on = alone.unwrap_or(db);
            declared(&new, &on)?;
            if let Some(savepoint) = own_savepoint(kind, &on).await? {
                let outcome = insert_body(&mut new, given, Erased::new(&savepoint)).await;
                settled(savepoint, outcome).await?;
                return Ok(new);
            }
            insert_body(&mut new, given, on).await?;
            return Ok(new);
        };
        let mut body = (new, Some(given));
        in_transaction(pool, &mut body).await?;
        probe::probed(kind, Op::Create);
        Ok(body.0)
    })
}

/// [`insert_row`] on a pool, for a row something waits to see committed.
async fn insert_carried(mut new: New, given: Values, pool: &crate::exec::Db) -> Result<New> {
    let db = pool.clone();
    crate::exec::carry::write(pool, async move {
        insert_row(&mut new, given, Erased::new(&db)).await?;
        Ok(new)
    })
    .await
}

/// Whether `db` is a transaction no write joins: a test harness's own.
fn joins_nothing(db: &Erased<'_>) -> bool {
    db.__tx_ref().is_some_and(|tx| !tx.is_joinable())
}

/// The savepoint a write with hooks runs in where it does not join the open transaction (Rails'
/// `save` under a non-joinable one), so that what a hook wrote goes back with a refused write.
/// In a transaction it joins, that stays until the transaction is rolled back, as in Rails.
async fn own_savepoint<'e>(
    kind: &Kind,
    db: &'e Erased<'_>,
) -> Result<Option<crate::exec::Savepoint<'e>>> {
    if kind.hooked && joins_nothing(db) {
        db.__savepoint().await
    } else {
        Ok(None)
    }
}

/// `outcome`, its savepoint released, or rolled back when it is an error: its own error is the
/// one to report.
async fn settled<T>(savepoint: crate::exec::Savepoint<'_>, outcome: Result<T>) -> Result<T> {
    if outcome.is_ok() {
        savepoint.commit().await?;
    } else {
        savepoint.rollback().await.ok();
    }
    outcome
}

/// The future of a [`TxBody`] and of [`in_transaction`].
type TxFuture<'t> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 't>>;

/// A write run in [`in_transaction`]: its row goes to a slot, not through the transaction.
trait TxBody: Send {
    /// Called at most once: `Db::transaction` takes an `AsyncFnOnce` and never retries it.
    fn run<'t>(&'t mut self, tx: &'t Erased<'t>) -> TxFuture<'t>;
}

/// `body` in a pool transaction: one non-generic copy of `Db::transaction` for every write.
fn in_transaction<'a>(pool: &'a crate::exec::Db, body: &'a mut dyn TxBody) -> TxFuture<'a> {
    Box::pin(async move {
        pool.transaction(async |tx| body.run(&Erased::new(tx)).await)
            .await
    })
}

fn no_row() -> Error {
    Error::Configuration("a write's transaction left no row".into())
}

/// [`insert_row`]: the row and its values.
impl TxBody for (New, Option<Values>) {
    fn run<'t>(&'t mut self, tx: &'t Erased<'t>) -> TxFuture<'t> {
        insert_row(&mut self.0, self.1.take().unwrap_or_default(), *tx)
    }
}

/// [`update_plain`]: the record, what to write, and the slot for the saved changes.
impl TxBody for (Edit, Option<Plan>, Vec<Changed>) {
    fn run<'t>(&'t mut self, tx: &'t Erased<'t>) -> TxFuture<'t> {
        Box::pin(async move {
            if let Some(plan) = self.1.take() {
                self.2 = update_plain(&mut self.0, plan, *tx).await?;
            }
            Ok(())
        })
    }
}

/// [`delete_in`].
impl TxBody for (&dyn Destroys, DestroyMode) {
    fn run<'t>(&'t mut self, tx: &'t Erased<'t>) -> TxFuture<'t> {
        Box::pin(delete_in(self.0, tx, self.1))
    }
}

/// A row of a single-table-inheritance subtype writes its own discriminator unless the row
/// set one.
pub(crate) fn sti_default<M: Model>(row: &mut Vec<(&'static str, Bind)>) {
    if let Some((column, bind)) = M::__sti_create_default().or_else(M::__sti_default)
        && !row.iter().any(|(name, _)| *name == column)
    {
        row.push((column, bind));
    }
}

/// [`sti_default`] of a type that has a discriminator; the base of a family writes none.
pub(crate) fn sti_type<M: Model>(row: &mut Vec<(&'static str, Bind)>) {
    let given = row.len();
    sti_default::<M>(row);
    if matches!(row.get(given), Some((_, Bind::Null(_)))) {
        row.truncate(given);
    }
}

/// A record created through a default scope starts with the scope's equality conditions
/// as column values (Rails `scope_attributes`): `where(name: "Jamis")` makes a
/// new row's name `Jamis` unless the create sets it.
fn scope_defaults<M: Model>(given: &mut Vec<(&'static str, Bind)>) {
    sti_default::<M>(given);
    default_values::<M>(given);
}

/// What a new row of a graph starts with, as any other new row does: its type and its default
/// scope's values.
pub(crate) fn start_row<M: Model>(given: &mut Vec<(&'static str, Bind)>) {
    sti_type::<M>(given);
    default_values::<M>(given);
}

/// [`scope_defaults`] of the default scope alone.
pub(crate) fn default_values<M: Model>(given: &mut Vec<(&'static str, Bind)>) {
    if !M::SCOPED {
        return;
    }
    let Some(filter) = M::__default_scope(crate::query::Query::<M>::raw())
        .into_ast()
        .filter
    else {
        return;
    };
    for (column, bind) in equalities::<M>(filter) {
        if !given.iter().any(|(name, _)| *name == column) {
            given.push((column, bind));
        }
    }
}

/// Start a new row from a query's scope values: a column the row did not set takes the
/// scope's value, and so does one still holding its `new()` default (Rails applies the
/// scope over the column defaults, and the row's own attributes over the scope).
pub(crate) fn apply_scope<M: Model>(
    given: &mut Vec<(&'static str, Bind)>,
    scope: &[(&'static str, Bind)],
) {
    let initial = M::__initial();
    for (column, bind) in scope {
        match given.iter().position(|(name, _)| name == column) {
            None => given.push((column, bind.clone())),
            Some(at) => {
                let untouched =
                    initial
                        .iter()
                        .find(|(name, _)| name == column)
                        .is_some_and(|(_, was)| {
                            same_value(crate::facts::facts::<M>(), column, was, &given[at].1)
                        });
                if untouched {
                    given[at].1 = bind.clone();
                }
            }
        }
    }
}

/// The column values a filter pins down (Rails `where_values_hash`): every top-level
/// `AND`ed `column = value` and `column IS NULL` on `M`'s own table. Where a column is
/// pinned twice the later condition wins. `IN`, ranges and `OR` pin nothing, but for the forms of
/// one encrypted value, which pin the first.
pub(crate) fn equalities<M: Model>(filter: Node) -> Vec<(&'static str, Bind)> {
    let mut out: Vec<(&'static str, Bind)> = Vec::new();
    let mut terms = vec![filter];
    let mut flat = Vec::new();
    while let Some(term) = terms.pop() {
        match term {
            Node::Binary(left, BinOp::And, right) => {
                terms.push(*right);
                terms.push(*left);
            }
            Node::Logic(long) if long.op == BinOp::And => {
                terms.extend(long.items.into_iter().rev());
            }
            other => flat.push(other),
        }
    }
    for term in flat {
        let (column, bind) = match term {
            Node::Binary(left, BinOp::Eq, right) => match (*left, *right) {
                (Node::Column { table, column }, Node::Bind(bind)) if table == M::TABLE => {
                    (column, bind)
                }
                _ => continue,
            },
            Node::In {
                expr,
                list,
                negated: false,
            } => match *expr {
                Node::Column { table, column } if table == M::TABLE => {
                    match one_encrypted_value::<M>(column, list) {
                        Some(bind) => (column, bind),
                        None => continue,
                    }
                }
                _ => continue,
            },
            Node::IsNull(inner) => match *inner {
                Node::Column { table, column } if table == M::TABLE => {
                    match crate::model::column_info(M::COLUMNS, column) {
                        Some(info) => (column, Bind::Null(info.logical)),
                        None => continue,
                    }
                }
                _ => continue,
            },
            _ => continue,
        };
        let Some(info) = crate::model::column_info(M::COLUMNS, column) else {
            continue;
        };
        out.retain(|(name, _)| *name != info.name);
        out.push((info.name, bind));
    }
    out
}

/// The value `eq` wrote as the list of its stored forms (`extend_queries`), as it is stored now.
fn one_encrypted_value<M: Model>(column: &str, list: Vec<Node>) -> Option<Bind> {
    let encryption = crate::model::column_info(M::COLUMNS, column)?.encryption?;
    let mut list = list.into_iter();
    let Some(Node::Bind(first)) = list.next() else {
        return None;
    };
    let forms = encryption.query_forms(&first)?;
    let same = |node: Node| matches!(node, Node::Bind(bind) if forms.contains(&bind));
    list.all(same).then_some(first)
}

/// The `IN` lists a filter pins (Rails `where_values_hash` records `title => [..]` for `where(title: [..])`): every
/// top-level `AND`ed `column IN (v, ..)` of `M`'s own table whose list holds only bound values.
pub(crate) fn in_lists<M: Model>(filter: Node) -> Vec<(&'static str, Vec<Bind>)> {
    let mut terms = vec![filter];
    let mut out: Vec<(&'static str, Vec<Bind>)> = Vec::new();
    while let Some(term) = terms.pop() {
        match term {
            Node::Binary(left, BinOp::And, right) => {
                terms.push(*right);
                terms.push(*left);
            }
            Node::Logic(long) if long.op == BinOp::And => {
                terms.extend(long.items.into_iter().rev());
            }
            Node::In {
                expr,
                list,
                negated: false,
            } => {
                let Node::Column { table, column } = *expr else {
                    continue;
                };
                if table != M::TABLE {
                    continue;
                }
                let Some(info) = crate::model::column_info(M::COLUMNS, column) else {
                    continue;
                };
                let binds: Vec<Bind> = list
                    .into_iter()
                    .filter_map(|n| match n {
                        Node::Bind(b) => Some(b),
                        _ => None,
                    })
                    .collect();
                out.retain(|(name, _)| *name != info.name);
                out.push((info.name, binds));
            }
            _ => {}
        }
    }
    out
}

/// Execute the statements of a bulk write; more than one on a pool run in a transaction of
/// its own.
pub(crate) async fn run_asts<E: Executor>(
    asts: Vec<InsertAst>,
    db: &E,
    label: (&'static str, crate::ast::StatementKind),
) -> Result<u64> {
    async fn go<X: Executor>(
        asts: Vec<InsertAst>,
        db: &X,
        label: (&'static str, crate::ast::StatementKind),
    ) -> Result<u64> {
        let dialect = db.dialect();
        let mut n = 0;
        for ast in asts {
            n += db
                .__execute(crate::render::insert_owned(ast, dialect)?.labelled(label.0, label.1))
                .await?;
        }
        Ok(n)
    }
    check_batches(&asts, db.dialect())?;
    match db.__bulk_pool() {
        // The transaction body may run again on a retry, so it renders from a copy.
        Some(pool) if asts.len() > 1 => {
            pool.transaction(async |tx| go(asts.clone(), tx, label).await)
                .await
        }
        _ => go(asts, db, label).await,
    }
}

/// Refuse a value of any statement before the first is sent: inside a caller's transaction the rows
/// of an earlier statement would stay. One statement is checked as it goes out.
fn check_batches(asts: &[InsertAst], dialect: Dialect) -> Result<()> {
    if asts.len() < 2 {
        return Ok(());
    }
    for ast in asts {
        for row in ast.rows.iter() {
            for (bind, column) in row.iter().zip(&ast.columns) {
                crate::driver::storable(bind, column, dialect)?;
            }
        }
    }
    Ok(())
}

/// Whether `M` is a type of a shared table: a row an upsert meets can be another type's, which does not read as `M`.
pub(crate) fn is_subtype<M: Model>() -> bool {
    let mut own = Vec::new();
    sti_type::<M>(&mut own);
    !own.is_empty()
}

/// Fetch the rows of a bulk write, as [`run_asts`] does for counts.
#[allow(clippy::future_not_send)] // reason: crate-internal and generic over the caller's decoder, which need not be `Send`
pub(crate) async fn fetch_asts<E, T>(
    asts: Vec<InsertAst>,
    db: &E,
    label: (&'static str, crate::ast::StatementKind),
    names: fn() -> Names,
    decode: impl Fn(&crate::driver::Row) -> Result<T> + Copy,
) -> Result<Vec<T>>
where
    E: Executor,
{
    fetch_asts_in(asts, db, label, names, false, decode).await
}

/// [`fetch_asts`]; `whole`: in a transaction also when it is one statement, so that a row that does not decode leaves
/// nothing written.
#[allow(clippy::future_not_send)] // reason: as `fetch_asts`
pub(crate) async fn fetch_asts_in<E, T>(
    asts: Vec<InsertAst>,
    db: &E,
    label: (&'static str, crate::ast::StatementKind),
    names: fn() -> Names,
    whole: bool,
    decode: impl Fn(&crate::driver::Row) -> Result<T> + Copy,
) -> Result<Vec<T>>
where
    E: Executor,
{
    async fn go<X: Executor, T>(
        asts: Vec<InsertAst>,
        db: &X,
        label: (&'static str, crate::ast::StatementKind),
        names: fn() -> Names,
        decode: impl Fn(&crate::driver::Row) -> Result<T>,
    ) -> Result<Vec<T>> {
        let dialect = db.dialect();
        let mut out = Vec::with_capacity(asts.iter().map(|ast| ast.rows.len()).sum());
        for ast in asts {
            let rows = db
                .__fetch(crate::render::insert_owned(ast, dialect)?.labelled(label.0, label.1))
                .await?;
            for row in names().rows(rows)? {
                out.push(decode(&row)?);
            }
        }
        Ok(out)
    }
    check_batches(&asts, db.dialect())?;
    match db.__bulk_pool() {
        Some(pool) if asts.len() > 1 || whole => {
            pool.transaction(async |tx| go(asts.clone(), tx, label, names, decode).await)
                .await
        }
        _ => go(asts, db, label, names, decode).await,
    }
}

/// The pool to open a transaction on, for the model `name`, whose writes are several statements.
/// A write of one statement is atomic already.
/// A multi-statement write on a held connection with no transaction open is refused: nothing
/// could take back a statement that ran before a later one (or a callback) failed.
fn pool_for<'a, E: Executor>(name: &'static str, db: &'a E) -> Result<Option<&'a crate::exec::Db>> {
    if db.__bare_conn() {
        return Err(Error::Configuration(format!(
            "{name} writes several statements (callbacks or rules), and a held connection with no \
             transaction open cannot take them back: call conn.begin_transaction() first, or \
             write through the pool",
        )));
    }
    Ok(db.__pool())
}

/// The marker a create shape's `skip_validation()` leaves among its values (never a column).
#[doc(hidden)]
pub const SKIP_VALIDATION: &str = "\0skip_validation";

/// The marker of a row made from the model's own create shape: every required column must have a value
/// by the time of the `INSERT`. A row made through a query, an association or a graph leaves an unset
/// column to the database's default.
pub(crate) const REQUIRED: &str = "\0required";

/// The marker of a row an association makes: the record it is made for, a [`Bind::Held`].
const OWNER: &str = "\0owner";

/// The [`OWNER`] marker's value.
fn owner_bind<O: Model>(owner: &O) -> Bind {
    Bind::Held(crate::types::Held::new(
        "an owner".to_owned(),
        owner.clone(),
    ))
}

/// Mark a row made for `owner`, when `M` has checks that may ask for it.
fn mark_owner<M: Model, O: Model>(values: &mut Values, owner: &O) {
    if M::VALIDATED || M::HOOKED {
        values.push((OWNER, owner_bind(owner)));
    }
}

/// The markers of a create's values.
#[derive(Default)]
struct Marks {
    /// `skip_validation()` was called.
    skip: bool,
    /// The contexts asked for (0 when none).
    contexts: u64,
    /// [`REQUIRED`].
    required: bool,
    /// [`OWNER`].
    owner: Option<Bind>,
}

/// Take the markers (`skip_validation()`, `context(..)`, [`REQUIRED`]) out of a create's values.
fn take_marks(given: &mut Vec<(&'static str, Bind)>) -> Marks {
    let mut marks = Marks::default();
    // Every marker starts with a NUL, which no column's name does.
    if !given.iter().any(|(name, _)| name.starts_with('\0')) {
        return marks;
    }
    given.retain(|(name, bind)| {
        if *name == SKIP_VALIDATION {
            marks.skip = true;
            false
        } else if *name == REQUIRED {
            marks.required = true;
            false
        } else if *name == OWNER {
            marks.owner = Some(bind.clone());
            false
        } else if *name == crate::validate::CONTEXT {
            if let Bind::I64(mask) = bind {
                marks.contexts |= mask.cast_unsigned();
            }
            false
        } else {
            true
        }
    });
    marks
}

/// Whether a create with these values passes the model's `#[validate]` rules (Rails
/// `valid?` on a new record); rules that need a query (`uniqueness`) are not run.
#[doc(hidden)]
pub fn validate_new<M: Model>(
    given: &[(&'static str, Bind)],
) -> Result<(), crate::error::ValidationErrors> {
    let mut values = given.to_vec();
    let marks = take_marks(&mut values);
    let draft = Draft::creating(&mut values).in_contexts(marks.contexts);
    rules_phase::<M>(&mut draft.built_for(marks.owner.as_ref()))
}

/// [`validate_new`] without the chain's validation callbacks: a graph checks its records up
/// front with this, and the callbacks run once, when each record is written.
#[doc(hidden)]
pub fn validate_new_rules<M: Model>(
    given: &[(&'static str, Bind)],
) -> Result<(), crate::error::ValidationErrors> {
    let mut values = given.to_vec();
    let contexts = take_marks(&mut values).contexts;
    rule_errors(check_rules::<M>(
        &Draft::creating(&mut values).in_contexts(contexts),
    ))
}

/// Rails `valid?` on a stored record: every rule over every column (no query rules).
pub(crate) fn valid_record<M: Model>(record: &M) -> Result<(), crate::error::ValidationErrors> {
    valid_record_in(record, 0)
}

/// Rails `valid?` on a stored record, the `uniqueness` rules included (the record's own row is left
/// out), in the contexts of `mask`.
pub(crate) async fn valid_record_with<M: Model, E: Executor>(
    record: &M,
    mask: u64,
    db: &E,
) -> Result<()> {
    let mut sets = Vec::new();
    let draft = Draft::updating(record, &mut sets)
        .in_full()
        .in_contexts(mask);
    let kind = Kind::of::<M>();
    steps::validation(kind, draft.__core, Some(record), Erased::new(db)).await
}

/// [`valid_record`] in the contexts of `mask` (0: the update context).
#[doc(hidden)]
pub fn valid_record_in<M: Model>(
    record: &M,
    mask: u64,
) -> Result<(), crate::error::ValidationErrors> {
    let mut sets = Vec::new();
    rules_phase::<M>(
        &mut Draft::updating(record, &mut sets)
            .in_full()
            .in_contexts(mask),
    )
}

/// Like [`validate_new`], and the `uniqueness` rules run their `SELECT` on `db`.
#[doc(hidden)]
pub async fn validate_new_with<M: Model, E: Executor>(
    given: &[(&'static str, Bind)],
    db: &E,
) -> Result<()> {
    let mut values = given.to_vec();
    let contexts = take_marks(&mut values).contexts;
    let draft = Draft::<M>::creating(&mut values).in_contexts(contexts);
    steps::validation(Kind::of::<M>(), draft.__core, None, Erased::new(db)).await
}

/// Rails `validate_encryption_allowed`: in protected mode a write may not set an encrypted
/// attribute (`protecting_encrypted_data`).
fn protected_encryption_rule(
    draft: &crate::model::DraftCore<'_>,
    errors: &mut crate::error::ValidationErrors,
) {
    let columns = draft.facts.columns;
    if columns.iter().all(|c| c.encryption.is_none())
        || crate::encryption_context::ensure_writable().is_ok()
    {
        return;
    }
    for c in columns {
        if c.encryption.is_some() && draft.sets(c.name) {
            errors.add_base(c.field, "can't be modified because it is encrypted");
        }
    }
}

/// `inclusion` for an enum column that [`Build::assign_validated`] gave a value which names no variant.
fn unknown_label_rule(
    draft: &crate::model::DraftCore<'_>,
    errors: &mut crate::error::ValidationErrors,
) {
    for column in draft.unknown_labels() {
        errors.push_named(column, crate::error::ErrorKind::Inclusion);
    }
}

/// Whether [`unknown_label_rule`] has something to check.
fn has_unknown_label<T>(values: &[(&'static str, T)]) -> bool {
    values
        .iter()
        .any(|(name, _)| *name == crate::validate::UNKNOWN)
}

/// `Ok` for no errors, else the (strict) validation failure.
fn validation_result(errors: crate::error::ValidationErrors) -> Result<()> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into_error())
    }
}

/// The end of a check whose rules are the model's own: the relations, then the verdict.
fn validation_checked(
    draft: &crate::model::DraftCore<'_>,
    mut errors: crate::error::ValidationErrors,
) -> Result<()> {
    missing_relations(draft, &mut errors);
    validation_result(errors)
}

/// The errors of a failed [`check_rules`], or none when it passed (or failed otherwise).
fn rule_errors(checked: Result<()>) -> Result<(), crate::error::ValidationErrors> {
    match checked {
        Err(Error::Validation(errors)) => Err(errors),
        Err(Error::StrictValidation { errors, .. } | Error::StrictCustom { errors, .. }) => {
            Err(*errors)
        }
        _ => Ok(()),
    }
}

/// Run a model's `#[validate]` rules (and its chain's `validate` callbacks) over what a write
/// sets: those that need no query.
fn check_rules<M: Model>(draft: &Draft<'_, M>) -> Result<()> {
    let mut errors = crate::error::ValidationErrors::new();
    protected_encryption_rule(&draft.__core, &mut errors);
    unknown_label_rule(&draft.__core, &mut errors);
    if M::VALIDATED {
        M::__validate(draft, &mut errors);
    }
    if M::HOOKED
        && let Some(chain) = M::__chain()
    {
        chain.validate_all(&draft.__core, &mut errors);
    }
    validation_result(errors)
}

/// [`check_rules`] between the chain's `before_validation` and `after_validation`: `valid?`
/// without a query. A callback's own `Err` (an abort) is reported as a validation failure.
fn rules_phase<M: Model>(draft: &mut Draft<'_, M>) -> Result<(), crate::error::ValidationErrors> {
    if !M::HOOKED {
        return rule_errors(check_rules::<M>(draft));
    }
    let chain = M::__chain();
    if let Some(chain) = chain
        && chain.run_before_validation(&mut draft.__core).is_err()
    {
        return Err(crate::error::ValidationErrors::new());
    }
    let outcome = rule_errors(check_rules::<M>(draft));
    // Rails runs `after_validation` whether or not the rules passed.
    if let Some(chain) = chain {
        let _ = chain.run_after_validation(&mut draft.__core);
    }
    outcome
}

/// `before_validation`, every rule, `after_validation`: Rails' `valid?`. The callbacks
/// are the model's chain (none for a model without hooks).
async fn validation_phase(
    kind: &Kind,
    draft: &mut dyn steps::Drafted,
    db: &Erased<'_>,
) -> Result<()> {
    let chain = kind.chain();
    if kind.defaults {
        draft.defaults(db).await?;
    }
    if let Some(chain) = chain {
        chain.run_before_validation(&mut draft.core())?;
    }
    let checked = check_all(kind, draft, db).await;
    // Rails runs `after_validation` whether or not the rules passed; a failed rule still wins.
    if let Some(chain) = chain {
        let mut after = chain.run_after_validation(&mut draft.core());
        if after.is_ok() && !probe::Idle::of(kind).has(probe::Hook::AfterValidationIn) {
            after = draft
                .after_validation_in(&crate::exec::AsPrimary::over(db))
                .await
                .map_err(callbacks::halted_validation);
        }
        probe::reported(kind.facts.type_id, probe::Hook::Validated);
        checked?;
        after?;
    } else {
        checked?;
    }
    Ok(())
}

/// The one rule of a model that declares none ([`steps::validates`]): an encrypted column is not
/// written outside a writable context.
fn plain_validation(draft: &crate::model::DraftCore<'_>) -> Result<()> {
    let mut errors = crate::error::ValidationErrors::new();
    protected_encryption_rule(draft, &mut errors);
    unknown_label_rule(draft, &mut errors);
    validation_result(errors)
}

/// The `size(..)` or `presence` of a `has_many`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub(crate) name: &'static str,
    pub(crate) min: Option<usize>,
    pub(crate) max: Option<usize>,
    pub(crate) presence: bool,
}

impl Size {
    /// The rule of `R`.
    #[must_use]
    pub const fn of<R: crate::load::Relation>() -> Self {
        Self {
            name: R::NAME,
            min: R::SIZE_MIN,
            max: R::SIZE_MAX,
            presence: R::PRESENCE,
        }
    }

    /// File what is wrong with `len` children.
    pub(crate) fn check(&self, len: usize, errors: &mut crate::error::ValidationErrors) {
        use crate::error::ErrorKind;
        if let Some(count) = self.min.filter(|count| len < *count) {
            // `presence`: an empty association is `blank` (Rails validates_presence_of), not `too_short`.
            errors.push_named(
                self.name,
                if self.presence && len == 0 {
                    ErrorKind::Blank
                } else {
                    ErrorKind::TooShort { count }
                },
            );
        } else if let Some(count) = self.max.filter(|count| len > *count) {
            errors.push_named(self.name, ErrorKind::TooLong { count });
        }
    }
}

/// How many rows of `R` the table holds for `owner`; `None` for an owner without the key.
pub(crate) async fn stored_children<R: crate::load::Relation, E: Executor>(
    owner: &R::Source,
    db: &E,
) -> Result<Option<usize>> {
    let Some(key) = R::source_key(owner) else {
        return Ok(None);
    };
    let total = crate::query::related_query::<R>(&key)
        .__in_count(db)
        .await?;
    Ok(Some(usize::try_from(total).unwrap_or(0)))
}

/// One relation of `Model::__stored_sizes`.
#[doc(hidden)]
pub async fn stored_size<R: crate::load::Relation, E: Executor>(
    owner: &R::Source,
    db: &E,
    but: &[&'static str],
    errors: &mut crate::error::ValidationErrors,
) -> Result<()> {
    if !but.contains(&R::NAME)
        && let Some(len) = stored_children::<R, E>(owner, db).await?
    {
        Size::of::<R>().check(len, errors);
    }
    Ok(())
}

/// The relations a new record must have.
fn missing_relations(
    draft: &crate::model::DraftCore<'_>,
    errors: &mut crate::error::ValidationErrors,
) {
    // `has_many .. presence`: a new record built on its own has no children, so it is `blank` (Rails
    // `Team.create(name: ..)` fails `validates :players, presence: true`); a graph attaches them first.
    if draft.is_new() && !draft.attached() {
        for name in draft.facts.present_relations {
            errors.push_named(name, crate::error::ErrorKind::Blank);
        }
        for name in draft.facts.required_relations {
            errors.push_named(name, crate::error::ErrorKind::Required);
        }
        for size in draft.facts.sized_relations.iter().filter(|s| !s.presence) {
            size.check(0, errors);
        }
    }
}

/// Every rule, the `uniqueness` ones on `db` (the write's own executor, so inside its transaction).
async fn check_all(kind: &Kind, draft: &mut dyn steps::Drafted, db: &Erased<'_>) -> Result<()> {
    let chain = kind.chain();
    let mut errors = crate::error::ValidationErrors::new();
    protected_encryption_rule(&draft.core(), &mut errors);
    unknown_label_rule(&draft.core(), &mut errors);
    if errors.is_empty() && !kind.validated && !kind.query_rules && chain.is_none() {
        return Ok(());
    }
    if let Some(chain) = chain {
        chain.validate_all(&draft.core(), &mut errors);
    }
    draft.validate(db, &mut errors).await?;
    if kind.hooked && !probe::Idle::of(kind).has(probe::Hook::ValidateIn) {
        draft
            .validate_in(&mut errors, &crate::exec::AsPrimary::over(db))
            .await?;
    }
    missing_relations(&draft.core(), &mut errors);
    validation_result(errors)
}

/// The value a rule checked, as `errors.details` shows it; `None` when only the database knows it.
#[doc(hidden)]
#[must_use]
pub fn unique_value(
    draft: &crate::model::DraftCore<'_>,
    column: &'static str,
) -> Option<serde_json::Value> {
    Some(match draft.effective(column)? {
        // The clear text of an encrypted column.
        Bind::Text(t) => serde_json::Value::String(
            crate::model::column_info(draft.facts.columns, column)
                .and_then(|info| info.encryption.as_ref())
                .and_then(|encryption| (encryption.open)(&t))
                .unwrap_or(t),
        ),
        Bind::Numeric(t) | Bind::Enum(_, t) => serde_json::Value::String(t),
        Bind::I16(n) => n.into(),
        Bind::I32(n) => n.into(),
        Bind::I64(n) => n.into(),
        Bind::Bool(b) => b.into(),
        Bind::Null(_) => serde_json::Value::Null,
        Bind::Json(value) => value,
        Bind::F32(n) => n
            .to_string()
            .parse::<f64>()
            .map_or(serde_json::Value::Null, Into::into),
        Bind::F64(n) => n.into(),
        Bind::Decimal(n) => serde_json::Value::String(Number::from(n).to_string()),
        Bind::Uuid(id) => serde_json::Value::String(id.to_string()),
        Bind::Date(d) => serde_json::Value::String(d.to_string()),
        Bind::Timestamp(t) => serde_json::Value::String(t.format("%FT%T%.3fZ").to_string()),
        Bind::NaiveDateTime(t) => serde_json::Value::String(t.format("%FT%T%.3fZ").to_string()),
        other => serde_json::Value::String(format!("{other:?}")),
    })
}

/// The rows of `B`, a type `M` is or is within.
#[doc(hidden)]
#[must_use]
pub fn unique_rows<M: Model + crate::model::StiWithin<B>, B: Model>() -> SelectAst {
    let mut ast = if B::STI {
        B::__sti_scope(crate::query::Query::<B>::raw()).into_ast()
    } else {
        SelectAst::new(M::TABLE, Vec::new())
    };
    // The name of the statement in the log and in events.
    ast.model = Some(B::NAME);
    ast
}

/// The check of `#[validate(uniqueness)]`: how many of its queries find a row. They look among the rows of the
/// model the rule belongs to (Rails `find_finder_class_for`): the highest type that has the rule, for a type
/// repeats what a Rails class inherits.
#[doc(hidden)]
pub async fn unique_taken<M, E>(
    draft: &Draft<'_, M>,
    db: &E,
    spec: &crate::validate::UniqueSpec<'_>,
) -> Result<usize>
where
    M: Model,
    E: Executor,
{
    let Some(value) = draft.__core.effective(spec.column) else {
        return Ok(0);
    };
    if spec.allow_null && matches!(value, Bind::Null(_)) {
        return Ok(0);
    }
    // Rails (`validation_needed?`): a persisted record is left unchecked only when no
    // validated column (the attribute and its scope) changed or is `NULL`, the rule has no
    // `conditions` / `case_sensitive` option, and a unique, non-partial index over a subset
    // of those columns already guards the table (`covered_by_unique_index?`). An unchanged
    // `NULL` is re-checked: a unique index does not make two `NULL`s collide.
    let always = spec.conditions.is_some() || spec.case_option || spec.case_insensitive;
    if draft.record().is_some() && !always {
        let mut settled = true;
        for name in std::iter::once(&spec.column).chain(spec.scope) {
            let filled = matches!(draft.__core.effective(name), Some(bind) if !matches!(bind, Bind::Null(_)));
            if draft.__core.changes(name) || !filled {
                settled = false;
            }
        }
        if settled && covered_by_unique_index::<M, E>(db, spec).await? {
            return Ok(0);
        }
    }
    let same = |name: &'static str, bind: Bind, lowered: bool| {
        let column = Node::column(M::TABLE, name);
        match bind {
            Bind::Null(_) => Node::IsNull(Box::new(column)),
            Bind::Text(_) if lowered => Node::Func(crate::ast::Func::Lower, vec![column]).binary(
                BinOp::Eq,
                Node::Func(crate::ast::Func::Lower, vec![Node::Bind(bind)]),
            ),
            // A text array compares as `text[]` (no `varchar[] = text[]` operator).
            bind @ Bind::Array(crate::types::Element::Text, _) => Node::Cast(
                Box::new(column),
                crate::types::LogicalType::Array(crate::types::Element::Text),
            )
            .binary(BinOp::Eq, Node::Bind(bind)),
            bind => column.binary(BinOp::Eq, Node::Bind(bind)),
        }
    };
    // A deterministic encrypted column also holds the value under previous schemes and, when
    // supported, as clear text. Rails' `ExtendedDeterministicUniquenessValidator` runs the check once for
    // the value and once per previous type, filing a `taken` for each query that finds a row, so the
    // forms are queried one by one and the matches counted.
    let forms = match (&value, crate::model::column_info(M::COLUMNS, spec.column)) {
        (Bind::Text(stored), Some(info)) if !spec.case_insensitive => info
            .encryption
            .filter(|e| e.deterministic)
            .and_then(|e| (e.open)(stored).map(|plain| (e.unique_forms)(&plain))),
        _ => None,
    };
    let above = || {
        let mut rules = M::UNIQUE_RULES_ABOVE.iter().copied().flatten();
        rules.find(|rule| rule.is(spec)).map(|rule| rule.rows)
    };
    let rows = spec.rows.or_else(above).unwrap_or(unique_rows::<M, M>);
    let mut asts: Vec<SelectAst> = match forms {
        Some(forms) if forms.len() > 1 => forms
            .into_iter()
            .map(|t| {
                let mut ast = rows();
                ast.and_filter(same(spec.column, Bind::Text(t), false));
                ast
            })
            .collect(),
        _ => {
            let mut ast = rows();
            ast.and_filter(same(spec.column, value, spec.case_insensitive));
            vec![ast]
        }
    };
    for ast in &mut asts {
        if let Some((key, bind)) = draft.record().and_then(Model::__key_bind) {
            ast.and_filter(
                crate::model::key_columns_node(M::TABLE, key).binary(BinOp::Ne, Node::Bind(bind)),
            );
        }
    }
    for name in spec.scope {
        let Some(value) = draft.__core.effective(name) else {
            return Ok(0);
        };
        for ast in &mut asts {
            ast.and_filter(same(name, value.clone(), false));
        }
    }
    if let Some(conditions) = &spec.conditions {
        for ast in &mut asts {
            ast.and_filter(conditions.clone());
        }
    }
    let mut taken = 0;
    for ast in asts {
        if crate::query::exists_rows::<E>(ast, false, db).await? {
            taken += 1;
        }
    }
    Ok(taken)
}

/// `#[column(normalize = f)]` over the values a create shape holds.
#[doc(hidden)]
pub fn normalize_binds<M: Model>(values: &mut [(&'static str, Bind)]) {
    if M::NORMALIZES {
        for (name, bind) in values {
            *bind = M::__normalize(name, bind.clone());
        }
    }
}

/// The column lists of the table's unique, non-partial, non-expression indexes, read once per
/// pool through schema reflection (an internal read, left out of the statement hooks).
pub(crate) async fn unique_index_columns<M: Model, E: Executor>(
    db: &E,
) -> Result<std::sync::Arc<Vec<Vec<String>>>> {
    Ok(
        if let Some(indexes) = db
            .__hooks()
            .and_then(|hooks| hooks.cached_indexes(M::TABLE))
        {
            indexes
        } else if crate::migrate::schema_file_read(db).await
            && let Some(indexes) = db
                .__hooks()
                .and_then(|hooks| hooks.cached_indexes(M::TABLE))
        {
            indexes
        } else {
            // Only the shapes that can make a check unnecessary are kept: unique, with no
            // predicate and no expression key.
            let read: Vec<Vec<String>> =
                crate::migrate::reflect::SchemaReader::internal(crate::exec::Erased::new(db))
                    .indexes(M::TABLE)
                    .await?
                    .into_iter()
                    .filter(|i| i.unique && i.where_clause.is_none() && i.expressions.is_empty())
                    .map(|i| i.columns)
                    .collect();
            let read = std::sync::Arc::new(read);
            if let Some(hooks) = db.__hooks() {
                hooks.store_indexes(M::TABLE, read.clone());
            }
            read
        },
    )
}

/// Rails' `covered_by_unique_index?`: a unique, non-partial index on the table whose columns are all
/// among the validated column and its scope. The table's indexes are read once per pool
/// through schema reflection (an internal read, left out of the statement hooks).
async fn covered_by_unique_index<M: Model, E: Executor>(
    db: &E,
    spec: &crate::validate::UniqueSpec<'_>,
) -> Result<bool> {
    let indexes = unique_index_columns::<M, E>(db).await?;
    let attributes: Vec<&str> = std::iter::once(spec.column)
        .chain(spec.scope.iter().copied())
        .collect();
    Ok(indexes.iter().any(|columns| {
        !columns.is_empty() && columns.iter().all(|c| attributes.contains(&c.as_str()))
    }))
}

/// The rules over every row of a bulk write (Rails' `insert_all` runs none; this runs the
/// rules that need no query, like `insert_all` did for `NOT NULL`).
pub(crate) fn check_rows<M: Model>(rows: &mut [Vec<(&'static str, Bind)>]) -> Result<()> {
    // The first row's keys, as a set and in the order it names them.
    let mut first: Option<(std::collections::BTreeSet<&'static str>, Vec<&'static str>)> = None;
    // Every name of the row before: a row that repeats them has passed the comparison already.
    let mut before: Vec<&'static str> = Vec::new();
    for row in rows {
        let Marks { skip, contexts, .. } = take_marks(row);
        let repeats = first.is_some()
            && row.len() == before.len()
            && row.iter().zip(&before).all(|((a, _), b)| same(a, b));
        // Rails `InsertAll#verify_attributes` (insert_all.rb:206-210): every row names the
        // same columns as the first (there is no per-row DEFAULT).
        // A row that leaves out the primary key is Rails' `{ id: nil, .. }`: the database numbers
        // it (`DEFAULT`), whatever the other rows name, so the key is not compared.
        let keys = row.iter().map(|(name, _)| *name).filter(|name| {
            !M::COLUMNS
                .iter()
                .any(|c| c.primary_key && c.has_default && same(c.name, name))
        });
        match &first {
            _ if repeats => {}
            None => first = Some((keys.clone().collect(), keys.collect())),
            // A row naming the same keys in the same order has the same set; only a row that
            // differs is compared as a set.
            Some((_, order))
                if keys.clone().count() == order.len()
                    && keys.clone().zip(order).all(|(a, b)| same(a, b)) => {}
            Some((expected, _)) if *expected != keys.collect() => {
                return Err(Error::Configuration(
                    "All objects being inserted must have the same keys".to_owned(),
                ));
            }
            Some(_) => {}
        }
        if !repeats {
            before.clear();
            before.extend(row.iter().map(|(name, _)| *name));
        }
        if !skip {
            check_rules::<M>(&Draft::creating(row).in_contexts(contexts))?;
        }
        if M::GENERATED {
            M::__check_generated(&Draft::creating(row))?;
        }
    }
    Ok(())
}

/// The outcome of a create's rules, with the required columns it leaves unset among the failures, so that one
/// answer names everything to fix. Not when a callback that runs after the rules may still set them
/// ([`Kind::may_fill`], asked only when a rule failed).
fn with_missing(kind: &Kind, given: &[(&'static str, Bind)], checked: Result<()>) -> Result<()> {
    match checked {
        Err(Error::Validation(errors)) if !errors.is_empty() && !kind.may_fill() => Err(
            Error::Validation(build::add_missing(kind.facts, given, errors)),
        ),
        other => other,
    }
}

/// The last look at a new row, after every callback that may set a column (Rails runs `before_save` and
/// `before_create` before the `INSERT` that a NOT NULL column refuses).
fn check_filled(
    model: &crate::facts::Facts,
    given: &[(&'static str, Bind)],
    required: bool,
) -> Result<()> {
    match build::missing(model, given) {
        Some(errors) if required => Err(Error::Validation(errors)),
        _ => Ok(()),
    }
}

async fn insert_in<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
where
    M: Model,
    E: Executor,
{
    let mut new = New::of::<M>();
    let db = Erased::new(db);
    declared(&new, &db)?;
    insert_steps(&mut new, given, db).await?;
    new.taken()
}

/// [`insert_in`], handing `kids` control at each `autosave(relation)` marker of the model's chain.
async fn insert_in_with<M, E, K>(given: Values, db: &E, kids: K) -> Result<M>
where
    M: Model,
    E: Executor,
    K: callbacks::Interleaved,
{
    let mut new = Creating::with::<M>(kids);
    insert_steps(&mut new, given, Erased::new(db)).await?;
    new.taken()
}

/// [`insert_steps`] of a row that is not part of a graph, for a caller that keeps what its callbacks write
/// ([`insert_boxed`]).
fn insert_row<'a>(new: &'a mut dyn Create, given: Values, db: Erased<'a>) -> TxFuture<'a> {
    if let Err(refused) = declared(new, &db) {
        return Box::pin(std::future::ready(Err(refused)));
    }
    Box::pin(insert_body(new, given, db))
}

/// What [`insert_row`] does first: a suppressed model writes nothing.
fn declared(new: &dyn Create, db: &Erased<'_>) -> Result<()> {
    let model = new.kind().facts;
    crate::encryption::declare_columns(model.table, model.columns);
    if db.__suppressed(model.table) {
        return Err(Error::Suppressed { model: model.name });
    }
    Ok(())
}

/// `INSERT … RETURNING` with every step around it. One body for every model, boxed here.
fn insert_steps<'a>(new: &'a mut dyn Create, given: Values, db: Erased<'a>) -> TxFuture<'a> {
    let kind = new.kind();
    if !kind.hooked {
        return Box::pin(insert_body(new, given, db));
    }
    // The record answered holds what its callbacks wrote.
    Box::pin(async move {
        let watch = watch::Watch::new(kind.facts.type_id);
        watch.over(insert_body(&mut *new, given, db)).await?;
        let written = watch.written(new.stored()?);
        new.put_back(&written);
        Ok(())
    })
}

/// `failed` with the record it refuses ([`ValidationErrors::record`](crate::error::ValidationErrors::record)).
fn refused(
    model: &crate::facts::Facts,
    failed: Error,
    mut given: Values,
    stamped: &[&'static str],
) -> Error {
    let Error::Validation(mut errors) = failed else {
        return failed;
    };
    given.retain(|(name, _)| !stamped.contains(name));
    errors.refuse(model.type_id, given);
    Error::Validation(errors)
}

/// The `#[transient]` values among a write's, by attribute name.
fn transient_values<'a>(given: impl Iterator<Item = (&'static str, &'a Bind)>) -> Values {
    given
        .filter_map(|(name, bind)| Some((name.strip_prefix('~')?, bind.clone())))
        .collect()
}

async fn insert_body(new: &mut dyn Create, given: Values, db: Erased<'_>) -> Result<()> {
    let kind = new.kind();
    let model = kind.facts;
    // For a row that reaches a transaction unhashed; the others are settled already.
    let mut given = match kind.hash {
        Some(hash) => hash(given).await?,
        None => given,
    };
    let Marks {
        skip,
        contexts,
        required,
        owner,
    } = take_marks(&mut given);
    // What `prestamp` adds is not the caller's: a refused record is handed back without it.
    let mut stamped: Vec<&'static str> = Vec::new();
    if kind.hooked {
        // Rails stamps `created_at` / `updated_at` before `before_create` runs, so a hook
        // reads them (`self.born_at = created_at`).
        let own = given.len();
        prestamp(model, &mut given, db.now());
        stamped.extend(given[own..].iter().map(|(name, _)| *name));
        new.before(&mut given, db).await?;
    }
    if !skip && (kind.validates || has_unknown_label(&given)) {
        let core = DraftCore::new(DraftSlot::Create(&mut given), None, model);
        let core = core.in_contexts(contexts).built_for(owner.as_ref());
        let mut checked = steps::validation(kind, core, None, db).await;
        if required {
            checked = with_missing(kind, &given, checked);
        }
        if let Err(failed) = checked {
            return Err(refused(model, failed, given, &stamped));
        }
    }
    if kind.hooked {
        new.begin(&mut given)?;
    }
    if let Err(failed) = check_filled(model, &given, required) {
        return Err(refused(model, failed, given, &stamped));
    }
    if let Some(check) = kind.check_generated {
        check(&mut given)?;
    }
    let transient = transient_values(given.iter().map(|(name, bind)| (*name, bind)));
    let (columns, binds) = stored_row(model, given, db.now(), model.record_timestamps);
    let kept = kept_decimals(&columns, &binds, db.dialect());
    let mut statement = create_statement(model, columns, binds, db.dialect())?;
    statement.single = true;
    let rows = db.__fetch(statement).await?;
    new.decode(rows)?;
    // The record keeps what its `#[transient]` attributes were given, as in Rails.
    if !transient.is_empty() {
        new.put_back(&transient);
    }
    if !kept.is_empty() {
        new.put_back(&kept);
    }
    // Rails' SQLite adapter does not read a generated column back after an insert (its value is
    // nil until the record is reloaded); PostgreSQL returns it.
    if kind.generates && db.dialect() == crate::exec::Dialect::Sqlite {
        let nulls: Values = model
            .columns
            .iter()
            .filter(|c| c.generated)
            .map(|c| (c.name, Bind::Null(c.logical)))
            .collect();
        new.put_back(&nulls);
    }
    if let Some(count) = kind.count_parents {
        count(new.stored()?, None, 1, true, db).await?;
    }
    let hooks = if kind.hooked {
        new.settle(db).await
    } else if listens(&db) {
        defer_written(new.stored()?, Op::Create, None, &db)
    } else {
        Ok(())
    };
    // Rails' `belongs_to .. touch` is an `after_create` of its own, declared before the model's callbacks, so
    // those run first (and the parent's `touch_later` is sent at the commit, after every one of them).
    let touched = match kind.touch_parents {
        Some(touch) => touch(new.stored()?, None, kind.counts, db).await,
        None => Ok(()),
    };
    // A failed callback leaves the row in the caller's transaction, and the touch with it.
    hooks.and(touched)
}

/// Whether a runtime callback may wait for the write.
fn listens(db: &Erased<'_>) -> bool {
    db.__hooks().is_some_and(|hooks| hooks.dynamic.any())
}

/// `statement` named `kind` on `M`. A statement from a cached text already carries that label, so
/// the interned-label lookup (a global lock and a hash) is skipped for it.
fn labelled(
    model: &crate::facts::Facts,
    statement: Statement,
    kind: crate::ast::StatementKind,
) -> Statement {
    match statement.label {
        Some(label) if label.model == model.name && label.kind == kind && label.retryable => {
            statement
        }
        _ => statement.labelled(model.name, kind),
    }
}

/// The `INSERT` of a create, labelled: the model's compile-time text when the row sets every
/// column the text names and each value is a plain bind, else the rendered statement.
/// The label goes on before a text is cached, so a cached text carries it.
fn create_statement(
    model: &crate::facts::Facts,
    columns: Vec<&'static str>,
    binds: Vec<Bind>,
    dialect: Dialect,
) -> Result<Statement> {
    let sql = (model.static_sql)().filter(|sql| {
        columns.as_slice() == sql.columns(StaticKind::Insert)
            && binds.iter().all(crate::model::plain_bind)
    });
    let prepared = sql.map(|sql| sql.prepared(StaticKind::Insert, dialect));
    if let Some(Prepared::Ready(checked)) = &prepared {
        return Ok(labelled(
            model,
            checked.statement(binds),
            crate::ast::StatementKind::Create,
        ));
    }
    // A partial insert (defaulted columns left out): the text of this column set, once seen
    // equal to the renderer's.
    let shape = (sql.is_none() && binds.iter().all(crate::model::plain_bind))
        .then(|| {
            shapes::shape(
                model,
                shapes::Write::Insert,
                dialect,
                columns.iter().copied(),
            )
        })
        .flatten();
    let lookup = shape.as_ref().map(shapes::Shape::lookup);
    if let Some(shapes::Lookup::Hit(text)) = &lookup {
        return Ok(labelled(
            model,
            text.statement(binds),
            crate::ast::StatementKind::Create,
        ));
    }
    let ast = InsertAst {
        table: model.table,
        columns,
        rows: crate::ast::InsertRows::one(binds),
        conflict: None,
        returning: column_names(model),
        returning_exprs: Vec::new(),
    };
    let statement = crate::render::insert(&ast, dialect)?
        .labelled(model.name, crate::ast::StatementKind::Create);
    if let (Some(sql), Some(Prepared::Unchecked), Some(row)) = (sql, &prepared, ast.rows.first()) {
        sql.check(StaticKind::Insert, dialect, &statement, row);
    }
    if let (Some(shape), Some(shapes::Lookup::Miss), Some(row)) = (shape, lookup, ast.rows.first())
    {
        shape.check(&statement, row);
    }
    Ok(statement)
}

/// The model's compile-time `UPDATE` text, when `sets` writes every column the text names, in its
/// order, each to a plain bind, and the row is addressed by a plain key alone: no lock version, no
/// `query_constraints`, no `all_queries` scope.
fn static_update(
    model: &crate::facts::Facts,
    sets: &[(&'static str, Node)],
) -> Option<&'static crate::model::StaticSql> {
    let sql = (model.static_sql)()?;
    let columns = sql.columns(StaticKind::Update);
    (sets.len() == columns.len()
        && sets.iter().zip(columns).all(|((name, node), column)| {
            name == column && matches!(node, Node::Bind(bind) if crate::model::plain_bind(bind))
        }))
    .then_some(sql)
}

/// The key bind a cached `UPDATE` text sends, or `None` for a row such a text cannot address: a
/// lock version, `query_constraints`, an `all_queries` scope, a key that is no plain value.
fn cached_key(record: &dyn KeyedRow) -> Option<Bind> {
    let kind = record.kind();
    if kind.facts.lock_version.is_some() || kind.all_queries || record.address().is_some() {
        return None;
    }
    Some(normalized_key(record)).filter(crate::model::plain_bind)
}

/// The labelled `UPDATE` of one record: a cached text when `key` allows one (see
/// [`cached_key`]), else rendered. Labelled as rendered, so a text cached from it carries the
/// label (see [`labelled`]).
fn update_statement(
    model: &crate::facts::Facts,
    sets: Vec<(&'static str, Node)>,
    key: Option<Bind>,
    returning: bool,
    filter: &dyn Fn() -> Node,
    dialect: Dialect,
) -> Result<Statement> {
    const KIND: crate::ast::StatementKind = crate::ast::StatementKind::Update;
    let render = |sets: Vec<(&'static str, Node)>| {
        let ast = UpdateAst {
            table: model.table,
            sets,
            filter: Some(filter()),
            returning: if returning {
                column_names(model)
            } else {
                Vec::new()
            },
        };
        crate::render::update(&ast, dialect).map(|s| s.labelled(model.name, KIND))
    };
    let Some(key) = key else {
        return render(sets);
    };
    if let Some(sql) = static_update(model, &sets) {
        return match sql.prepared(StaticKind::Update, dialect) {
            Prepared::Ready(checked) => Ok(labelled(
                model,
                checked.statement(update_binds(sets, key)),
                KIND,
            )),
            Prepared::Unchecked => {
                let binds = update_binds(sets.clone(), key);
                let statement = render(sets)?;
                sql.check(StaticKind::Update, dialect, &statement, &binds);
                Ok(statement)
            }
            Prepared::Refused => render(sets),
        };
    }
    let Some(shape) = partial_update(model, &key, &sets, dialect) else {
        return render(sets);
    };
    match shape.lookup() {
        shapes::Lookup::Hit(text) => Ok(labelled(
            model,
            text.statement(update_binds(sets, key)),
            KIND,
        )),
        shapes::Lookup::Refused => render(sets),
        shapes::Lookup::Miss => {
            let binds = update_binds(sets.clone(), key);
            let statement = render(sets)?;
            shape.check(&statement, &binds);
            Ok(statement)
        }
    }
}

/// The cached-text shape of an update that writes only some of the columns: each set a
/// plain bind, in table order, and the row addressed by a plain, non-NULL key alone, as for
/// [`static_update`].
fn partial_update(
    model: &crate::facts::Facts,
    key: &Bind,
    sets: &[(&'static str, Node)],
    dialect: Dialect,
) -> Option<shapes::Shape> {
    if matches!(key, Bind::Null(_))
        || !sets
            .iter()
            .all(|(_, node)| matches!(node, Node::Bind(bind) if crate::model::plain_bind(bind)))
    {
        return None;
    }
    shapes::shape(
        model,
        shapes::Write::Update,
        dialect,
        sets.iter().map(|(name, _)| *name),
    )
}

/// The binds of a [`static_update`] statement: the set values in order, then the key.
fn update_binds(sets: Vec<(&'static str, Node)>, key: Bind) -> Vec<Bind> {
    let mut binds: Vec<Bind> = Vec::with_capacity(sets.len() + 1);
    binds.extend(sets.into_iter().filter_map(|(_, node)| match node {
        Node::Bind(bind) => Some(bind),
        _ => None,
    }));
    binds.push(key);
    binds
}

/// `UPDATE parent SET updated_at = now WHERE key` for a `belongs_to(.., touch)` (and the
/// parent's lock version up by one: Rails' `touch` moves it). The parent the record
/// pointed at before an update is touched too when the key moved. A parent without
/// `updated_at` or a key of `NULL` sends nothing; a parent that is gone is unexceptional.
/// `seen` is the relation's own condition ([`touch_condition`]).
#[doc(hidden)]
pub async fn touch_parent<P, E>(
    seen: Option<Node>,
    new: Option<P::Key>,
    old: Option<P::Key>,
    db: &E,
) -> Result<()>
where
    P: Keyed,
    E: Executor,
{
    touch_parent_cols::<P, E>(&[], seen, new, old, db).await
}

/// The rows `owner.related(R)` reads, as the condition of the `UPDATE` that touches them: Rails
/// touches `record.public_send(name)`, so a row outside the target's default scope or the
/// relation's own scope is not touched. `None` for an owner without the key.
#[doc(hidden)]
pub fn touch_condition<R: crate::load::Relation>(owner: &R::Source) -> Option<Node> {
    let key = R::source_key(owner)?;
    let rows = crate::query::related_query_of::<R>(owner, &key).into_ast();
    scope_condition(crate::facts::facts::<R::Target>(), rows)
}

/// `key`, and the default scope of `P`: the row a finder of `P` answers (Rails looks up the
/// parent a record pointed at before with `klass.find_by`).
fn in_default_scope<P: Model>(key: Node) -> Node {
    let mut rows = crate::query::Query::<P>::raw();
    if P::SCOPED {
        rows = P::__default_scope(rows);
    }
    let mut rows = rows.into_ast();
    rows.and_filter(key.clone());
    scope_condition(crate::facts::facts::<P>(), rows).unwrap_or(key)
}

/// Whether `rows` (a transaction's deleted-row list) holds this row.
fn holds_row(rows: Option<&crate::exec::DeletingRows>, table: &'static str, key: &Bind) -> bool {
    rows.is_some_and(|rows| {
        rows.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&(table, format!("{key:?}")))
    })
}

/// Whether the delete in progress is working on this row (a `dependent` cascade from it). Rails' `touch_later` of
/// the child finds the parent destroyed when it is sent, and does nothing.
fn being_deleted<E: Executor>(db: &E, table: &'static str, key: &Bind) -> bool {
    holds_row(db.__deleting(), table, key)
}

/// Whether this transaction deleted the row (a parent destroyed earlier: Rails' loaded parent is
/// not `persisted?`, so its child's `touch` sends nothing).
fn destroyed_here<E: Executor>(db: &E, table: &'static str, key: &Bind) -> bool {
    holds_row(db.__destroyed(), table, key)
}

/// [`touch_parent`] for `belongs_to :x, touch: :column`: the parent's `column` takes the
/// clock's reading with `updated_at`.
#[doc(hidden)]
pub async fn touch_parent_cols<P, E>(
    extra: &[&'static str],
    mut seen: Option<Node>,
    new: Option<P::Key>,
    old: Option<P::Key>,
    db: &E,
) -> Result<()>
where
    P: Keyed,
    E: Executor,
{
    let moved = old.filter(|old| new.as_ref() != Some(old));
    if new.is_none() {
        seen = None;
    }
    for key in new.into_iter().chain(moved) {
        // The relation's condition is for the first key, the one the record points at now.
        let seen = seen.take();
        if being_deleted(db, P::TABLE, &key.to_bind())
            || destroyed_here(db, P::TABLE, &key.to_bind())
        {
            continue;
        }
        // Boxed: a `belongs_to .. touch` over the model's own table (Rails' `Node#parent`) makes
        // this call recursive through the touched rows' own `touch` parents. The recursion ends
        // where Rails' does: a touched row's `touch` parent key is `NULL` (the root has no parent)
        // or the parent row is gone. Like Rails there is no cycle guard, so a parent chain that
        // loops back on itself would not end; the three-deep `Node` chain is
        // `touch_later__test_touching_three_deep`.
        let later = format!("{}:{:?}", P::TABLE, key);
        let name = watch::row_name(P::TABLE, &key);
        Box::pin(touch_rows_with::<P, E>(
            seen.unwrap_or_else(|| in_default_scope::<P>(key_filter::<P>(&key))),
            extra,
            Some(later),
            Some(name),
            db,
        ))
        .await?;
    }
    Ok(())
}

/// [`touch_parent`] for a `belongs_to` with `primary_key = col`: the parents are the rows whose
/// `key_col` holds the key.
#[doc(hidden)]
pub async fn touch_parent_on<P, K, E>(
    key_col: &'static str,
    mut seen: Option<Node>,
    new: Option<K>,
    old: Option<K>,
    db: &E,
) -> Result<()>
where
    P: Model,
    K: crate::types::SqlType + PartialEq,
    E: Executor,
{
    let moved = old.filter(|old| new.as_ref() != Some(old));
    if new.is_none() {
        seen = None;
    }
    for key in new.into_iter().chain(moved) {
        let filter = seen.take().unwrap_or_else(|| {
            let key = Node::column(P::TABLE, key_col).binary(BinOp::Eq, Node::Bind(key.to_bind()));
            in_default_scope::<P>(key)
        });
        touch_rows::<P, E>(filter, db).await?;
    }
    Ok(())
}

/// `UPDATE rows SET updated_at = now WHERE filter` for a touch relation: the lock version
/// moves, and each touched row hears about it as a `touch` does (its commit callbacks and
/// `after_touch` run, and it touches its own `touch` parents in turn, as Rails' `touch_later`
/// cascades). A model without `updated_at` sends nothing.
async fn touch_rows<P, E>(filter: Node, db: &E) -> Result<()>
where
    P: Model,
    E: Executor,
{
    touch_rows_with::<P, E>(filter, &[], None, None, db).await
}

/// Whether a touched row of `P` has callbacks to run (so its touch cannot be queued).
const fn listens_for<P: Model>() -> bool {
    P::HOOKED || P::TOUCHES
}

/// `later`: the parent's key, for a touch that Rails queues with `touch_later`: inside a
/// transaction, for a parent with no callbacks to run, the `UPDATE` waits for the end of the
/// transaction and one `UPDATE` covers repeated touches of the same parent.
#[allow(clippy::too_many_lines)]
async fn touch_rows_with<P, E>(
    filter: Node,
    extra: &[&'static str],
    later: Option<String>,
    name: Option<String>,
    db: &E,
) -> Result<()>
where
    P: Model,
    E: Executor,
{
    if (P::UPDATED_AT.is_empty() && extra.is_empty()) || db.__no_touch(P::TABLE) {
        return Ok(());
    }
    let now = db.now();
    // A parent touched again in the transaction: one `UPDATE` carries the union of the columns,
    // stamped with the latest reading (Rails ORs the attributes of repeated `touch_later`s).
    let queued = !listens_for::<P>() && db.__in_block();
    let prior = match (&later, queued) {
        (Some(key), true) => db.__take_later(key, false),
        _ => None,
    };
    let merged = prior.is_some();
    let prior = prior.unwrap_or_default();
    let mut sets: Vec<(&'static str, Node)> = Vec::new();
    for c in P::UPDATED_AT.iter().chain(extra).chain(prior.iter()) {
        if !sets.iter().any(|(name, _)| name == c) {
            sets.push((
                *c,
                Node::Bind(stamp_bind(crate::facts::facts::<P>(), c, now)),
            ));
        }
    }
    if crate::facts::facts::<P>().readonly {
        let stamped = sets.iter().map(|(name, _)| *name).collect();
        refuse_touch(
            crate::facts::facts::<P>(),
            stamped,
            filter.clone(),
            Erased::new(db),
        )
        .await?;
    }
    let stamped: Vec<(&'static str, Bind)> = sets
        .iter()
        .filter_map(|(name, node)| match node {
            Node::Bind(bind) => Some((*name, bind.clone())),
            _ => None,
        })
        .collect();
    let listens = listens_for::<P>();
    // A parent that is touched at once still moves its lock version once in the transaction, as
    // Rails' one `UPDATE` at the commit does.
    let once = later
        .as_deref()
        .filter(|_| listens && P::LOCK_VERSION.is_some() && db.__in_block());
    let again = once.is_some_and(|key| db.__lock_moved(key, false));
    if !again {
        sets.extend(lock_moved(crate::facts::facts::<P>()));
    }
    let ast = UpdateAst {
        table: P::TABLE,
        sets,
        filter: Some(filter),
        returning: if listens {
            column_names(crate::facts::facts::<P>())
        } else {
            Vec::new()
        },
    };
    let statement = crate::render::update(&ast, db.dialect())?;
    if !listens {
        if let Some(key) = later
            && db.__in_block()
        {
            let columns: Vec<&'static str> = ast
                .sets
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| P::LOCK_VERSION != Some(*name))
                .collect();
            if db.__later(key, columns, false, statement.clone()) {
                if !merged {
                    watch::moved_named(name.as_deref(), &stamped, true);
                }
                return Ok(());
            }
        }
        db.__execute(statement).await?;
        watch::moved_named(name.as_deref(), &stamped, false);
        return Ok(());
    }
    let rows = db.__fetch(statement).await?;
    if let Some(key) = once.filter(|_| !rows.is_empty()) {
        db.__lock_moved(key, true);
    }
    if again {
        watch::stamped_named(name.as_deref(), &stamped);
    } else {
        watch::moved_named(name.as_deref(), &stamped, false);
    }
    for row in Names::whole::<P>().rows(rows)? {
        let touched = P::__from_row(&row, 0)?;
        if P::HOOKED {
            if P::HOOKED
                && let Some(chain) = P::__chain()
            {
                chain.__touched(&touched)?;
            }
            defer_written(&touched, Op::Update, None, &Erased::new(db))?;
        }
        if P::TOUCHES {
            steps::touch_on(&touched, db).await?;
        }
    }
    Ok(())
}

/// A touch of a row whose timestamp is `#[column(readonly)]` is refused; with no row to touch there
/// is nothing to refuse.
fn refuse_touch<'a>(
    model: &'static crate::facts::Facts,
    stamped: Vec<&'static str>,
    filter: Node,
    db: Erased<'a>,
) -> steps::DynFuture<'a, ()> {
    Box::pin(async move {
        let refused = model.writable(stamped);
        if refused.is_err() {
            let mut rows = SelectAst::new(model.table, Vec::new());
            rows.and_filter(filter);
            if !crate::query::exists_rows(rows, false, &db).await? {
                return Ok(());
            }
        }
        refused
    })
}

/// `has_one(.., touch)`: the owned row moves its `updated_at` when the owner is written, as
/// Rails' `instance.touch` on the one child: one `UPDATE .. RETURNING`, so the child's
/// `after_touch`, commit callbacks and own touch relations run without a read first.
#[doc(hidden)]
pub async fn touch_children<R, E>(owner: &R::Source, db: &E) -> Result<()>
where
    R: crate::load::Relation,
    R::Target: Keyed,
    E: Executor,
{
    let Some(key) = R::source_key(owner) else {
        return Ok(());
    };
    let hops = R::hops();
    let [hop] = hops.as_slice() else {
        return Ok(());
    };
    let Some(filter) = touch_condition::<R>(owner) else {
        return Ok(());
    };
    // Rails `touch_later`s the owned row: inside a savepoint block the `UPDATE` waits for the
    // block's end, so a child the same save inserts is touched too (it matches by the owner's
    // key). A child with callbacks to run is touched at once.
    let later = format!("{}:{}:{:?}", hop.to_table, hop.to_col, key.to_bind());
    touch_rows_with::<R::Target, E>(filter, &[], Some(later), None, db).await
}

/// `UPDATE parent SET column = column + delta WHERE key` for a `counter_cache`:
/// never a read-modify-write. A key of `NULL` and a parent that is gone send nothing.
#[doc(hidden)]
pub async fn count_parent<P, E>(
    column: &'static str,
    key: Option<P::Key>,
    delta: i64,
    db: &E,
) -> Result<()>
where
    P: Keyed,
    E: Executor,
{
    let Some(key) = key else {
        return Ok(());
    };
    let name = watch::row_name(P::TABLE, &key);
    count_where_touch::<P, E>(column, key_filter::<P>(&key), delta, None, Some(name), db).await
}

/// [`count_parent`] for a `belongs_to` with `primary_key = col`: the parent is the row whose
/// `key_col` holds `key`.
#[doc(hidden)]
pub async fn count_parent_on<P, K, E>(
    column: &'static str,
    key_col: &'static str,
    key: Option<K>,
    delta: i64,
    db: &E,
) -> Result<()>
where
    P: Model,
    K: crate::types::SqlType,
    E: Executor,
{
    let Some(key) = key else {
        return Ok(());
    };
    let filter = Node::column(P::TABLE, key_col).binary(BinOp::Eq, Node::Bind(key.to_bind()));
    count_where::<P, E>(column, filter, delta, db).await
}

async fn count_where<P, E>(column: &'static str, filter: Node, delta: i64, db: &E) -> Result<()>
where
    P: Model,
    E: Executor,
{
    count_where_touch::<P, E>(column, filter, delta, None, None, db).await
}

/// `count_parent` for a relation that also has `touch`: Rails sends ONE `UPDATE` for the
/// counter, the stamps and the lock bump. A parent with callbacks to run (or a model without
/// stamp columns, or one inside `no_touching`) keeps the two statements, touch first.
#[doc(hidden)]
pub async fn count_parent_touch<P, E>(
    column: &'static str,
    key: Option<P::Key>,
    delta: i64,
    extra: &[&'static str],
    db: &E,
) -> Result<()>
where
    P: Keyed,
    E: Executor,
{
    let Some(key) = key else {
        return Ok(());
    };
    let name = watch::row_name(P::TABLE, &key);
    count_where_touch::<P, E>(
        column,
        key_filter::<P>(&key),
        delta,
        Some(extra),
        Some(name),
        db,
    )
    .await
}

/// [`count_parent_touch`] for a `belongs_to` with `primary_key = col`.
#[doc(hidden)]
pub async fn count_parent_on_touch<P, K, E>(
    column: &'static str,
    key_col: &'static str,
    key: Option<K>,
    delta: i64,
    extra: &[&'static str],
    db: &E,
) -> Result<()>
where
    P: Model,
    K: crate::types::SqlType,
    E: Executor,
{
    let Some(key) = key else {
        return Ok(());
    };
    let filter = Node::column(P::TABLE, key_col).binary(BinOp::Eq, Node::Bind(key.to_bind()));
    count_where_touch::<P, E>(column, filter, delta, Some(extra), None, db).await
}

/// `name`: the row by its key, as [`watch`] calls it.
async fn count_where_touch<P, E>(
    column: &'static str,
    filter: Node,
    delta: i64,
    touch: Option<&[&'static str]>,
    name: Option<String>,
    db: &E,
) -> Result<()>
where
    P: Model,
    E: Executor,
{
    let mut stamps: &[&'static str] = &[];
    let mut stamp = false;
    if let Some(extra) = touch {
        let touchable = !(db.__no_touch(P::TABLE) || P::UPDATED_AT.is_empty() && extra.is_empty());
        // Rails' counter update carries the stamps and the lock bump in its own `UPDATE`. A parent in memory then runs its
        // `after_touch` callbacks and touches its own `touch` parents (`increment!(.., touch:)`); on one known by its key
        // alone nothing runs.
        if touchable {
            stamp = true;
            stamps = extra;
        }
    }
    let info = crate::model::column_info(P::COLUMNS, column);
    let wide = info.is_some_and(|c| c.logical == LogicalType::BigInt);
    let amount = if wide {
        Bind::I64(delta.abs())
    } else {
        Bind::I32(i32::try_from(delta.abs()).unwrap_or(1))
    };
    let base = Node::column(P::TABLE, column);
    let base = if info.is_some_and(|c| c.nullable) {
        let zero = if wide { Bind::I64(0) } else { Bind::I32(0) };
        Node::Func(Func::Coalesce, vec![base, Node::Bind(zero)])
    } else {
        base
    };
    let op = if delta < 0 { BinOp::Sub } else { BinOp::Add };
    let mut sets = vec![(column, base.binary(op, Node::Bind(amount)))];
    // Rails' counter updates (up and down) move the parent's lock version too. A parent being
    // soft-deleted checks its own version before its dependents count down (`delete_body`).
    if let Some(moved) = lock_moved(crate::facts::facts::<P>())
        && moved.0 != column
    {
        sets.push(moved);
    }
    if stamp {
        let now = db.now();
        for c in P::UPDATED_AT.iter().chain(stamps) {
            if !sets.iter().any(|(name, _)| name == c) {
                sets.push((
                    *c,
                    Node::Bind(stamp_bind(crate::facts::facts::<P>(), c, now)),
                ));
            }
        }
    }
    let runs =
        stamp && (P::HOOKED || P::TOUCHES) && name.as_deref().is_some_and(watch::holds_parent);
    let ast = UpdateAst {
        table: P::TABLE,
        sets,
        filter: Some(filter),
        returning: if runs {
            column_names(crate::facts::facts::<P>())
        } else {
            Vec::new()
        },
    };
    let statement = crate::render::update(&ast, db.dialect())?;
    if !runs {
        db.__execute(statement).await?;
        watch::moved_named(name.as_deref(), &[], false);
        return Ok(());
    }
    let rows = db.__fetch(statement).await?;
    watch::moved_named(name.as_deref(), &[], false);
    for row in Names::whole::<P>().rows(rows)? {
        let touched = P::__from_row(&row, 0)?;
        if let Some(chain) = P::__chain().filter(|_| P::HOOKED) {
            chain.__touched(&touched)?;
        }
        if P::TOUCHES {
            steps::touch_on(&touched, db).await?;
        }
    }
    Ok(())
}

/// What a `dependent` option does to the rows that depend on a deleted record. Also the
/// argument of `collection.delete_all(how).on(&db)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dependent {
    /// Delete each row through the typed delete path (hooks and their dependents run).
    Delete,
    /// One `DELETE` of every row.
    DeleteAll,
    /// One `UPDATE` setting the foreign key to `NULL`.
    Nullify,
    /// `Error::ForeignKeyViolation` when a row depends on the record.
    Restrict,
    /// `Error::Validation` with a `base` error naming the dependents (Rails
    /// `restrict_with_error`); the delete does not happen.
    RestrictWithError,
    /// `Error::DeleteRestricted` when a row depends on the record (Rails `restrict_with_exception`,
    /// `ActiveRecord::DeleteRestrictionError`); the delete does not happen.
    RestrictWithException,
    /// The children are destroyed after the owner's transaction commits, by a job the pool's
    /// `AsyncDestroyer` takes (Rails `dependent: :destroy_async`).
    DestroyAsync,
}

/// Run one `dependent` option of the relation `R` for `source`.
#[doc(hidden)]
pub async fn run_dependent<R, E>(how: Dependent, source: &R::Source, db: &E) -> Result<()>
where
    R: crate::load::Relation,
    R::Target: Keyed,
    E: Executor,
{
    take_out::<R, E>(how, source, db).await.map(|_| ())
}

/// [`run_dependent`], answering how many rows it took out.
#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
pub(crate) async fn take_out<R, E>(how: Dependent, source: &R::Source, db: &E) -> Result<u64>
where
    R: crate::load::Relation,
    R::Target: Keyed,
    E: Executor,
{
    let Some(key) = R::source_key(source) else {
        return Ok(0);
    };
    // A soft-deleted parent soft-deletes its soft children and leaves the others alone: no
    // hard delete, no nullify (the parent row is still there); a restrict still checks.
    if soft_deleting::<R::Source, E>(db) {
        match how {
            Dependent::Nullify => return Ok(0),
            Dependent::Delete | Dependent::DeleteAll
                if <R::Target as Model>::SOFT_DELETE.is_none() =>
            {
                return Ok(0);
            }
            _ => {}
        }
    }
    let mut query = crate::query::members_of::<R>(source, &key);
    // The parent is really deleted (or force-deleted): so are its children, soft-deleted
    // ones too.
    let really = forcing(db);
    if really {
        query = query.lifted();
    }
    let model = crate::facts::facts::<R::Target>();
    if R::KIND == "has_one" {
        // A `has_one` acts on the record it holds, not on the owner's other rows.
        query = query.only_first();
    }
    match how {
        Dependent::Delete => {
            // The owner's delete takes the children out through the remove callbacks as Rails
            // does: every `before_remove`, then each delete, then every `after_remove`.
            let children = query.__in_all(db).await?;
            for child in &children {
                graph::before_remove::<R>(source, Member::Stored(child))?;
            }
            // A soft-deleted owner stays, and so does its count.
            let owner_key = match R::hops().as_slice() {
                [hop] if really && R::KIND != "belongs_to" => Some((hop.to_col, hop.rest)),
                _ => None,
            };
            for child in &children {
                // Rails sets `destroyed_by_association` for a has_one / has_many dependent only; a
                // belongs_to `dependent: :destroy` destroys its target as itself (belongs_to_association.rb).
                // `delete_boxed` boxes: a cascade is recursive (owner, children, grandchildren), and in
                // a debug build each level's inline future outgrew a 2 MB stack.
                let how = DestroyMode {
                    force: really,
                    assoc: Some(R::KIND != "belongs_to"),
                    present: false,
                    owner_key,
                };
                delete_boxed(child, Erased::new(db), how).await?;
            }
            for child in &children {
                graph::after_remove::<R>(source, Member::Stored(child))?;
            }
            Ok(children.len() as u64)
        }
        Dependent::Restrict => {
            if query.__in_exists(db).await? {
                return Err(Error::ForeignKeyViolation(Box::new(
                    crate::error::Violation {
                        table: Some(<R::Target as Model>::TABLE.to_owned()),
                        // Rails `DeleteRestrictionError`: "Cannot delete record because of dependent <name>".
                        message: format!("Cannot delete record because of dependent {}", R::NAME),
                        ..crate::error::Violation::default()
                    },
                )));
            }
            Ok(0)
        }
        // `dependent: :destroy_async` goes through `run_dependent_async`, which the model's expansion calls for
        // that relation alone: the cascade it starts is not part of this function's instantiation, which
        // a cyclic `dependent` graph would otherwise unroll without end.
        Dependent::DestroyAsync => Err(Error::Configuration(
            "`dependent: :destroy_async` runs through `run_dependent_async`".to_owned(),
        )),
        Dependent::RestrictWithException => {
            if query.__in_exists(db).await? {
                return Err(Error::DeleteRestricted { relation: R::NAME });
            }
            Ok(0)
        }
        Dependent::RestrictWithError => {
            if query.__in_exists(db).await? {
                let kind = crate::error::ErrorKind::Restricted {
                    relation: R::NAME,
                    many: R::KIND != "has_one",
                };
                let mut errors = crate::error::ValidationErrors::new();
                errors.push_entry("base".to_owned(), kind.clone(), kind.message());
                return Err(Error::Validation(errors));
            }
            Ok(0)
        }
        Dependent::DeleteAll | Dependent::Nullify => {
            let hops = R::hops();
            let [hop] = hops.as_slice() else {
                return Err(Error::Unsupported {
                    feature: "`dependent` on a `through` relation",
                    dialect: db.dialect(),
                });
            };
            let filter = if R::KIND == "has_one" {
                // It loads its row and acts on it only when there is one (Rails
                // `HasOneAssociation#delete`); a `has_many` sends its one statement whatever is there.
                let held = query.__in_all(db).await?;
                if held.is_empty() {
                    return Ok(0);
                }
                // Rails nullifies it with `update_columns`, which refuses a readonly column; the `update_all` of a
                // `has_many` does not.
                if matches!(how, Dependent::Nullify) {
                    let link = hop
                        .to_cols()
                        .into_iter()
                        .chain(hop.extra.map(|(_, c, _)| c));
                    model.writable(link)?;
                }
                let keys: Vec<_> = held.iter().map(Keyed::key).collect();
                Some(crate::model::keys_filter::<R::Target>(keys.iter()))
            } else {
                let mut ast = ungrouped(query.into_ast());
                if how == Dependent::Nullify {
                    ast.distinct = false;
                }
                if ast.limit.is_none() && ast.offset.is_none() {
                    ast.order.clear();
                }
                bulk_filter(model, ast, "delete_all", db.dialect())?
            };
            let soft = <R::Target as Model>::SOFT_DELETE.filter(|_| !really);
            let statement = dependent_statement(
                hop.to_table,
                filter,
                how,
                soft.map(|marker| soft_all_sets(model, marker, db.now())),
                || {
                    let mut sets: Vec<(&'static str, Node)> = hop
                        .to_cols()
                        .into_iter()
                        .map(|column| {
                            let logical = <R::Target as Model>::COLUMNS
                                .iter()
                                .find(|c| c.name == column)
                                .map_or(LogicalType::BigInt, |c| c.logical);
                            (column, Node::Bind(Bind::Null(logical)))
                        })
                        .collect();
                    if let Some((table, column, _)) = hop.extra
                        && table == hop.to_table
                    {
                        sets.push((column, Node::Bind(Bind::Null(LogicalType::Text))));
                    }
                    // A `has_many` is `update_all`, which moves the version; a `has_one` is
                    // `update_columns`, which does not.
                    if R::KIND != "has_one" {
                        sets.extend(lock_moved(crate::facts::facts::<R::Target>()));
                    }
                    sets
                },
                db.dialect(),
            )?;
            db.__execute(statement).await
        }
    }
}

/// The write a `dependent` option sends to the rows `filter` selects: `delete_all` sets the
/// soft-delete marker when `soft` holds its sets, else deletes; any other option nulls `nulls()`.
fn dependent_statement(
    table: &'static str,
    filter: Option<Node>,
    how: Dependent,
    soft: Option<Vec<(&'static str, Node)>>,
    nulls: impl FnOnce() -> Vec<(&'static str, Node)>,
    dialect: Dialect,
) -> Result<Statement> {
    if how == Dependent::DeleteAll && soft.is_none() {
        return crate::render::delete(&DeleteAst { table, filter }, dialect);
    }
    let sets = soft
        .filter(|_| how == Dependent::DeleteAll)
        .unwrap_or_else(nulls);
    crate::render::update(
        &UpdateAst {
            table,
            sets,
            filter,
            returning: Vec::new(),
        },
        dialect,
    )
}

/// `ast` for a write that names every row it reaches: Rails leaves the `GROUP BY` out of a
/// `delete_all` or `update_all` that has no `HAVING`.
fn ungrouped(mut ast: SelectAst) -> SelectAst {
    if ast.having.is_none() {
        ast.group_by.clear();
    }
    ast
}

/// A `dependent` write cannot run through a relation scope that is pending or joins.
fn scope_writable(scope: &crate::load::HopScope, dialect: Dialect) -> Result<()> {
    match scope
        .pending
        .or_else(|| {
            let joins = !scope.joins.is_empty() || !scope.raw_joins.is_empty();
            joins.then_some(crate::load::WRITE_SCOPE_JOINS)
        })
        .or_else(|| {
            let cut = scope.limit.is_some() || scope.offset.is_some() || scope.having.is_some();
            cut.then_some(crate::load::WRITE_SCOPE_CUT)
        }) {
        Some(feature) => Err(Error::Unsupported { feature, dialect }),
        None => Ok(()),
    }
}

/// Run the `dependent` option of a `through` relation `R`. Rails acts on
/// the join rows, not on the targets: the rows of `T` (the relation `through` names) that
/// reach a target through `source` are deleted (`Delete`: each through its own delete,
/// `DeleteAll`: one `DELETE`) or have their `source` key set to `NULL` (`Nullify`);
/// `Restrict` refuses while a target is reached. `T` must be one plain link.
#[doc(hidden)]
pub async fn run_dependent_through<R, T, E>(
    how: Dependent,
    source: &R::Source,
    db: &E,
) -> Result<()>
where
    R: crate::load::Relation,
    R::Target: Keyed,
    T: crate::load::Relation<Source = R::Source, Key = R::Key>,
    T::Target: Keyed,
    E: Executor,
{
    let Some(key) = R::source_key(source) else {
        return Ok(());
    };
    if matches!(
        how,
        Dependent::Restrict | Dependent::RestrictWithError | Dependent::RestrictWithException
    ) {
        return run_dependent::<R, E>(how, source, db).await;
    }
    // A soft-deleted parent leaves plain join rows alone and soft-deletes soft ones.
    let soft_join = <T::Target as Model>::SOFT_DELETE;
    let softly = soft_deleting::<R::Source, E>(db);
    if softly && (how == Dependent::Nullify || soft_join.is_none()) {
        return Ok(());
    }
    let through = T::hops();
    let all = R::hops();
    let ([join], [first, ..]) = (through.as_slice(), &all[through.len().min(all.len())..]) else {
        return Err(Error::Unsupported {
            feature: "`dependent` on a `through` over a `through` relation (Rails: read-only)",
            dialect: db.dialect(),
        });
    };
    if join.is_composite() || first.is_composite() {
        return Err(Error::Unsupported {
            feature: "`dependent` on a `through` over a composite foreign key",
            dialect: db.dialect(),
        });
    }
    scope_writable(&join.scope, db.dialect())?;
    let reached = crate::load::reaches(&all[1..], <R::Target as Model>::TABLE);
    if how == Dependent::Delete {
        let rows = crate::query::related_query::<T>(&key)
            .filter_node(reached)
            .__in_all(db)
            .await?;
        for row in rows {
            delete_record::<T::Target, E>(&row, db).await?;
        }
        Ok(())
    } else {
        let mut filter = join.to_eq(join.to_table, key.to_bind());
        if let Some(scope) = &join.scope.filter {
            filter = filter.and(scope.clone());
        }
        let filter = filter.and(reached);
        let statement = dependent_statement(
            join.to_table,
            Some(filter),
            how,
            soft_join
                .filter(|_| softly)
                .map(|marker| soft_all_sets(crate::facts::facts::<T::Target>(), marker, db.now())),
            || {
                let logical = <T::Target as Model>::COLUMNS
                    .iter()
                    .find(|c| c.name == first.from_col)
                    .map_or(LogicalType::BigInt, |c| c.logical);
                let mut sets = vec![(first.from_col, Node::Bind(Bind::Null(logical)))];
                sets.extend(lock_moved(crate::facts::facts::<T::Target>()));
                sets
            },
            db.dialect(),
        )?;
        db.__execute(statement).await?;
        Ok(())
    }
}

/// A deleted record takes its `has_and_belongs_to_many` join rows with it. A soft delete is
/// an `UPDATE` (Rails would not touch the join table either), so the rows stay and `restore`
/// gives the record its associations back; `force_destroy` takes them.
#[doc(hidden)]
pub async fn run_dependent_habtm<R, E>(source: &R::Source, db: &E, force: bool) -> Result<()>
where
    R: crate::load::Habtm,
    E: Executor,
{
    if !force && <R::Source as Model>::SOFT_DELETE.is_some() {
        return Ok(());
    }
    let Some(key) = R::source_key(source) else {
        return Ok(());
    };
    let hops = R::hops();
    let Some(join) = hops.first() else {
        return Ok(());
    };
    let statement = crate::render::delete(
        &DeleteAst {
            table: join.to_table,
            filter: Some(
                Node::column(join.to_table, join.to_col)
                    .binary(BinOp::Eq, Node::Bind(key.to_bind())),
            ),
        },
        db.dialect(),
    )?;
    db.__execute(statement).await?;
    Ok(())
}

/// Run the runtime callbacks that apply to this write (`on:` filter), after the static ones.
fn run_dynamic(list: &[crate::exec::DynamicRun], record: &dyn std::any::Any, op: Op) {
    for (on, run) in list {
        if on.is_none_or(|wanted| wanted == op) {
            run(record, op);
        }
    }
}

/// A record whose write waits for its transaction, with what its commit and rollback call. A model
/// without callbacks has only the runtime ones, which may ask for the record.
struct Written {
    row: Box<dyn Row>,
    kind: &'static Kind,
}

impl Written {
    fn hooked(&self) -> Result<Option<&dyn row::Hooked>> {
        self.kind.hooked_row(&*self.row)
    }
    fn committed(&self, op: Op, in_order: bool) -> Result<()> {
        match self.hooked()? {
            Some(row) => row.after_commit(op, in_order),
            None => Ok(()),
        }
    }
    fn undone(&self, op: Op, in_order: bool) -> Result<()> {
        match self.hooked()? {
            Some(row) => row.after_rollback(op, in_order),
            None => Ok(()),
        }
    }
    fn before_commit(&self, op: Op) -> Result<()> {
        match self.hooked()? {
            Some(row) => row.before_commit(op),
            None => Ok(()),
        }
    }
    fn before_commit_in<'a>(
        self: std::sync::Arc<Self>,
        op: Op,
        tx: &'a crate::exec::Transaction<'_>,
    ) -> TxFuture<'a> {
        Box::pin(async move {
            match self.hooked()? {
                Some(row) => row.before_commit_in(op, tx).await,
                None => Ok(()),
            }
        })
    }
    fn after_commit_in(self: std::sync::Arc<Self>, op: Op, pool: &crate::exec::Db) -> TxFuture<'_> {
        Box::pin(async move {
            match self.hooked()? {
                Some(row) => row.after_commit_in(op, pool).await,
                None => Ok(()),
            }
        })
    }
}

/// Queue what a write wants done when its transaction ends: one shared copy of the row for
/// the commit and rollback callbacks, and a `before_commit` closure only when the chain has one.
/// `written`, for a write queued before its statement, is set once that ran.
fn defer_written(
    record: &dyn Row,
    op: Op,
    written: Option<crate::exec::Written>,
    db: &Erased<'_>,
) -> Result<()> {
    let kind = record.kind();
    let model = kind.facts.type_id;
    let key = record.id();
    let before_commit = kind
        .chain()
        .is_some_and(callbacks::ChainCore::has_before_commit);
    let shared = std::sync::Arc::new(Written {
        row: record.copy(),
        kind,
    });
    let (committed, undone) = (shared.clone(), shared.clone());
    let identity = key.map(|key| format!("{key:?}"));
    let in_order = db.__hooks().is_none_or(|h| h.commit_in_order());
    // Runtime callbacks (`set_callback`): asked once per write, and only when any was ever set.
    let (on_commit_dyn, on_rollback_dyn) = match db.__hooks() {
        Some(h) if h.dynamic.any() => (
            h.dynamic
                .resolve(model, crate::exec::CallbackPhase::AfterCommit, in_order),
            h.dynamic
                .resolve(model, crate::exec::CallbackPhase::AfterRollback, in_order),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    let mut deferred = Deferred::new(
        op,
        move |op| {
            committed.committed(op, in_order)?;
            run_dynamic(&on_commit_dyn, committed.row.any(), op);
            Ok(())
        },
        move |op| {
            let result = undone.undone(op, in_order);
            run_dynamic(&on_rollback_dyn, undone.row.any(), op);
            result
        },
    );
    if let Some(key) = identity {
        deferred = deferred.of(model, key);
    }
    if let Some(written) = written {
        deferred = deferred.once(written);
    }
    deferred = deferred.first(db.__hooks().is_some_and(|h| h.commit_first()));
    if before_commit {
        let shared = shared.clone();
        deferred = deferred.before(move |op| shared.before_commit(op));
    }
    let idle = probe::Idle::of(kind);
    // `before_commit_in` / `after_commit_in`: only a transaction can hold them.
    if kind.hooked
        && !(idle.has(probe::Hook::BeforeCommitIn) && idle.has(probe::Hook::AfterCommitIn))
        && db.__in_transaction()
    {
        let (writing_before, writing_after) = (shared.clone(), shared);
        deferred = deferred.writing(
            move |op, tx| writing_before.before_commit_in(op, tx),
            move |op, pool| writing_after.after_commit_in(op, pool),
        );
    }
    db.__defer(deferred)
}

/// `INSERT` one row without `RETURNING`: the number of rows inserted.
#[doc(hidden)]
pub async fn insert_only<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<u64>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    // The hooks see the stored row, so a hooked model reads it back.
    if M::HOOKED || M::TOUCHES || M::COUNTS || M::QUERY_RULES {
        return insert::<M, E>(given, db).await.map(|_| 1);
    }
    crate::encryption::declare_encrypted_attributes::<M>();
    let model = crate::facts::facts::<M>();
    let mut given = crate::password::settled::<M, _>(given).await?;
    let Marks {
        skip,
        contexts,
        required,
        owner,
    } = take_marks(&mut given);
    if !skip {
        let draft = Draft::creating(&mut given).in_contexts(contexts);
        let checked = check_rules::<M>(&draft.built_for(owner.as_ref()));
        if required {
            with_missing(Kind::of::<M>(), &given, checked)?;
        } else {
            checked?;
        }
    }
    check_filled(model, &given, required)?;
    if M::GENERATED {
        M::__check_generated(&Draft::creating(&mut given))?;
    }
    let (columns, binds) = stored_row(model, given, db.now(), M::RECORD_TIMESTAMPS);
    let ast = InsertAst {
        table: M::TABLE,
        columns,
        rows: crate::ast::InsertRows::one(binds),
        conflict: None,
        returning: Vec::new(),
        returning_exprs: Vec::new(),
    };
    db.__execute(crate::render::insert(&ast, db.dialect())?)
        .await
}

/// Give the managed timestamps the clock's value unless the write set them, so that hooks
/// that run before the insert see them.
fn prestamp(model: &crate::facts::Facts, given: &mut Vec<(&'static str, Bind)>, now: Timestamp) {
    for managed in model.created_at.iter().chain(model.updated_at).copied() {
        if !given.iter().any(|(name, _)| *name == managed) {
            given.push((managed, stamp_bind(model, managed, now)));
        }
    }
}

/// What one create shape stores: a setter called twice keeps its last value, the
/// managed timestamps are filled in, and the columns are in the model's order, so
/// that two rows setting the same columns have the same column list.
pub(crate) fn stored_row(
    model: &crate::facts::Facts,
    given: Vec<(&'static str, Bind)>,
    now: Timestamp,
    record: bool,
) -> (Vec<&'static str>, Vec<Bind>) {
    let mut columns = Vec::new();
    let binds = stored_row_into(model, given, now, record, &mut columns);
    (columns, binds)
}

/// A `given` slot already moved into the output.
const TAKEN: &str = "\0taken";

/// [`stored_row`] writing the column list into `columns` (cleared first), so a bulk insert
/// reuses one list for every row. The row's values are moved once, column by column in the
/// model's order, into a vector sized for them: no sort, no second pair of vectors.
pub(crate) fn stored_row_into(
    model: &crate::facts::Facts,
    given: Vec<(&'static str, Bind)>,
    now: Timestamp,
    record: bool,
    columns: &mut Vec<&'static str>,
) -> Vec<Bind> {
    let mut binds = Vec::new();
    place_row(model, &mut { given }, now, record, columns, &mut binds);
    binds
}

/// How the row before was stored, for a bulk insert: its rows nearly always repeat one shape.
#[derive(Default)]
struct RowHint {
    /// The names it was given, in the order given; empty when the row says nothing of the next.
    names: Vec<&'static str>,
    /// Where each column's value comes from.
    steps: Vec<Step>,
    /// Its values were given in the order of the columns.
    ordered: bool,
    /// The managed timestamps it set itself.
    explicit: Vec<&'static str>,
}

/// Where the value of a column comes from, for a row like the one before.
enum Step {
    /// The value given at this place.
    Given(usize, LogicalType),
    /// The same for every row: a managed timestamp, or a lock version's start.
    Same(Bind),
}

impl RowHint {
    /// Append the values of a row to `binds`. `true` when it has the columns of the row before, and
    /// `columns` still holds them.
    fn store(
        &mut self,
        model: &crate::facts::Facts,
        mut given: Vec<(&'static str, Bind)>,
        now: Timestamp,
        record: bool,
        columns: &mut Vec<&'static str>,
        binds: &mut Vec<Bind>,
    ) -> bool {
        let repeats = !self.names.is_empty()
            && given.len() == self.names.len()
            && given.iter().zip(&self.names).all(|((n, _), h)| same(n, h));
        if repeats && self.ordered {
            let mut values = given.into_iter();
            binds.reserve(self.steps.len());
            for step in &self.steps {
                match step {
                    Step::Given(..) => binds.extend(values.next().map(|(_, bind)| bind)),
                    Step::Same(bind) => binds.push(bind.clone()),
                }
            }
            return true;
        }
        if repeats {
            binds.extend(self.steps.iter().map(|step| match step {
                Step::Given(at, logical) => {
                    std::mem::replace(&mut given[*at].1, Bind::Null(*logical))
                }
                Step::Same(bind) => bind.clone(),
            }));
            return true;
        }
        self.explicit.clear();
        self.explicit.extend(
            model
                .updated_at
                .iter()
                .chain(model.created_at)
                .copied()
                .filter(|c| given.iter().any(|(name, _)| same(name, c))),
        );
        self.names.clear();
        self.steps.clear();
        let start = binds.len();
        if let Some(slots) = place_row(model, &mut given, now, record, columns, binds) {
            self.names.extend(given.iter().map(|(name, _)| *name));
            let mut stored = binds[start..].iter();
            for (info, &slot) in model.columns.iter().zip(&slots) {
                let slot = usize::from(slot);
                if slot < given.len() {
                    stored.next();
                    self.steps.push(Step::Given(slot, info.logical));
                } else if columns.get(self.steps.len()) == Some(&info.name) {
                    self.steps.extend(stored.next().cloned().map(Step::Same));
                }
            }
            self.ordered = slots
                .iter()
                .filter(|slot| usize::from(**slot) < given.len())
                .is_sorted();
        }
        false
    }
}

/// [`stored_row_into`] appending the row's values to `binds`. The place of each column's value in
/// `values`, whose names it leaves, when every name was a column set once.
fn place_row(
    model: &crate::facts::Facts,
    values: &mut Vec<(&'static str, Bind)>,
    now: Timestamp,
    record: bool,
    columns: &mut Vec<&'static str>,
    binds: &mut Vec<Bind>,
) -> Option<[u8; 64]> {
    let stamps: &[&str] = if record { model.created_at } else { &[] };
    let updated: &[&str] = if record { model.updated_at } else { &[] };
    let stamped = |name: &str| stamps.iter().chain(updated).any(|s| same(s, name));
    // A `#[transient]` value is read by the validations and stored nowhere.
    values.retain(|(name, _)| !name.starts_with('~'));
    columns.clear();
    if let Some(at) = column_slots(model, values, stamps, updated) {
        // Every name is a column set once: each value moves straight to its column.
        columns.reserve(model.columns.len());
        binds.reserve(model.columns.len());
        for (info, &slot) in model.columns.iter().zip(&at) {
            if let Some(slot) = values.get_mut(usize::from(slot)) {
                columns.push(slot.0);
                binds.push(std::mem::replace(&mut slot.1, Bind::Null(info.logical)));
            } else if stamped(info.name) {
                columns.push(info.name);
                binds.push(stamp_of(info.logical, now));
            } else if model.lock_version == Some(info.name) && info.nullable {
                columns.push(info.name);
                binds.push(lock_start(info.logical));
            }
        }
        return Some(at);
    }
    // A column set twice keeps the first slot and the last value.
    let mut at = 1;
    while at < values.len() {
        match values[..at]
            .iter()
            .position(|(seen, _)| *seen == values[at].0)
        {
            Some(first) => {
                let (_, bind) = values.remove(at);
                values[first].1 = bind;
            }
            None => at += 1,
        }
    }
    // The managed timestamps this row leaves to us (each once, however often it is listed).
    let mut missing = 0;
    for (i, managed) in stamps.iter().chain(updated).enumerate() {
        let listed_before = stamps.iter().chain(updated).take(i).any(|s| s == managed);
        if !listed_before && !values.iter().any(|(name, _)| name == managed) {
            missing += 1;
        }
    }
    columns.reserve(values.len() + missing + 1);
    let start = binds.len();
    binds.reserve(values.len() + missing + 1);
    let (mut taken, mut filled) = (0, 0);
    for info in model.columns {
        if let Some(slot) = values.iter_mut().find(|(name, _)| *name == info.name) {
            columns.push(slot.0);
            binds.push(std::mem::replace(&mut slot.1, Bind::Null(info.logical)));
            slot.0 = TAKEN;
            taken += 1;
        } else if stamped(info.name) {
            columns.push(info.name);
            binds.push(stamp_of(info.logical, now));
            filled += 1;
        } else if model.lock_version == Some(info.name) && info.nullable {
            columns.push(info.name);
            binds.push(lock_start(info.logical));
        }
    }
    if taken < values.len() || filled < missing {
        // Names that are not columns go first, as their (absent) position sorts first: the
        // row's own in the order given, then the managed timestamps the table lacks.
        let mut front: Vec<(&'static str, Bind)> = std::mem::take(values)
            .into_iter()
            .filter(|(name, _)| *name != TAKEN)
            .collect();
        for managed in stamps.iter().chain(updated).copied() {
            if crate::model::column_index(model.columns, managed).is_none()
                && !front.iter().any(|(name, _)| *name == managed)
            {
                front.push((managed, stamp_bind(model, managed, now)));
            }
        }
        let (names, front_binds): (Vec<_>, Vec<_>) = front.into_iter().unzip();
        columns.splice(0..0, names);
        binds.splice(start..start, front_binds);
    }
    None
}

/// Two column names are equal. Names are `&'static str`s from the same macro expansion, so
/// they are usually one string: the address settles it without reading the bytes.
#[inline]
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && (std::ptr::eq(a.as_ptr(), b.as_ptr()) || a == b)
}

/// Two column lists are equal, name by name (see [`same`]).
fn same_names(a: &[&str], b: &[&str]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// A nullable lock column starts at 0 (Rails' lock type), not at NULL.
const fn lock_start(logical: LogicalType) -> Bind {
    if matches!(logical, LogicalType::BigInt) {
        Bind::I64(0)
    } else {
        Bind::I32(0)
    }
}

/// Where each of `M`'s columns is in `values` (`u8::MAX`: not set), when every name is a
/// column set once and every managed timestamp is a column: the shape of nearly every row.
/// `None` sends the row down [`stored_row_into`]'s general path.
fn column_slots(
    model: &crate::facts::Facts,
    values: &[(&'static str, Bind)],
    stamps: &[&str],
    updated: &[&str],
) -> Option<[u8; 64]> {
    const NONE: u8 = u8::MAX;
    if model.columns.len() > 64 || values.len() >= usize::from(NONE) {
        return None;
    }
    let mut at = [NONE; 64];
    // Values nearly always come in the order of the columns: look from the last one's on first.
    let mut next = 0;
    for (i, (name, _)) in values.iter().enumerate() {
        let column = (next..model.columns.len())
            .chain(0..next)
            .find(|&at| same(model.columns[at].name, name))?;
        next = column + 1;
        if at[column] != NONE {
            return None;
        }
        at[column] = u8::try_from(i).ok()?;
    }
    let all_columns = stamps
        .iter()
        .chain(updated)
        .all(|s| model.columns.iter().any(|c| same(c.name, s)));
    all_columns.then_some(at)
}

/// A finished create shape — every required column set — as one row of
/// [`InsertMany`]. `#[model]` implements it for `NewPost`; it is what
/// `Post::create` and `Post::insert_all` take.
/// The `NewPost` struct `#[model]` generates: the columns it was given are what
/// [`Model::find_or_create_by`] matches on.
pub trait NewRecord<M: Model>: NewRow<M> + crate::write::assoc::PartialRow<M> {
    #[doc(hidden)]
    fn __given(&self) -> Vec<(&'static str, Bind)>;
}

/// The `PostChanges` struct `#[model]` generates: the columns an update sets, for
/// [`Record::update`](crate::model::Record::update).
pub trait ChangeRow<M: Model> {
    #[doc(hidden)]
    fn __sets(self) -> Vec<(&'static str, Bind)>;
}

/// `column = value AND ..` (`IS NULL` for a NULL) over the given columns of `M`'s table, the
/// values as the write normalizes them.
pub(crate) fn pinned<M: Model>(given: &[(&'static str, Bind)]) -> Option<Node> {
    given
        .iter()
        .filter(|(name, _)| crate::model::column_index(M::COLUMNS, name).is_some())
        .map(|(column, bind)| {
            let col = Node::Column {
                table: M::TABLE,
                column,
            };
            match M::__normalize(column, bind.clone()) {
                Bind::Null(_) => Node::IsNull(Box::new(col)),
                bind => Node::Binary(Box::new(col), BinOp::Eq, Box::new(Node::Bind(bind))),
            }
        })
        .reduce(|a, b| a.joined(BinOp::And, b))
}

pub trait NewRow<M: Model> {
    /// The columns the shape sets, in call order.
    #[doc(hidden)]
    fn __values(self) -> Vec<(&'static str, Bind)>;

    /// The record `Model.new(..)` is in Rails, held as a value: every column as the
    /// shape sets it, else the table's own default, else NULL. See [`Unsaved`].
    fn unsaved<E: Executor>(self, db: &E) -> impl Future<Output = Result<Unsaved<M>>> + Send
    where
        Self: Sized + Send,
    {
        async move { Unsaved::build(self.__values(), db).await }
    }
}

/// A whole record is a row to insert: every column as the record holds it, its key and
/// timestamps included (fixtures, seeds, copies). No `generate` filling, no STI default and
/// no validation: the record already has its values.
impl<M: Model> NewRow<M> for M {
    fn __values(self) -> Vec<(&'static str, Bind)> {
        let mut values: Vec<_> = M::COLUMNS
            .iter()
            .map(|c| c.name)
            .zip(self.__binds())
            .collect();
        values.push((SKIP_VALIDATION, Bind::Bool(true)));
        values
    }
}

/// The most binds one statement may carry.
pub(crate) const fn bind_limit(dialect: Dialect) -> usize {
    match dialect {
        Dialect::Sqlite => 32_766,
        Dialect::Postgres => 65_535,
    }
}

/// The statements for a list of rows: consecutive rows that set the same columns share
/// one `INSERT`, split so that none carries more than `limit` binds. `conflict` gives
/// the `ON CONFLICT` of a statement from its column list and the update timestamps its
/// rows set themselves.
pub(crate) fn plan_statements<M: Model>(
    rows: Vec<Vec<(&'static str, Bind)>>,
    now: Timestamp,
    limit: usize,
    returning: &[&'static str],
    record: bool,
    conflict: &ConflictFn<'_>,
) -> Vec<InsertAst> {
    let mut out: Vec<(InsertAst, Vec<&'static str>)> = Vec::new();
    // One column list for every row; a statement copies it only when it starts.
    let mut columns = Vec::new();
    let mut hint = RowHint::default();
    let mut left = rows.len();
    for given in rows {
        left -= 1;
        // Nearly every row belongs to the statement of the row before: its values are written there.
        let mut own = Vec::new();
        let (binds, start) = match out.last_mut() {
            Some((last, _)) => {
                let start = last.rows.binds.len();
                (&mut last.rows.binds, start)
            }
            None => (&mut own, 0),
        };
        let facts = crate::facts::facts::<M>();
        let repeats = hint.store(facts, given, now, record, &mut columns, binds);
        let explicit = &hint.explicit;
        // A row of defaults only is `DEFAULT VALUES`, which inserts one row.
        let room = if columns.is_empty() {
            1
        } else {
            (limit / columns.len()).max(1)
        };
        match out.last_mut() {
            Some((last, was))
                if last.rows.len() < room
                    && (repeats
                        || same_names(&last.columns, &columns) && same_names(was, explicit)) =>
            {
                last.rows.end_row();
            }
            last => {
                if let Some((last, _)) = last {
                    own = last.rows.binds.split_off(start);
                }
                let mut rows = crate::ast::InsertRows::one(own);
                rows.reserve(left.min(room - 1), columns.len());
                out.push((
                    InsertAst {
                        table: M::TABLE,
                        conflict: conflict(&columns, explicit),
                        columns: columns.clone(),
                        rows,
                        returning: returning.to_vec(),
                        returning_exprs: Vec::new(),
                    },
                    explicit.clone(),
                ));
            }
        }
    }
    out.into_iter().map(|(ast, _)| ast).collect()
}

/// A bulk insert, from `Post::insert_all(rows)`: the rows go out in as few
/// statements as the bind limit allows, which is why it runs only inside a
/// transaction. Managed timestamps are set; hooks do not run.
#[must_use = "an insert does nothing until `.run()` or `.returning()` is awaited"]
pub struct InsertMany<M> {
    rows: Vec<Vec<(&'static str, Bind)>>,
    ignore_conflicts: bool,
    record_timestamps: Option<bool>,
    single: bool,
    /// Why nothing is written ([`CreateVia::bulk_refusal`]).
    refused: Option<Error>,
    _model: PhantomData<fn() -> M>,
}

impl<M> InsertMany<M> {
    /// Whether a conflicting row is skipped (`insert_all`, not `insert_all!`).
    #[doc(hidden)]
    #[must_use]
    pub const fn ignores_conflicts(&self) -> bool {
        self.ignore_conflicts
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable> InsertMany<M> {
    /// A bulk insert of `rows` (anything that is a [`NewRow`] of `M`: create shapes or
    /// whole records). `Post::insert_all` is this with the model fixed.
    pub fn new<R>(rows: R) -> Self
    where
        R: IntoIterator,
        R::Item: NewRow<M>,
    {
        Self {
            rows: rows
                .into_iter()
                .map(|row| {
                    let mut values = NewRow::__values(row);
                    sti_default::<M>(&mut values);
                    values
                })
                .collect(),
            ignore_conflicts: false,
            record_timestamps: None,
            single: false,
            refused: None,
            _model: PhantomData,
        }
    }

    /// [`new`](Self::new) for `Post::insert_all`: the rows start with the default scope's values, as every new row does.
    #[doc(hidden)]
    pub fn __of_model<R>(rows: R) -> Self
    where
        R: IntoIterator,
        R::Item: NewRow<M>,
    {
        let mut this = Self::new(rows);
        if M::SCOPED {
            this.rows.iter_mut().for_each(default_values::<M>);
        }
        this
    }

    /// Rails `insert` (one row) rather than `insert_all`: the statement is named `Book Insert`
    /// in logs and events instead of `Book Bulk Insert`. Nothing else changes.
    pub const fn insert(mut self) -> Self {
        self.single = true;
        self
    }

    const fn label(&self) -> (&'static str, crate::ast::StatementKind) {
        // Rails: `"Bulk " if inserts.many?`.
        let kind = if self.single || self.rows.len() < 2 {
            crate::ast::StatementKind::Insert
        } else {
            crate::ast::StatementKind::BulkInsert
        };
        (M::NAME, kind)
    }

    /// Rails' `record_timestamps:` option: stamp (or do not stamp) the managed timestamps
    /// of these rows whatever the model's `#[model(record_timestamps = ..)]` says.
    pub const fn record_timestamps(mut self, record: bool) -> Self {
        self.record_timestamps = Some(record);
        self
    }

    /// Skip the rows that would break a unique constraint (`ON CONFLICT DO NOTHING`)
    /// instead of failing; `run` then counts only the rows that were inserted.
    pub const fn on_conflict_ignore(mut self) -> Self {
        self.ignore_conflicts = true;
        self
    }

    pub(crate) fn __refused(mut self, refused: Option<Error>) -> Self {
        self.refused = refused;
        self
    }

    /// Hash the passwords of the rows, before a transaction holds a connection.
    async fn hashed(mut self) -> Result<Self> {
        if let Some(refused) = self.refused.take() {
            return Err(refused);
        }
        self.rows = crate::password::settled_rows::<M, _>(self.rows).await?;
        Ok(self)
    }

    /// The statements to send (see [`plan_statements`]).
    fn statements(
        self,
        now: Timestamp,
        limit: usize,
        returning: &[&'static str],
    ) -> Result<Vec<InsertAst>> {
        let conflict = self.ignore_conflicts;
        let record = self.record_timestamps.unwrap_or(M::RECORD_TIMESTAMPS);
        let mut rows = self.rows;
        check_rows::<M>(&mut rows)?;
        Ok(plan_statements::<M>(
            rows,
            now,
            limit,
            returning,
            record,
            &|_, _| conflict.then(crate::ast::ConflictAst::ignore),
        ))
    }

    /// Insert the rows and return how many were inserted. No rows, no statement.
    ///
    /// On a pool, a run of more than one statement (rows beyond the bind limit) opens a
    /// transaction of its own and is all or nothing; inside a transaction it joins it.
    pub async fn run<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<MultiStatement>,
    {
        let dialect = db.dialect();
        let label = self.label();
        let asts = self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(dialect), &[])?;
        run_asts(asts, db, label).await
    }

    /// Insert the rows and return them as the database stored them, in input order
    /// (rows skipped by `on_conflict_ignore` are absent).
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>>
    where
        E: Executor + Suits<MultiStatement>,
    {
        let dialect = db.dialect();
        let columns = column_names(crate::facts::facts::<M>());
        let label = self.label();
        let asts = self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(dialect), &columns)?;
        fetch_asts(asts, db, label, Names::whole::<M>, |row| {
            M::__from_row(row, 0)
        })
        .await
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable> InsertMany<M> {
    /// Insert the rows and return expressions over what was stored, in input order
    /// (`INSERT … RETURNING UPPER("name")`; Rails `returning: Arel.sql("UPPER(name) as name")`).
    /// `projection` is one expression or a tuple of them, as in `Query::select`.
    pub async fn returning_with<P, I, E>(self, projection: P, db: &E) -> Result<Vec<P::Output>>
    where
        P: Projection<M, I>,
        E: Executor + Suits<MultiStatement>,
    {
        let dialect = db.dialect();
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        let label = self.label();
        let mut asts = self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(dialect), &[])?;
        for ast in &mut asts {
            ast.returning_exprs.clone_from(&nodes);
        }
        fetch_asts(asts, db, label, Names::listed, |row| P::decode(row, &mut 0)).await
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable + Keyed> InsertMany<M> {
    /// Insert the rows and return their keys, in input order (rows skipped by
    /// `on_conflict_ignore` are absent): `INSERT … RETURNING "id"` and nothing else
    /// (Rails `insert_all` answers the primary key by default).
    pub async fn returning_keys<E>(self, db: &E) -> Result<Vec<M::Key>>
    where
        E: Executor + Suits<MultiStatement>,
    {
        let dialect = db.dialect();
        let label = self.label();
        let asts =
            self.hashed()
                .await?
                .statements(db.now(), bind_limit(dialect), M::KEY_COLUMNS)?;
        fetch_asts(
            asts,
            db,
            label,
            Names::listed,
            |row| match <M::Key as SqlType>::decode(row, 0)? {
                Some(key) => Ok(key),
                None => Err(Error::not_found(M::NAME)),
            },
        )
        .await
    }
}

/// Changeset target: one stored record. `PostChangeset<OneRow>` is what
/// `post.change()` returns.
pub struct OneRow(());
/// Changeset target: every row matching a query. `PostChangeset<ManyRows>` is what
/// `query.change()` returns.
pub struct ManyRows(());

/// What a changeset writes to.
#[derive(Clone)]
enum Target<M> {
    Record(M),
    Query(Box<SelectAst>),
}

/// The changeset behind the type `#[model]` generates (`PostChangeset<T>`), which is
/// the one to name: the columns to write and what to write them on.
#[doc(hidden)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct Changes<M, T> {
    sets: Vec<(&'static str, Node)>,
    /// `sets` with the digest of an assigned password, once something has read it.
    hashed: OnceLock<Vec<(&'static str, Node)>>,
    /// Columns marked changed whatever their value (`will_change`).
    forced: Vec<(&'static str, Bind)>,
    /// Values `clear_change` kept in memory without a pending write.
    accepted: Vec<(&'static str, Bind)>,
    target: Target<M>,
    skip_validation: bool,
    contexts: u64,
    no_touch: bool,
    /// `update_columns(.., touch: true)`: an `update_all` that also stamps `updated_at`.
    touch_rows: bool,
    /// The lock version this write expects the row to hold (`expect_lock_version`).
    expect_lock: Option<i64>,
    /// `keep_version`: a bulk write leaves the `#[lock_version]` column where it is.
    keep_lock: bool,
    /// Child links to rewrite when the owner's key changes (`cascade`).
    cascades: Vec<assoc::KeyCascade>,
    /// Write `#[column(readonly)]` columns too: Rails does this write with `update_all`.
    lift_readonly: bool,
    /// The condition of a `Scoped` that applies to all queries (`scoping(all_queries: true)`), added to the record's `WHERE`.
    /// Boxed: few writes have one, and every setter moves the changeset.
    scope: Option<Box<Node>>,
    /// The untyped values given with `assign`.
    inputs: input::Inputs,
    _target: PhantomData<fn() -> T>,
}

impl<M: Clone, T> Clone for Changes<M, T> {
    fn clone(&self) -> Self {
        Self {
            sets: self.sets.clone(),
            hashed: self.hashed.clone(),
            forced: self.forced.clone(),
            accepted: self.accepted.clone(),
            target: self.target.clone(),
            skip_validation: self.skip_validation,
            contexts: self.contexts,
            no_touch: self.no_touch,
            touch_rows: self.touch_rows,
            expect_lock: self.expect_lock,
            keep_lock: self.keep_lock,
            cascades: self.cascades.clone(),
            lift_readonly: self.lift_readonly,
            scope: self.scope.clone(),
            inputs: self.inputs.clone(),
            _target: PhantomData,
        }
    }
}

impl<M: Model, T> Changes<M, T> {
    fn with_target(target: Target<M>) -> Self {
        Self {
            sets: Vec::new(),
            hashed: OnceLock::new(),
            forced: Vec::new(),
            accepted: Vec::new(),
            skip_validation: false,
            contexts: 0,
            no_touch: false,
            touch_rows: false,
            expect_lock: None,
            keep_lock: false,
            cascades: Vec::new(),
            lift_readonly: false,
            scope: None,
            inputs: input::Inputs::default(),
            target,
            _target: PhantomData,
        }
    }

    /// Add the scope of a `Scoped` made with `scoping_all_queries` to this write's `WHERE` (Rails `scoping(all_queries: true)`
    /// reaches the record's own `UPDATE`).
    #[must_use]
    pub fn within<S, L>(mut self, scoped: &crate::query::Scoped<M, S, L>) -> Self
    where
        L: Clone,
    {
        self.scope = scoped.all_queries_condition().map(Box::new);
        self
    }

    /// Leave every `#[timestamp(updated)]` column alone, and the parents a
    /// `#[belongs_to(.., touch)]` would touch (Rails `save(touch: false)`).
    #[doc(hidden)]
    #[must_use]
    pub const fn __no_touch(mut self) -> Self {
        self.no_touch = true;
        self
    }

    /// Expect the row to hold this lock version, not the one the record was read with
    /// (Rails assigning `lock_version = n` before `save`): the write is `Error::Stale`
    /// unless the row holds `n`.
    #[doc(hidden)]
    #[must_use]
    pub const fn __expect_lock(mut self, version: i64) -> Self {
        self.expect_lock = Some(version);
        self
    }

    /// The lock column, the version the record holds and the one `expect_lock_version` assigned.
    fn assigned_lock(&self) -> Option<(&'static str, Bind, Bind)> {
        let (Some(version), Some(column), Target::Record(record)) =
            (self.expect_lock, M::LOCK_VERSION, &self.target)
        else {
            return None;
        };
        let held = record.__bind_at(crate::model::column_index(M::COLUMNS, column)?)?;
        // One the column cannot hold stays wide: no row has it.
        let wide = matches!(held, Bind::I64(_) | Bind::Null(LogicalType::BigInt));
        let now = i32::try_from(version)
            .ok()
            .filter(|_| !wide)
            .map_or(Bind::I64(version), Bind::I32);
        Some((column, held, now))
    }

    /// [`assigned_lock`](Self::assigned_lock) when the version differs from the held one, NULL
    /// counting as 0 (Rails `lock_version_changed?`).
    fn changed_lock(&self) -> Option<(&'static str, Bind, Bind)> {
        self.assigned_lock().filter(|(column, held, now)| {
            let same = match held {
                Bind::Null(_) => matches!(now, Bind::I32(0) | Bind::I64(0)),
                held => held == now,
            };
            !same && !self.accepted.iter().any(|(name, _)| name == column)
        })
    }

    /// What the write sets, with the digest of an assigned password: made here on the first read, so
    /// that a write nobody read a digest from can make it off the async workers.
    fn read(&self) -> &Vec<(&'static str, Node)> {
        if M::PASSWORDS.is_empty() || !crate::password::unsettled::<M, _>(&self.sets) {
            return &self.sets;
        }
        self.hashed.get_or_init(|| {
            let mut sets = self.sets.clone();
            crate::password::settle_here::<M, _>(&mut sets);
            sets
        })
    }

    /// The sets to change: a digest that was read stays the one the write stores.
    fn sets_mut(&mut self) -> &mut Vec<(&'static str, Node)> {
        if let Some(hashed) = self.hashed.take() {
            self.sets = hashed;
        }
        &mut self.sets
    }

    /// [`sets_mut`](Self::sets_mut), with the digests made when one of them is asked for.
    fn sets_with(&mut self, column: &str) -> &mut Vec<(&'static str, Node)> {
        if crate::password::is_digest::<M>(column) {
            self.read();
        }
        self.sets_mut()
    }

    /// The sets the write starts from.
    fn into_sets(
        sets: Vec<(&'static str, Node)>,
        hashed: OnceLock<Vec<(&'static str, Node)>>,
    ) -> Vec<(&'static str, Node)> {
        hashed.into_inner().unwrap_or(sets)
    }

    /// Record `column = node`; a later call for the same column replaces the earlier.
    fn put_node(mut self, column: &'static str, node: Node) -> Self {
        let sets = self.sets_mut();
        put_last(sets, column, node);
        crate::password::cleared::<M, _>(sets, column);
        self
    }

    /// Set a column by name to a bound value (`becomes_as_changes`, which knows the discriminator
    /// column only as a name).
    pub(crate) fn set_named(self, column: &'static str, bind: crate::types::Bind) -> Self {
        self.put_node(column, Node::Bind(bind))
    }

    /// Mark `column` as stored with `was` although the record in hand holds another value (a
    /// `becomes!` from a row whose discriminator is NULL, which the target cannot hold): the
    /// update writes the pending value and `attribute_change` reads `(was, pending)`.
    pub(crate) fn stored_as(mut self, column: &'static str, was: crate::types::Bind) -> Self {
        self.forced.retain(|(name, _)| *name != column);
        self.forced.push((column, was));
        self
    }

    /// Set the column to a bound value (`set_some`): the PATCH setter's single write
    /// path. A later call for the same column replaces the earlier one.
    #[doc(hidden)]
    #[must_use]
    pub fn __set_bind<C: Column<Model = M>>(self, bind: crate::types::Bind) -> Self {
        self.put_node(C::NAME, Node::Bind(bind))
    }

    /// Write the columns of an aggregate's decomposition (`composed_of` assignment).
    #[doc(hidden)]
    #[must_use]
    pub fn __parts(mut self, parts: Vec<crate::query::Part<M>>) -> Self {
        for part in parts {
            self = self.put_node(part.column, Node::Bind(part.bind));
        }
        self
    }

    /// The record with this changeset's values applied in memory, nothing written (Rails reading the
    /// object after `assign_attributes`, or the one `update` hands back when a validation fails).
    /// `None` for a changeset that is not over one record.
    #[must_use]
    pub fn unsaved(&self) -> Option<M> {
        let Target::Record(record) = &self.target else {
            return None;
        };
        let sets = self.read().iter().filter_map(|(name, node)| match node {
            Node::Bind(bind) => Some((*name, bind.clone())),
            _ => None,
        });
        Some(
            record.__with_binds(
                &self
                    .accepted
                    .iter()
                    .cloned()
                    .chain(sets)
                    .collect::<Vec<_>>(),
            ),
        )
    }

    /// The aggregate `V` as the record holds it once this changeset is written (Rails reading
    /// `customer.address` after assigning it).
    #[doc(hidden)]
    #[must_use]
    pub fn __composed<V: crate::query::Composed<M>>(&self) -> Option<V> {
        V::compose(&self.unsaved()?)
    }

    /// Set a column by an untyped value, cast as Rails casts what is assigned (see [`Build::assign`]).
    ///
    /// # Errors
    /// For a value the column's type refuses.
    pub fn assign<C>(self, _column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = M, Type: CastInput> + crate::col::Settable,
    {
        let input = input.into();
        let value = input::cast::<C>(input.clone())?;
        Ok(self.put_input(C::NAME, Some(input), value))
    }

    /// [`assign`](Self::assign) of an enum column that takes any value: one that names no variant is an
    /// `inclusion` error of the next validation (see [`Build::assign_validated`]).
    pub fn assign_validated<C>(self, column: C, input: impl Into<AttributeInput>) -> Result<Self>
    where
        C: Column<Model = M, Type: CastInput + EnumLabels> + crate::col::Settable,
    {
        let input = input.into();
        match input::cast::<C>(input.clone()) {
            Err(Error::UnstorableValue { .. }) => {
                let null = input::Cast::<C::Type>::NIL;
                let mut changes = self.put_input(C::NAME, Some(input), null);
                changes.sets_mut().push((
                    crate::validate::UNKNOWN,
                    Node::Bind(Bind::Text(C::NAME.to_owned())),
                ));
                Ok(changes)
            }
            _ => self.assign(column, input),
        }
    }

    /// Set a date or time by its parts (see [`Build::assign_parts`]).
    ///
    /// # Errors
    /// [`Error::MultiparameterAssignment`] for parts that make no value.
    pub fn assign_parts<C, K, V>(
        self,
        _column: C,
        pairs: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self>
    where
        C: Column<Model = M, Type: AssembledInput> + crate::col::Settable,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        Ok(match input::assembled::<C, K, V>(pairs)? {
            Some(value) => self.put_input(C::NAME, None, value),
            None => self,
        })
    }

    /// Set the columns of a value object by its parts (see [`Build::assign_composed_parts`]).
    ///
    /// # Errors
    /// [`Error::MultiparameterAssignment`] for parts that make no value object.
    pub fn assign_composed_parts<V, K, P>(
        self,
        pairs: impl IntoIterator<Item = (K, P)>,
    ) -> Result<Self>
    where
        V: ComposedParts<M>,
        K: AsRef<str>,
        P: AsRef<str>,
    {
        Ok(match input::composed_parts::<M, V, K, P>(pairs)? {
            Some(parts) => self.__parts(parts),
            None => self,
        })
    }

    fn put_input<C: SqlType>(
        mut self,
        column: &'static str,
        given: Option<AttributeInput>,
        value: input::Cast<C>,
    ) -> Self {
        let bind = value.bind();
        let text = given
            .as_ref()
            .and_then(|given| crate::validate::assigned(column, given, &bind));
        self.inputs.note(column, given, bind.clone(), value);
        let mut changes = self.put_node(column, Node::Bind(bind));
        if let Some(text) = text {
            (changes.sets_mut()).push((crate::validate::TEXTUAL, Node::Bind(text)));
        }
        changes
    }

    /// The value `column` holds once written, `None` for an expression.
    fn held(&self, column: &str) -> Option<Bind> {
        let set = self.sets.iter().rev().find(|(name, _)| *name == column);
        if let Some((_, node)) = set {
            return match node {
                Node::Bind(bind) => Some(bind.clone()),
                _ => None,
            };
        }
        let accepted = self.accepted.iter().rev().find(|(name, _)| *name == column);
        if let Some((_, bind)) = accepted {
            return Some(bind.clone());
        }
        let Target::Record(record) = &self.target else {
            return None;
        };
        let transient = || {
            let all = record.__transient_binds();
            all.into_iter().find(|(name, _)| *name == column)
        };
        crate::model::bind_of(record, column).or_else(|| transient().map(|(_, bind)| bind))
    }

    /// Rails `<attr>_before_type_cast`: the value [`assign`](Self::assign) was given for the column, else what the
    /// column holds, as the database stores it.
    #[must_use]
    pub fn before_type_cast<C: Column<Model = M>>(&self, _column: C) -> AttributeInput {
        self.held(C::NAME).map_or(AttributeInput::Nil, |now| {
            self.inputs.before_type_cast(C::NAME, &now)
        })
    }

    /// Rails `<attr>_came_from_user?`: the column was set, and not from parts.
    #[must_use]
    pub fn came_from_user<C: Column<Model = M>>(&self, _column: C) -> bool {
        let set = self.sets.iter().rev().find(|(name, _)| *name == C::NAME);
        set.is_some_and(|(_, node)| match node {
            Node::Bind(now) => !self.inputs.assembled(C::NAME, now),
            _ => true,
        })
    }

    /// Set a column of this model (Rails `post.title = ..` before `save`): a NOT NULL column
    /// takes a value or an expression that cannot be NULL, a nullable one also `Some(..)` and
    /// `None`. A polymorphic reference takes its target (`None` clears kind and key), a decimal
    /// column a [`DecimalInput`] cast as Rails' decimal attribute.
    /// A [`Key`] that [`writes`](crate::write::dirty::Key::writes) changes that key of the
    /// document, in the changeset of one record.
    /// The key, the lock version and a readonly column cannot be set.
    #[must_use]
    pub fn set<K: ChangeKey<M, V, W, T>, V, W>(self, key: K, value: V) -> Self {
        key.__change(value, self)
    }
}

/// What `Changes::set` takes: a settable column and a value, a `belongs_to` and the record it points at,
/// a `#[polymorphic]` reference and its target, or a decimal column and a [`DecimalInput`]. `W` is an
/// inferred witness; its shapes differ per impl, which keeps the impls apart.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`.set` takes a settable column of `{M}` and a value for it",
    label = "not a settable column of `{M}`, or not a value of its type",
    note = "the key and the lock version have no setter, nor has a `#[column(readonly)]` column"
)]
pub trait ChangeKey<M: Model, V, W, T> {
    #[doc(hidden)]
    fn __change(self, value: V, changes: Changes<M, T>) -> Changes<M, T>;
}

#[diagnostic::do_not_recommend]
impl<M, D, V, X> ChangeKey<M, X, dirty::Writes, OneRow> for dirty::Key<M, D, V, dirty::Writes>
where
    M: Model,
    D: Default,
    X: Into<V>,
{
    fn __change(self, value: X, changes: Changes<M, OneRow>) -> Changes<M, OneRow> {
        let bind = self.written(changes.held(self.column_name()).as_ref(), value.into());
        changes.put_node(self.column_name(), Node::Bind(bind))
    }
}

impl<C: Column + crate::col::Settable, V, W, O, I, T> ChangeKey<C::Model, V, (W, O, I), T> for C
where
    V: crate::upsert::SetValue<C, C::Type, C::Null, (W, O)>,
    O: crate::scope::Within<C::Model, I>,
{
    fn __change(self, value: V, changes: Changes<C::Model, T>) -> Changes<C::Model, T> {
        changes.put_node(C::NAME, value.set_node())
    }
}

/// Rails `post.author = author`: the foreign key of the record it points at.
impl<'t, R, T> ChangeKey<R::Source, &'t R::Target, (), T> for R
where
    R: crate::load::Relation + for<'a> assoc::Assoc<Proxy<'a> = BelongsToOf<'a, R>>,
    R::Target: Keyed,
{
    fn __change(
        self,
        target: &'t R::Target,
        changes: Changes<R::Source, T>,
    ) -> Changes<R::Source, T> {
        let sets = assoc::linked_sets::<R>(&assoc::one_hop::<R>(), target);
        sets.into_iter().fold(changes, |changes, (column, key)| {
            changes.put_node(column, Node::Bind(key))
        })
    }
}

impl<P: Morph, V: crate::expr::MorphAssign<P::Key, W>, W, T> ChangeKey<P::Model, V, [W; 1], T>
    for P
{
    fn __change(self, value: V, changes: Changes<P::Model, T>) -> Changes<P::Model, T> {
        // Kind and key together; `None` clears both.
        let (kind, ids) = match value.into_morph() {
            Some(key) => {
                let (stored, id) = P::__parts(key);
                (Bind::Text(stored.to_string()), morph_id_columns::<P>(id))
            }
            None => (
                Bind::Null(LogicalType::Text),
                P::ID_COLUMNS
                    .iter()
                    .map(|c| (*c, Bind::Null(P::NULL_ID)))
                    .collect(),
            ),
        };
        let changes = changes.put_node(P::TYPE_COLUMN, Node::Bind(kind));
        ids.into_iter().fold(changes, |changes, (column, part)| {
            changes.put_node(column, Node::Bind(part))
        })
    }
}

impl<C: Column<Type = crate::types::Decimal> + crate::col::Settable, T>
    ChangeKey<C::Model, DecimalInput, DecimalInput, T> for C
{
    fn __change(self, value: DecimalInput, to: Changes<C::Model, T>) -> Changes<C::Model, T> {
        let cast = C::Model::__cast_decimal(C::NAME, value.clone());
        let floats = value.floats(&cast);
        let text = value.textual(C::NAME, &cast);
        let mut to = to.put_node(C::NAME, Node::Bind(cast.clone()));
        if let Some(text) = text {
            to.sets_mut()
                .push((crate::validate::TEXTUAL, Node::Bind(text)));
        }
        if floats {
            to.sets_mut()
                .push((crate::validate::FLOATED, Node::Bind(cast)));
        }
        to
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed + Writable> Changes<M, OneRow> {
    /// The stored record this changeset is for.
    pub(crate) const fn __record(&self) -> Option<&M> {
        match &self.target {
            Target::Record(record) => Some(record),
            Target::Query(_) => None,
        }
    }

    /// The same changes over the row as it is stored now.
    pub(crate) fn __rebase(&mut self, now: M) {
        self.target = Target::Record(now);
    }

    /// The columns this changeset gives a value, not an expression.
    pub(crate) fn __set_binds(&self) -> impl Iterator<Item = (&'static str, Bind)> + '_ {
        self.sets.iter().filter_map(|(name, node)| match node {
            Node::Bind(bind) => Some((*name, bind.clone())),
            _ => None,
        })
    }

    /// `touch` of the record this changeset is for (Rails `record.touch` while `record.changed?`): the
    /// stamps are written, the pending changes are not, and the changeset still holds them. A `belongs_to(.., touch)`
    /// whose key is among them touches the parent the record has and the one it is to have.
    pub async fn touch_saved<E>(&self, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<M::Write>,
    {
        let record = self.__record().ok_or(Error::Unsupported {
            feature: "touch of a changeset over many rows",
            dialect: db.dialect(),
        })?;
        let stored = touch_record_moving(record, Vec::new(), None, self.unsaved(), db).await?;
        Ok(touched(record, stored).on(db))
    }

    /// A changeset over `record` holding what a rolled-back write changed (`Saved::rolled_back`).
    pub(crate) fn pending(record: M, changes: &[AttributeChange<M>]) -> Self {
        let mut pending = Self::for_record(record);
        for change in changes {
            let name = change.column().name();
            let managed = M::UPDATED_AT.contains(&name) || M::LOCK_VERSION == Some(name);
            if let (false, Some(now)) = (managed, change.now_bind()) {
                pending.sets.push((name, Node::Bind(now.clone())));
            }
        }
        pending
    }

    /// A changeset over `record` with the values of a [`Tracked`](tracked::Tracked) one.
    pub(crate) fn of_tracked(
        record: M,
        sets: Vec<(&'static str, Bind)>,
        forced: Vec<(&'static str, Bind)>,
    ) -> Self {
        let mut changes = Self::for_record(record);
        changes.sets = (sets.into_iter())
            .map(|(name, bind)| (name, Node::Bind(bind)))
            .collect();
        changes.forced = forced;
        changes
    }

    /// The write of a graph: it checked the children it attached with those that are stored.
    pub(crate) const fn attached(mut self) -> Self {
        self.contexts |= crate::model::ATTACHED_BIT;
        self
    }

    pub(crate) fn for_record(record: M) -> Self {
        Self::with_target(Target::Record(record))
    }

    /// Write without running the model's `#[validate]` rules (Rails `save(validate: false)`).
    pub const fn skip_validation(mut self) -> Self {
        self.skip_validation = true;
        self
    }

    /// Whether the write passes the model's `#[validate]` rules, without writing
    /// (Rails `valid?`).
    pub fn validate(&self) -> Result<(), crate::error::ValidationErrors> {
        let Target::Record(record) = &self.target else {
            return Ok(());
        };
        let mut sets = self.read().clone();
        rules_phase::<M>(
            &mut Draft::updating(record, &mut sets)
                .in_contexts(self.contexts)
                .in_full(),
        )
    }

    /// [`validate`](Self::validate) without the chain's validation callbacks (a graph's check).
    pub(crate) fn validate_rules(&self) -> Result<(), crate::error::ValidationErrors> {
        let Target::Record(record) = &self.target else {
            return Ok(());
        };
        let mut sets = self.read().clone();
        match check_rules::<M>(
            &Draft::updating(record, &mut sets)
                .in_contexts(self.contexts)
                .in_full(),
        ) {
            Err(Error::Validation(errors)) => Err(errors),
            Err(Error::StrictValidation { errors, .. } | Error::StrictCustom { errors, .. }) => {
                Err(*errors)
            }
            _ => Ok(()),
        }
    }

    /// Like [`validate`](Self::validate), with the `uniqueness` rules run on `db`.
    ///
    /// # Errors
    /// `Error::Validation` with the rules that failed; any other error is the query's.
    pub async fn validate_with<E: Executor>(&self, db: &E) -> Result<()> {
        let Target::Record(record) = &self.target else {
            return Ok(());
        };
        let mut sets = self.read().clone();
        let draft = Draft::updating(record, &mut sets).in_contexts(self.contexts);
        let kind = Kind::of::<M>();
        steps::validation(kind, draft.__core, Some(record), Erased::new(db)).await
    }

    /// Check the rules of this context as well (Rails `save(context:)`): the first call
    /// replaces the write's own context, later ones add to it.
    #[doc(hidden)]
    #[must_use]
    pub const fn __context(mut self, mask: u64) -> Self {
        self.contexts |= mask;
        self
    }

    /// Write the columns whose value differs and return the stored row. When nothing
    /// differs no statement is sent. `Error::NotFound` when the row is gone. On a model
    /// with a `#[lock_version]` the statement also checks the version the record was
    /// read with and bumps it; a record that was written in between is `Error::Stale`.
    // Validation: changed-column rules, `unique` and model-level validators run first
    // (`update_in`), so a failing changeset sends no statement.
    pub async fn update<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        // Not boxed: `update_flow` boxes its transaction and hook arms, so a plain update's state
        // machine is ~4.5 KB, under clippy's `large_futures` (the saas starter's own `cargo clippy`
        // runs it).
        self.update_flow(db, false).await.map(|(record, _)| record)
    }

    /// [`cascade`](Self::cascade) and [`update`](Self::update), then the new key in the
    /// `children` in memory that hold the old one.
    pub async fn update_cascading<'c, R, I, E>(self, relation: R, children: I, db: &E) -> Result<M>
    where
        R: crate::load::Relation<Source = M> + assoc::Owns,
        R::Target: Writable + 'c,
        I: IntoIterator<Item = &'c mut R::Target> + Send,
        E: Executor + Suits<M::Write>,
    {
        let Target::Record(before) = &self.target else {
            return Err(Error::not_found(M::NAME));
        };
        let old = assoc::link_keys::<R>(before);
        let saved = self.cascade(relation).update_flow(db, false).await?.0;
        assoc::carry_keys::<R>(&old, &assoc::link_keys::<R>(&saved), children);
        Ok(saved)
    }

    /// Rails `update_columns` / `update_column`: one `UPDATE` of exactly the assigned columns, in
    /// table order, even when a value did not change. No validation, no callbacks, no
    /// `updated_at`, no lock-version bump and no parent touches or counter moves; the row as
    /// stored comes back. `Error::NotFound` when the row is gone.
    pub async fn update_columns<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        self.write_columns_only(None, db).await
    }

    /// [`update_columns`](Self::update_columns) that also writes timestamps (Rails
    /// `update_columns(title: "x", touch: true)`): `updated_at`, and the columns `stamps` names. A
    /// column that is set here keeps the value it was given.
    pub async fn update_columns_touching<E>(self, stamps: Stamps<M>, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        self.write_columns_only(Some(stamps), db).await
    }

    async fn write_columns_only<E>(self, stamps: Option<Stamps<M>>, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            sets,
            hashed,
            target,
            ..
        } = self;
        let Target::Record(record) = target else {
            return Err(Error::not_found(M::NAME));
        };
        if db.__suppressed(M::TABLE) {
            return Err(Error::Suppressed { model: M::NAME });
        }
        let sets = Self::into_sets(sets, hashed);
        let sets = crate::password::settled::<M, _>(sets).await?;
        let mut sets: Vec<(&'static str, Node)> = sets
            .into_iter()
            .filter(|(name, _)| !name.starts_with('~'))
            .map(|(name, node)| match node {
                Node::Bind(bind) if M::NORMALIZES => (name, Node::Bind(M::__normalize(name, bind))),
                other => (name, other),
            })
            .collect();
        crate::facts::facts::<M>().writable(sets.iter().map(|(name, _)| *name))?;
        crate::ast::narrow(&mut sets, M::COLUMNS);
        if let Some(Stamps { time, columns, .. }) = stamps {
            let now = time.unwrap_or_else(|| db.now());
            for column in M::UPDATED_AT.iter().copied().chain(columns) {
                if !sets.iter().any(|(name, _)| *name == column) {
                    let bind = stamp_bind(crate::facts::facts::<M>(), column, now);
                    sets.push((column, Node::Bind(bind)));
                }
            }
        }
        if sets.is_empty() {
            return Ok(record);
        }
        sets.sort_by_key(|(name, _)| {
            crate::model::column_index(M::COLUMNS, name).unwrap_or(usize::MAX)
        });
        let ast = UpdateAst {
            table: M::TABLE,
            sets,
            filter: Some(record_filter(&record)),
            returning: if M::SELECT_STAR {
                vec!["*"]
            } else {
                column_names(crate::facts::facts::<M>())
            },
        };
        let mut statement = crate::render::update(&ast, db.dialect())?
            .labelled(M::NAME, crate::ast::StatementKind::Update);
        statement.single = true;
        let rows = db.__fetch(statement).await?;
        if rows.is_empty() {
            return Err(crate::model::record_gone(&record));
        }
        let stored = decode_returned::<M>(rows)?;
        let was = Row::id(&record);
        watch::note(
            &stored,
            was.as_ref(),
            &ast.sets.iter().map(|(name, _)| *name),
        );
        Ok(stored)
    }

    /// Like [`update`](Self::update), and the result also says what the write changed
    /// (Rails `saved_changes`, `saved_change_to_attribute`, `attribute_before_last_save`).
    pub async fn update_saved<E>(self, db: &E) -> Result<Saved<M>>
    where
        E: Executor + Suits<M::Write>,
    {
        let (record, changes) = self.update_flow(db, true).await?;
        Ok(Saved::new(record, changes, Wrote::Updated).on(db))
    }

    /// The digest of a password set here is made now instead of at the write (it takes tens of
    /// milliseconds, on another thread), and a `password_challenge` is checked. A write hashes before
    /// it takes a connection; call this before a transaction of your own, which holds one.
    /// Nothing else changes.
    ///
    /// # Errors
    /// [`Error::PasswordQueueFull`] when too many callers wait to hash a password already.
    pub async fn hash_passwords(self) -> Result<Self> {
        self.settled().await
    }

    /// [`hash_passwords`](Self::hash_passwords), which every write runs.
    pub(crate) async fn settled(mut self) -> Result<Self> {
        if let Target::Record(record) = &self.target {
            let sets = Self::into_sets(
                std::mem::take(&mut self.sets),
                std::mem::take(&mut self.hashed),
            );
            self.sets = crate::password::settled_change::<M, _>(record, sets).await?;
        }
        Ok(self)
    }

    /// The update inside its transaction or savepoint. `track` builds the saved changes; `update`
    /// drops them, so it leaves them unbuilt (they cost a copy of every changed value).
    async fn update_flow<E>(self, db: &E, track: bool) -> Result<(M, Vec<AttributeChange<M>>)>
    where
        E: Executor + Suits<M::Write>,
    {
        let (record, plan) = self.planned(track)?;
        let (row, changes) = update_boxed(Edit::of(record), plan, Erased::new(db)).await?;
        Ok((row.taken()?, row::typed(changes)))
    }

    /// The record, and what to write to it.
    fn planned(self, track: bool) -> Result<(M, Plan)> {
        let lock_changed = self.changed_lock().is_some();
        let Target::Record(record) = self.target else {
            return Err(Error::not_found(M::NAME));
        };
        let plan = Plan {
            sets: Self::into_sets(self.sets, self.hashed),
            skip_validation: self.skip_validation,
            contexts: self.contexts,
            no_touch: self.no_touch,
            forced: self.forced,
            expect_lock: self.expect_lock,
            lock_changed,
            cascades: self.cascades,
            lift_readonly: self.lift_readonly,
            scope: self.scope.map(|scope| *scope),
            track,
        };
        Ok((record, plan))
    }

    /// Write from inside a callback hook (`Callbacks::after_write`): the hook's executor is the
    /// transaction the write itself runs in, which a generic hook cannot prove to the type
    /// checker (`Suits<M::Write>`), so this skips that bound. The write is boxed because a hook
    /// that updates its own model comes back to itself. Rails: `update_attribute` in `after_save`.
    pub async fn update_in_hook<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Sync,
    {
        let write: UpdateFuture<'_, M> = Box::pin(self.update_in(db, false));
        write.await.map(|(record, _)| record)
    }

    /// The columns this changeset would change (Rails `changed`): those set to a value that
    /// differs from the stored one, or to an expression.
    #[must_use]
    pub fn changed(&self) -> Vec<ColumnRef<M>> {
        self.changes().iter().map(AttributeChange::column).collect()
    }

    /// Whether the changeset would change anything (Rails `has_changes_to_save?`, alias `changed?`;
    /// the name `changed` is the column list, as in Rails).
    #[must_use]
    pub fn has_changes_to_save(&self) -> bool {
        !self.changes().is_empty()
    }

    /// Every change, with the stored value and the one to write (Rails `changes`).
    #[must_use]
    pub fn changes(&self) -> Vec<AttributeChange<M>> {
        let Target::Record(record) = &self.target else {
            return Vec::new();
        };
        let stored = record.__binds();
        let mut changes = dirty::diff::<M>(
            &stored,
            self.read().iter().map(|(name, node)| {
                (
                    *name,
                    match node {
                        // Rails `normalizes` runs on assignment: an assignment that normalizes to
                        // the stored value is not a change.
                        Node::Bind(bind) => Some(M::__normalize(name, bind.clone())),
                        _ => None,
                    },
                )
            }),
        );
        for (name, was) in &self.forced {
            if !changes.iter().any(|c| c.column().name() == *name) {
                // A forced column with a different value pending was stored as `was`.
                let now = self
                    .read()
                    .iter()
                    .find(|(set, _)| set == name)
                    .and_then(|(_, node)| match node {
                        Node::Bind(bind) => Some(M::__normalize(name, bind.clone())),
                        _ => None,
                    })
                    .unwrap_or_else(|| was.clone());
                changes.push(AttributeChange::new(name, was.clone(), Some(now)));
            }
        }
        if let Some((column, was, now)) = self.changed_lock() {
            changes.push(AttributeChange::new(column, was, Some(now)));
        }
        changes
    }

    /// Whether the changeset changes the column (Rails `will_save_change_to_attribute?`).
    #[must_use]
    pub fn will_save_change_to<C: Column<Model = M>>(&self, column: C) -> bool {
        self.changes().iter().any(|c| c.column().is(column))
    }

    /// The stored value and the one to write, for a column the changeset changes (Rails
    /// `attribute_change_to_be_saved`); `None` when it does not change it.
    #[must_use]
    pub fn attribute_change<C: Column<Model = M>>(&self, _column: C) -> dirty::Change<C::Type> {
        dirty::change_to::<M, C>(&self.changes())
    }

    /// Whether the changeset changes the key of a document column (Rails `color_changed?` of a store
    /// accessor): the column changes and the key reads a different value in the new document.
    #[must_use]
    pub fn will_save_change_to_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> bool {
        self.attribute_change_key(key).is_some()
    }

    /// The key's value before and after (Rails `color_change`); `None` when the key does not change.
    #[must_use]
    pub fn attribute_change_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<(V, V)> {
        key.of_changes(&self.changes())
    }

    /// The key's value in the stored document (Rails `color_was`); `None` when the changeset does not
    /// change the column (Rails returns `nil` there too).
    #[must_use]
    pub fn attribute_was_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<V> {
        key.was_of_changes(&self.changes())
    }

    /// The value the record holds now, before this changeset (Rails `attribute_was`,
    /// `attribute_in_database`); `None` for NULL.
    #[must_use]
    pub fn attribute_was<C: Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        match &self.target {
            Target::Record(record) => dirty::attribute::<M, C>(record, column),
            Target::Query(_) => None,
        }
    }

    /// The value the column holds once the changeset is written (Rails reading the
    /// attribute after assigning it): the one set, normalized as the write does, else the stored
    /// one. `None` for NULL or an expression.
    #[must_use]
    pub fn attribute<C: Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        if let Some((_, _, version)) = self.assigned_lock().filter(|(name, ..)| *name == C::NAME) {
            return <C::Type as SqlType>::from_bind(&version);
        }
        let sets = if crate::password::is_digest::<M>(C::NAME) {
            self.read()
        } else {
            &self.sets
        };
        match sets.iter().find(|(name, _)| *name == C::NAME) {
            Some((_, Node::Bind(bind))) => {
                let given = self.inputs.value(C::NAME, bind);
                given.or_else(|| assigned::<M, C>(bind))
            }
            Some(_) => None,
            None => match self.accepted.iter().find(|(name, _)| *name == C::NAME) {
                Some((_, bind)) => assigned::<M, C>(bind),
                None => self.attribute_was(column),
            },
        }
    }

    /// Mark the column changed although its value is the stored one (Rails
    /// `attribute_will_change!`): it is in [`changes`](Self::changes) with the same value
    /// before and after, and the update writes it. Assigning a value afterwards changes it as usual.
    #[must_use]
    pub fn will_change<C: Column<Model = M>>(mut self, column: C) -> Self {
        if let Some(stored) = self.attribute_was_bind(column) {
            let sets = self.sets_with(C::NAME);
            if !sets.iter().any(|(name, _)| *name == C::NAME) {
                sets.push((C::NAME, Node::Bind(stored.clone())));
            }
            if !self.forced.iter().any(|(name, _)| *name == C::NAME) {
                self.forced.push((C::NAME, stored));
            }
        }
        self
    }

    /// Keep the value this changeset holds for the column as the one in memory and drop the
    /// pending write (Rails `clear_attribute_change`): the column is no longer in
    /// [`changes`](Self::changes) and [`attribute`](Self::attribute) still reads the value.
    #[must_use]
    pub fn clear_change<C: Column<Model = M>>(mut self, _column: C) -> Self {
        self.forced.retain(|(name, _)| *name != C::NAME);
        let sets = self.sets_with(C::NAME);
        if let Some(at) = sets.iter().position(|(name, _)| *name == C::NAME)
            && let (_, Node::Bind(bind)) = sets.remove(at)
        {
            self.accepted.retain(|(name, _)| *name != C::NAME);
            self.accepted.push((C::NAME, bind));
        }
        if let Some((lock, _, version)) = self.assigned_lock().filter(|(n, ..)| *n == C::NAME) {
            self.accepted.push((lock, version));
        }
        self
    }

    /// Keep every value this changeset holds as the one in memory and drop all pending writes
    /// (Rails `clear_changes_information`): [`changes`](Self::changes) is empty, [`attribute`](Self::attribute)
    /// still reads what was assigned, and an update writes nothing.
    #[must_use]
    pub fn clear_changes(mut self) -> Self {
        self.forced.clear();
        self.read();
        for (name, node) in std::mem::take(self.sets_mut()) {
            if let Node::Bind(bind) = node {
                self.accepted.retain(|(n, _)| *n != name);
                self.accepted.push((name, bind));
            }
        }
        if let Some((lock, _, version)) = self.assigned_lock() {
            self.accepted.push((lock, version));
        }
        self
    }

    fn attribute_was_bind<C: Column<Model = M>>(&self, _column: C) -> Option<Bind> {
        let Target::Record(record) = &self.target else {
            return None;
        };
        if C::NAME.starts_with('~') {
            // A `#[transient]` attribute is nil in a loaded record (Rails `attribute :x`).
            let held = record.__transient_held(C::NAME);
            return Some(held.unwrap_or(Bind::Null(<C::Type as SqlType>::LOGICAL)));
        }
        let at = M::COLUMNS.iter().position(|c| c.name == C::NAME)?;
        record.__bind_at(at)
    }

    /// Drop the pending change of a column (Rails `restore_attribute!`).
    #[must_use]
    pub fn restore<C: Column<Model = M>>(mut self, _column: C) -> Self {
        let digest = crate::password::is_digest::<M>(C::NAME);
        self.sets_mut().retain(|(name, _)| {
            // The password goes with its digest, or the write would make that again.
            let password = digest && name.strip_prefix('~') == C::NAME.strip_suffix("_digest");
            *name != C::NAME && !password
        });
        self.forced.retain(|(name, _)| *name != C::NAME);
        self.accepted.retain(|(name, _)| *name != C::NAME);
        if M::LOCK_VERSION == Some(C::NAME) {
            self.expect_lock = None;
        }
        self
    }

    /// Assign the record's key (Rails `person.id = 42`): the statement is `UPDATE .. SET
    /// key = <new> WHERE key = <stored>`. A composite key takes the tuple. `attribute_was`
    /// still answers the stored key and `attribute` the assigned one.
    #[must_use]
    pub fn rekey(mut self, key: impl Into<M::Key>) -> Self {
        let key: M::Key = key.into();
        let binds = match key.to_bind() {
            Bind::Row(items) => items,
            one => vec![one],
        };
        for (column, bind) in M::KEY_COLUMNS.iter().zip(binds) {
            let sets = self.sets_mut();
            sets.retain(|(name, _)| name != column);
            sets.push((column, Node::Bind(bind)));
        }
        self
    }

    /// Carry the owner's key change into the rows of a `has_one` / `has_many`: after the
    /// owner's `UPDATE`, in the same transaction, `UPDATE child SET fk = <new key> WHERE
    /// fk = <old key>` (Rails autosaves the loaded `has_one` child with the key it now
    /// reads, `test_should_set_composite_foreign_key_on_association_when_key_changes_on_associated_record`).
    /// Nothing runs unless a column of the relation's link changed, and nothing when the old key
    /// is NULL (it would match every orphan). A polymorphic link also matches the type column and a
    /// scoped link its scope. A `belongs_to` or a `through` relation does not compile (only a direct `has_one` / `has_many` is `Owns`).
    #[must_use]
    pub fn cascade<R: crate::load::Relation<Source = M> + assoc::Owns>(
        mut self,
        _relation: R,
    ) -> Self {
        self.cascades.push(assoc::KeyCascade::of::<R>());
        self
    }

    /// Whether the changeset changes the relation's link (Rails `parent_changed?` of a
    /// `belongs_to`): its foreign-key columns, and a polymorphic one's type column.
    #[must_use]
    pub fn association_changed<R: crate::load::Relation<Source = M>>(&self, _relation: R) -> bool {
        let columns = assoc::link_columns::<R>();
        self.changes()
            .iter()
            .any(|c| columns.contains(&c.column().name()))
    }

    /// [`association_changed`](Self::association_changed) as Rails' method call: a deprecated
    /// association reports `tire_changed?` to `db`.
    pub fn association_changed_on<R, E>(&self, relation: R, db: &E) -> Result<bool>
    where
        R: crate::load::Relation<Source = M>,
        E: Executor,
    {
        db.__report(&crate::load::uses_of_type::<R>(
            crate::ast::UseContext::Method(crate::ast::MethodKind::Changed),
        ))?;
        Ok(self.association_changed(relation))
    }

    /// Whether the changeset changes the polymorphic reference `field` (Rails
    /// `author_changed?` of a `belongs_to :author, polymorphic: true`): its key columns or its
    /// kind column. Moving to another model with the same key still changes the kind.
    #[must_use]
    pub fn morph_changed<P: crate::model::Morph<Model = M>>(&self, _field: P) -> bool {
        self.changes().iter().any(|c| {
            let name = c.column().name();
            name == P::TYPE_COLUMN || P::ID_COLUMNS.contains(&name)
        })
    }

    /// Drop every pending change (Rails `restore_attributes`).
    #[must_use]
    pub fn restore_all(mut self) -> Self {
        self.sets_mut().clear();
        self.forced.clear();
        self.accepted.clear();
        self.expect_lock = None;
        self
    }

    async fn update_in<E: Executor>(
        self,
        db: &E,
        track: bool,
    ) -> Result<(M, Vec<AttributeChange<M>>)> {
        self.update_in_with(db, callbacks::NoKids, track).await
    }

    /// [`update_in`](Self::update_in), handing `kids` control at each `autosave(relation)` marker.
    async fn update_in_with<E: Executor, K: callbacks::Interleaved>(
        self,
        db: &E,
        kids: K,
        track: bool,
    ) -> Result<(M, Vec<AttributeChange<M>>)> {
        let (record, plan) = self.planned(track)?;
        let mut row = Updating::with(record, kids);
        let changes = update_row(&mut row, plan, Erased::new(db)).await?;
        Ok((row.taken()?, row::typed(changes)))
    }
}

/// What an update writes to its record, and how.
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
struct Plan {
    sets: Sets,
    skip_validation: bool,
    contexts: u64,
    no_touch: bool,
    forced: Values,
    expect_lock: Option<i64>,
    /// The assigned version is not the one the record holds.
    lock_changed: bool,
    cascades: Vec<assoc::KeyCascade>,
    lift_readonly: bool,
    scope: Option<Node>,
    /// Whether to build the saved changes.
    track: bool,
}

impl Plan {
    /// An update of `sets` with every rule and hook of the model.
    #[cfg(feature = "console")]
    const fn of(sets: Sets) -> Self {
        Self {
            sets,
            skip_validation: false,
            contexts: 0,
            no_touch: false,
            forced: Vec::new(),
            expect_lock: None,
            lock_changed: false,
            cascades: Vec::new(),
            lift_readonly: false,
            scope: None,
            track: false,
        }
    }
}

/// A saved change: the column, its value before, and its value after.
type Changed = (&'static str, Bind, Option<Bind>);

/// An update inside its transaction or savepoint, without its model.
fn update_boxed(
    row: Edit,
    plan: Plan,
    db: Erased<'_>,
) -> steps::DynFuture<'_, (Edit, Vec<Changed>)> {
    let kind = row.record().kind();
    let flow = update_flow(row, plan, db);
    if !kind.hooked {
        return flow;
    }
    Box::pin(async move {
        let watch = watch::Watch::new(kind.facts.type_id);
        let (mut row, changes) = watch.over(flow).await?;
        let written = watch.written(row.stored());
        row.refresh(&written);
        Ok((row, changes))
    })
}

/// [`update_boxed`] without what callbacks write to the row.
fn update_flow(
    mut row: Edit,
    mut plan: Plan,
    db: Erased<'_>,
) -> steps::DynFuture<'_, (Edit, Vec<Changed>)> {
    Box::pin(async move {
        let kind = row.record().kind();
        // Before the transaction, so that no connection waits for the hashing.
        if let Some(hash) = kind.hash_change {
            plan.sets = hash(row.record(), plan.sets).await?;
        }
        let pool = if kind.multi {
            pool_for(kind.facts.name, &db)?
        } else {
            None
        };
        if let Some(pool) = pool {
            // Nothing after the statement can fail it or wait for a commit.
            let bare = if plan.cascades.is_empty() {
                probe::bare(kind, &db, Op::Update)
            } else {
                None
            };
            if let Some(bare) = bare {
                if bare.carried {
                    return update_carried(row, plan, bare.pool).await;
                }
                let changes = update_plain(&mut row, plan, Erased::new(bare.pool)).await?;
                return Ok((row, changes));
            }
            let mut body = (row, Some(plan), Vec::new());
            in_transaction(pool, &mut body).await?;
            probe::probed(kind, Op::Update);
            return Ok((body.0, body.2));
        }
        if let Some(savepoint) = own_savepoint(kind, &db).await? {
            let outcome = update_plain(&mut row, plan, Erased::new(&savepoint)).await;
            let changes = settled(savepoint, outcome).await?;
            return Ok((row, changes));
        }
        if let Some(pool) = probe::listened(kind, &db) {
            return update_carried(row, plan, pool).await;
        }
        let changes = update_plain(&mut row, plan, db).await?;
        Ok((row, changes))
    })
}

/// [`update_plain`] on a pool, for a row something waits to see committed.
async fn update_carried(
    mut row: Edit,
    plan: Plan,
    pool: &crate::exec::Db,
) -> Result<(Edit, Vec<Changed>)> {
    let db = pool.clone();
    crate::exec::carry::write(pool, async move {
        let changes = update_plain(&mut row, plan, Erased::new(&db)).await?;
        Ok((row, changes))
    })
    .await
}

/// The `UPDATE` of one record with every step around it. One body for every model, boxed here.
fn update_row<'a>(
    row: &'a mut dyn Update,
    plan: Plan,
    db: Erased<'a>,
) -> steps::DynFuture<'a, Vec<Changed>> {
    let kind = row.record().kind();
    if !kind.hooked {
        return Box::pin(update_steps(row, plan, db));
    }
    Box::pin(async move {
        let watch = watch::Watch::new(kind.facts.type_id);
        let changes = watch.over(update_steps(&mut *row, plan, db)).await?;
        let written = watch.written(row.stored());
        row.refresh(&written);
        Ok(changes)
    })
}

/// [`update_row`] for a caller that keeps what its callbacks write ([`update_boxed`]).
fn update_plain<'a>(
    row: &'a mut dyn Update,
    plan: Plan,
    db: Erased<'a>,
) -> steps::DynFuture<'a, Vec<Changed>> {
    Box::pin(update_steps(row, plan, db))
}

#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
async fn update_steps(row: &mut dyn Update, plan: Plan, db: Erased<'_>) -> Result<Vec<Changed>> {
    let Plan {
        mut sets,
        skip_validation,
        contexts,
        no_touch,
        forced,
        expect_lock,
        lock_changed,
        cascades,
        lift_readonly,
        scope,
        track,
    } = plan;
    let kind = row.record().kind();
    let model = kind.facts;
    if db.__suppressed(model.table) {
        return Err(Error::Suppressed { model: model.name });
    }
    // Rails refuses the assignment, whatever the value and before any callback runs.
    let refuses = model.readonly && !lift_readonly;
    if refuses {
        model.writable(sets.iter().map(|(name, _)| *name))?;
    }
    // A version the column cannot hold is one the row cannot have: stale.
    if let (Some(version), Some(lock)) = (expect_lock, model.lock_version)
        && i32::try_from(version).is_err()
        && !model
            .columns
            .iter()
            .any(|c| c.name == lock && c.logical == LogicalType::BigInt)
    {
        return Err(stale(row.record(), "update"));
    }
    if let Some(hash) = kind.hash_change {
        sets = hash(row.record(), sets).await?;
    }
    if let Some(normalize) = kind.normalize {
        for (name, node) in &mut sets {
            if let Node::Bind(bind) = node {
                *bind = normalize(name, bind.clone());
            }
        }
    }
    if kind.hooked {
        row.before(&mut sets, db).await?;
    }
    if !skip_validation && (kind.validates || has_unknown_label(&sets)) {
        // Rails validates the whole record on every save: the stored values and what this write
        // sets, `on: :update` rules over untouched columns included.
        let record = row.record();
        let core = DraftCore::new(DraftSlot::Update(&mut sets), Some(record), model);
        steps::validation(kind, core.in_contexts(contexts).in_full(), Some(record), db).await?;
    }
    let transient = transient_values(sets.iter().filter_map(|(name, node)| match node {
        Node::Bind(bind) => Some((*name, bind)),
        _ => None,
    }));
    if !transient.is_empty() {
        sets.retain(|(name, _)| !name.starts_with('~'));
        row.keep(&transient);
    }
    if kind.hooked && row.begin(&mut sets)? {
        return Ok(Vec::new());
    }
    if refuses && kind.hooked {
        model.writable(sets.iter().map(|(name, _)| *name))?;
    }
    // The whole row is cloned only when the saved changes are wanted (the "was" side of the
    // diff); otherwise each assigned column reads its one stored bind.
    let current = track.then(|| every_bind(row.record()));
    let record = row.record();
    let held = |at: usize| match &current {
        Some(binds) => binds.get(at).cloned(),
        None => record.bound(at),
    };
    let mut sets = differing_sets(model, sets, &forced, &held);
    // An assigned lock version is a change of its own: the write is sent, and finds the row or not.
    if sets.is_empty() && !lock_changed {
        // Nothing differs: no statement, but the write still happened as far as
        // the hooks are concerned (Rails runs the save callbacks too).
        if kind.hooked {
            row.settle(db).await?;
        } else if listens(&db) {
            defer_written(record, Op::Update, None, &db)?;
        }
        return Ok(Vec::new());
    }
    if !no_touch && model.record_timestamps {
        stamp_sets(model, &mut sets, db.now(), &held);
        if refuses {
            model.writable(sets.iter().map(|(name, _)| *name))?;
        }
    }
    order_sets(model, &mut sets);
    // The lock version is bumped last, as Rails appends it (`Locking::Optimistic#_update_row`).
    let bump = if let Some((column, held)) = lock_value(record) {
        let current = lock_expected(model, column, held, expect_lock);
        sets.retain(|(name, _)| *name != column);
        sets.push((column, bumped(model, column, &current)));
        Some(bumped_value(&current).map(|bind| (column, bind)))
    } else {
        None
    };
    // Rails' `_update_row` reads nothing back: the record keeps what it assigned and the
    // affected-row count tells a stale row (the same reasoning holds for every column). Only a set
    // the record cannot work out (a counter's expression) reads the row back.
    let applied = match bump {
        _ if recast_by_the_column(&sets, db.dialect(), kind.normalize) => false,
        Some(None) => false,
        Some(Some(bump)) => row.apply(&sets, Some(bump)),
        // Nothing after the statement asks what the row was, and it is found as before: no copy.
        None if !(kind.hooked || kind.counts || kind.touches || kind.generates)
            && cascades.is_empty()
            && !moves_the_row(record, &sets) =>
        {
            row.apply_in_place(&sets)
        }
        None => row.apply(&sets, None),
    };
    let record = row.record();
    let dialect = db.dialect();
    let unscoped = scope.is_none();
    let noted = watch::watched(model.type_id, kind.hooked).then(|| {
        let columns: Vec<_> = sets.iter().map(|(name, _)| *name).collect();
        (record.id(), columns)
    });
    let mut statement = update_statement(
        model,
        sets,
        // The row is addressed by its key alone, and nothing is read back.
        (unscoped && applied).then(|| cached_key(record)).flatten(),
        !applied,
        &|| match &scope {
            Some(scope) => record_filter_expecting(record, expect_lock).and(scope.clone()),
            None => record_filter_expecting(record, expect_lock),
        },
        dialect,
    )?;
    if applied {
        match db.__execute(statement).await? {
            0 if model.lock_version.is_some() => return Err(stale(row.record(), "update")),
            0 => return Err(gone(row.record())),
            _ => {}
        }
    } else {
        statement.single = true;
        let rows = db.__fetch(statement).await?;
        if rows.is_empty() {
            return Err(match model.lock_version {
                Some(_) => stale(row.record(), "update"),
                None => gone(row.record()),
            });
        }
        row.decode(rows)?;
        let transient = row.record().transients();
        if !transient.is_empty() {
            row.put_back(&transient);
        }
    }
    // A generated column is not refreshed by an update (Rails reads it again only on
    // `reload`): the record keeps the value it was loaded with.
    if kind.generates {
        let record = row.record();
        let held: Values = model
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.generated)
            .filter_map(|(at, c)| Some((c.name, record.bound(at)?)))
            .collect();
        row.put_back(&held);
    }
    if let Some((was, columns)) = noted {
        watch::note(row.stored(), was.as_ref(), &columns.into_iter());
    }
    if let Some(count) = kind.count_parents {
        count(row.stored(), Some(row.record()), 0, !no_touch, db).await?;
    }
    for cascade in &cascades {
        let keys = assoc::cascade_keys(model, cascade, &|at| row.record().bound(at), &|at| {
            row.stored().bound(at)
        });
        assoc::cascade_values(keys, cascade, &db).await?;
    }
    let hooks = if kind.hooked {
        row.settle(db).await
    } else if listens(&db) {
        defer_written(row.stored(), Op::Update, None, &db)
    } else {
        Ok(())
    };
    // After the model's own `after_update` callbacks, failed or not: Rails' `belongs_to .. touch` is declared before them.
    let touched = match kind.touch_parents.filter(|_| !no_touch) {
        Some(touch) => touch(row.stored(), Some(row.record()), false, db).await,
        None => Ok(()),
    };
    hooks.and(touched)?;
    // `current` is the record as it was read: nothing wrote to it since, so it is the "was" side.
    let Some(current) = current else {
        return Ok(Vec::new());
    };
    let after = every_bind(row.stored());
    let mut changes = dirty::diff_binds(model, &current, &after);
    // `attribute_will_change!`: the forced column is a saved change with the same value on both
    // sides (Rails keeps `[v, v]` in `saved_changes`).
    for (name, was) in &forced {
        if changes.iter().any(|(changed, ..)| changed == name) {
            continue;
        }
        if let Some(at) = crate::model::column_index(model.columns, name) {
            changes.push((name, was.clone(), after.get(at).cloned()));
        }
    }
    Ok(changes)
}

/// Whether `sets` changes a column the row is found by: its key, or its `query_constraints`.
fn moves_the_row(record: &dyn KeyedRow, sets: &[(&'static str, Node)]) -> bool {
    let address = record.address().unwrap_or_default();
    sets.iter().any(|(name, _)| {
        record.key_columns().contains(name) || address.iter().any(|(column, _)| column == name)
    })
}

/// The value of every column.
fn every_bind(row: &dyn Row) -> Vec<Bind> {
    (0..row.kind().facts.columns.len())
        .map_while(|at| row.bound(at))
        .collect()
}

/// Two binds of column `name` hold the same value. An encrypted column is compared by plaintext:
/// its binds are sealed texts, and a non-deterministic seal differs every time (Rails compares
/// the deserialized values, so `name_previously_changed?` stays false for an unchanged name).
pub(crate) fn same_value(model: &crate::facts::Facts, name: &str, a: &Bind, b: &Bind) -> bool {
    if let (Some(open), Bind::Text(x), Bind::Text(y)) = (
        crate::model::column_info(model.columns, name).and_then(|c| c.encryption),
        a,
        b,
    ) && let (Some(x), Some(y)) = ((open.open)(x), (open.open)(y))
    {
        return x == y;
    }
    // An `Attr<T>` column: the type decides what a change is (`changed?`).
    if let Some(changed) = crate::model::column_info(model.columns, name).and_then(|c| c.changed)
        && !matches!(a, Bind::Null(_))
        && !matches!(b, Bind::Null(_))
    {
        return !(changed.0)(b, a);
    }
    same_bind(a, b)
}

/// Two binds hold the same value; a typed NULL equals any NULL.
pub(crate) fn same_bind(a: &Bind, b: &Bind) -> bool {
    match (a, b) {
        (Bind::Null(_), Bind::Null(_)) => true,
        // Ruby `Float::NAN == Float::NAN` is false, but Rails' dirty tracking compares the casted
        // values with `eql?`-like semantics: assigning NaN over NaN is not a change.
        (Bind::F64(x), Bind::F64(y)) if x.is_nan() && y.is_nan() => true,
        (Bind::F32(x), Bind::F32(y)) if x.is_nan() && y.is_nan() => true,
        _ => a == b,
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable> Changes<M, ManyRows> {
    /// `SET key = <expr>` on every row the query names (Rails `update_all("id = id + 1")`):
    /// The expression is built from the key column and an `Id` of the same model (a typed `Id`
    /// column has no `+`).
    /// A single-column key only.
    ///
    /// # Panics
    /// On a model without a key, or with a composite one.
    #[must_use]
    #[allow(clippy::panic, reason = "documented misuse (`# Panics`)")]
    pub fn rekey_with<X: crate::expr::IntoExpr>(self, expr: X) -> Self {
        let mut keys = M::COLUMNS.iter().filter(|column| column.primary_key);
        let (Some(column), None) = (keys.next(), keys.next()) else {
            panic!("rekey_with takes a single-column key"); // reason: documented misuse (`# Panics`); the model is fixed at compile time, not by runtime input
        };
        self.put_node(column.name, expr.into_node())
    }

    /// Move a counter column of every row the query names by `by`, a NULL counted as 0 (Rails
    /// `relation.update_counters(replies_count: 1)`): `col = COALESCE(col, 0) + by`, written by
    /// [`update_all`](Self::update_all). `Model::counters` does it for keys in hand.
    ///
    /// # Errors
    /// `Error::Configuration` for a delta the column's type does not hold.
    pub fn add<C: Column<Model = M>>(self, _column: C, by: i64) -> Result<Self> {
        let moved = counters::shifted::<M>(C::NAME, by)?;
        Ok(self.put_node(C::NAME, moved))
    }

    /// Leave the `#[lock_version]` column alone in this `update_all`: Rails' string form
    /// (`update_all("hits = hits + 1")`) does not move the version, its hash form does.
    /// No-op on a model without a lock column.
    #[must_use]
    pub const fn keep_version(mut self) -> Self {
        self.keep_lock = true;
        self
    }

    /// Also stamp every `#[timestamp(updated)]` column in this `update_all` (Rails
    /// `update_all(..)` with `touch_all` in one statement), which alone is a bare UPDATE. It is for a
    /// query's `update_all` only: `update_columns` on one record does not take it.
    #[must_use]
    pub const fn touch(mut self) -> Self {
        self.touch_rows = true;
        self
    }

    /// Kept for generated code: `update_all` always moves the `#[lock_version]` up by one,
    /// as Rails' does.
    #[doc(hidden)]
    #[must_use]
    pub const fn __bump_lock(self) -> Self {
        self
    }

    pub(crate) fn for_query(ast: SelectAst) -> Self {
        Self::with_target(Target::Query(Box::new(ast)))
    }

    /// One `UPDATE … WHERE`; returns the number of rows written. Like Rails'
    /// `Relation#update_all` it is a bare `UPDATE`: `updated_at` is not stamped (use
    /// [`touch_all`](Self::touch_all), or set the column), and a `#[lock_version]` moves up
    /// by one. With no setter called no statement is sent.
    pub async fn update_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        self.update_all_at(None, false, &[], db).await
    }

    /// `touch_all` (Rails `Relation#touch_all`): set the timestamp columns of every matching
    /// row, to `time` or the clock, in one `UPDATE … WHERE`. Returns the number of rows
    /// written; a model with no `updated_at` writes nothing.
    pub async fn touch_all<E>(self, time: Option<Timestamp>, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        self.update_all_at(time, true, &[], db).await
    }

    /// `touch_all(:created_at, time:)`: the named timestamp columns and the managed
    /// `updated_at` columns are set to `time` or the clock in one `UPDATE … WHERE`.
    pub async fn touch_all_columns<E, C>(
        self,
        columns: C,
        time: Option<Timestamp>,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
        C: StampColumns<M>,
    {
        self.update_all_at(time, true, &columns.__names(), db).await
    }

    #[allow(clippy::similar_names, reason = "names kept as written")]
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    async fn update_all_at<E>(
        self,
        time: Option<Timestamp>,
        touch_only: bool,
        extra: &[&'static str],
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            sets,
            hashed,
            target,
            no_touch,
            keep_lock,
            touch_rows,
            ..
        } = self;
        let Target::Query(mut query) = target else {
            return Err(Error::UnfilteredWrite {
                operation: "update_all",
            });
        };
        db.__report(&query.reports)?;
        crate::query::resolve_written(&mut query, db).await?;
        let mut sets = Self::into_sets(sets, hashed);
        if const { !M::PASSWORDS.is_empty() } {
            sets = crate::facts::rare(crate::password::settled::<M, _>(sets)).await?;
            sets.retain(|(name, _)| !name.starts_with('~'));
        }
        if M::NORMALIZES {
            for (name, node) in &mut sets {
                if let Node::Bind(bind) = node {
                    *bind = M::__normalize(name, bind.clone());
                }
            }
        }
        UpdateAll {
            query,
            sets,
            time,
            touch_only,
            stamp: (touch_only || touch_rows) && !no_touch,
            keep_lock,
            extra,
        }
        .run(crate::facts::facts::<M>(), db)
        .await
    }
}

/// `column = node` after the other values, in place of the one `sets` has for it.
fn put_last(sets: &mut Vec<(&'static str, Node)>, column: &'static str, node: Node) {
    sets.retain(|(name, _)| *name != column);
    sets.push((column, node));
}

/// An `update_all` once its values are settled: one copy for every model.
struct UpdateAll<'a> {
    query: Box<SelectAst>,
    sets: Vec<(&'static str, Node)>,
    time: Option<Timestamp>,
    /// `touch_all`: nothing but the stamps and `extra` is written.
    touch_only: bool,
    /// The managed timestamp is written too.
    stamp: bool,
    keep_lock: bool,
    /// Columns stamped besides it.
    extra: &'a [&'static str],
}

impl UpdateAll<'_> {
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    async fn run<E: Executor>(self, model: &'static crate::facts::Facts, db: &E) -> Result<u64> {
        let Self {
            query,
            mut sets,
            time,
            touch_only,
            stamp,
            keep_lock,
            extra,
        } = self;
        let notes = query.annotations.clone();
        let never = query.none || query.filter.as_ref().is_some_and(Node::matches_nothing);
        // Joins alone (no limit, offset or grouping) are written as Rails does: `UPDATE t AS
        // alias SET .. FROM t JOIN .. WHERE .. AND t.key = alias.key`, so a SET value can read
        // a joined table.
        let from_join = ((!query.joins.is_empty() || !query.raw_joins.is_empty())
            && query.limit.is_none()
            && query.offset.is_none()
            && query.group_by.is_empty()
            && query.having.is_none()
            && !query.distinct
            && query.from.is_none()
            && query.set_ops.is_empty()
            && query.ctes.is_empty()
            && model.columns.iter().any(|column| column.primary_key))
        .then(|| (*query).clone());
        if sets.is_empty() && !touch_only {
            // Rails: `update_all({})` is `ArgumentError`, whatever the relation holds.
            return Err(Error::Configuration(
                "Empty list of attributes to change".to_owned(),
            ));
        }
        if never {
            // Rails `return 0 if @none`: before the statement is built, so a `distinct`, CTE or
            // set operation cannot turn it into `Unsupported`.
            return Ok(0);
        }
        crate::ast::narrow(&mut sets, model.columns);
        let filter = bulk_filter(model, *query, "update_all", db.dialect())?;
        let moment = time.unwrap_or_else(|| db.now());
        for column in extra.iter().copied() {
            if !sets.iter().any(|(name, _)| *name == column) {
                sets.push((column, Node::Bind(stamp_bind(model, column, moment))));
            }
        }
        // Rails `update_all` is a bare UPDATE (relation.rb:602-642): only `touch_all` stamps.
        if stamp && model.record_timestamps {
            for updated_at in model.updated_at.iter().copied() {
                if !sets.iter().any(|(name, _)| *name == updated_at) {
                    sets.push((
                        updated_at,
                        Node::Bind(stamp_bind(
                            model,
                            updated_at,
                            time.unwrap_or_else(|| db.now()),
                        )),
                    ));
                }
            }
        }
        if sets.is_empty() {
            return Ok(0);
        }
        // Rails' `update_all` moves a locked model's version up by one, whatever the SET.
        if let Some(moved) = lock_moved(model)
            && !keep_lock
            && !sets.iter().any(|(name, _)| *name == moved.0)
        {
            sets.push(moved);
        }
        if let Some(mut select) = from_join {
            // The aliased target row is the `FROM` copy that matched the filter.
            let tie = model
                .columns
                .iter()
                .filter(|column| column.primary_key)
                .map(|column| {
                    Node::column(model.table, column.name).binary(
                        BinOp::Eq,
                        Node::column(crate::ast::UPDATE_ALIAS, column.name),
                    )
                })
                .reduce(Node::and);
            select.filter = match (select.filter.take(), tie) {
                (Some(filter), Some(tie)) => Some(filter.and(tie)),
                (None, tie) => tie,
                (filter, None) => filter,
            };
            let ast = crate::ast::UpdateFromAst {
                table: model.table,
                sets,
                select,
            };
            let statement = annotated(
                crate::render::update_from(&ast, db.dialect())?
                    .labelled(model.name, crate::ast::StatementKind::UpdateAll),
                &notes,
            );
            return db.__execute(statement).await;
        }
        let ast = UpdateAst {
            table: model.table,
            sets,
            filter,
            returning: Vec::new(),
        };
        let statement = annotated(
            crate::render::update(&ast, db.dialect())?
                .labelled(model.name, crate::ast::StatementKind::UpdateAll),
            &notes,
        );
        db.__execute(statement).await
    }
}

/// Rails writes an `annotate` comment at the end of an `UPDATE` or `DELETE` (a select puts it
/// before `ORDER BY`): ` /* note */` for each note, in order.
fn annotated(mut statement: Statement, notes: &[&'static str]) -> Statement {
    if notes.is_empty() {
        return statement;
    }
    let mut sql = statement.sql.as_str().to_owned();
    for note in notes {
        sql.push_str(" /* ");
        sql.push_str(&crate::render::select::comment_text(note));
        sql.push_str(" */");
    }
    statement.sql = sql.into();
    statement
}

/// The `WHERE` of a bulk write. A plain query gives its own filter. A
/// query with a limit, an offset or joins cannot be written as `UPDATE`/`DELETE …
/// WHERE` on either dialect, so its rows are named by key instead:
/// `key IN (SELECT key FROM … WHERE … ORDER BY … LIMIT n)`.
fn bulk_filter(
    model: &crate::facts::Facts,
    mut query: SelectAst,
    operation: &'static str,
    dialect: Dialect,
) -> Result<Option<Node>> {
    if let Some(feature) = query.pending {
        return Err(Error::Unsupported { feature, dialect });
    }
    let update = operation == "update_all";
    // grouping, a set operation, a CTE or a derived table select rows that
    // are not rows of the table.
    let grouped = !query.group_by.is_empty() || query.having.is_some();
    let rows_of_the_table = !query.distinct
        && query.from.is_none()
        && query.set_ops.is_empty()
        && query.ctes.is_empty();
    if !rows_of_the_table {
        let feature = if update {
            "update_all on a query with DISTINCT, a set operation or a CTE"
        } else {
            "delete_all on a query with DISTINCT, a set operation or a CTE"
        };
        return Err(Error::Unsupported { feature, dialect });
    }
    // A limit says how many rows are meant, as a filter does.
    let limited = query.limit.is_some() || query.offset.is_some();
    if !limited {
        // The soft-delete term is on every query: it does not say which rows are meant.
        let mut asked = query.clone();
        crate::query::lift_soft_delete(model, &mut asked);
        filtered(&asked, operation)?;
    }
    // An order says which row goes first: Rails keeps it in the key subselect.
    if !limited
        && !grouped
        && query.joins.is_empty()
        && query.raw_joins.is_empty()
        && query.order.is_empty()
    {
        return Ok(query.filter);
    }
    // The key as one expression: the column, or the row value `(a, b)` of a composite key
    // (`(shop_id, id) IN (SELECT shop_id, id FROM ..)`).
    let keys: Vec<Node> = model
        .columns
        .iter()
        .filter(|column| column.primary_key)
        .map(|column| Node::column(model.table, column.name))
        .collect();
    if keys.is_empty() {
        let feature = if update {
            "update_all with a limit, an offset or joins on a model without a primary key"
        } else {
            "delete_all with a limit, an offset or joins on a model without a primary key"
        };
        return Err(Error::Unsupported { feature, dialect });
    }
    let key = if keys.len() == 1 {
        keys[0].clone()
    } else {
        Node::Row(keys.clone())
    };
    query.columns = keys;
    query.lock = None;
    Ok(Some(Node::InQuery {
        expr: Box::new(key),
        query: Box::new(query),
        negated: false,
    }))
}

/// A bulk write needs a filter, or `.all_rows()` to say that every row is meant. An
/// `Option` condition that turned out `None` is no filter.
const fn filtered(query: &SelectAst, operation: &'static str) -> Result<()> {
    // A `HAVING` is a condition over the groups: it says which rows are meant.
    let unfiltered = query.having.is_none()
        && match &query.filter {
            None => true,
            Some(node) => matches!(node.truth(), Some(true)),
        };
    if unfiltered && !query.all_rows {
        return Err(Error::UnfilteredWrite { operation });
    }
    Ok(())
}

/// A `#[polymorphic(.., dependent = delete)]` target: found by its key and deleted through its own delete, not as a
/// `destroyed_by_association` (Rails `belongs_to polymorphic dependent: :destroy`). A target already gone is skipped.
#[doc(hidden)]
pub async fn delete_target<M: Keyed, E: Executor>(key: M::Key, db: &E) -> Result<()> {
    match M::__in_find(key, db).await {
        Ok(row) => delete_mode::<M, E>(&row, db, false, Some(false)).await,
        Err(Error::NotFound { .. }) => Ok(()),
        Err(other) => Err(other),
    }
}

/// `delete` of one row inside a scope that applies to all queries: one `DELETE .. WHERE key AND scope`, no callbacks (Rails `delete`).
pub(crate) async fn delete_scoped<M: Keyed, E: Executor>(
    record: &M,
    scope: Option<Node>,
    db: &E,
) -> Result<()> {
    let mut filter = record_filter(record);
    if let Some(scope) = scope {
        filter = filter.and(scope);
    }
    let statement = crate::render::delete(
        &DeleteAst {
            table: M::TABLE,
            filter: Some(filter),
        },
        db.dialect(),
    )?
    .labelled(M::NAME, crate::ast::StatementKind::Destroy);
    match db.__execute(statement).await? {
        0 => Err(crate::model::record_gone(record)),
        _ => Ok(()),
    }
}

/// How a record is destroyed.
#[derive(Clone, Copy)]
struct DestroyMode {
    /// A real `DELETE` on a `#[soft_delete]` model.
    force: bool,
    /// Whether the `before_destroy` hooks see `destroyed_by_association()`. `None`: when another
    /// record's delete is running.
    assoc: Option<bool>,
    /// A row that is not there is `Error::NotFound`. Without it the destroy goes on as Rails' does: the
    /// `after_destroy` callbacks run, no counter moves and no commit callback follows.
    present: bool,
    /// The key columns that name the owner whose delete takes this record with it (the first, and the pairs
    /// after it as in [`Hop`](crate::load::Hop)): the owner's counter is left alone.
    owner_key: Option<(&'static str, &'static [(&'static str, &'static str)])>,
}

/// The `destroy` of a record the caller names: a row that is not there is `Error::NotFound`.
pub(crate) async fn delete_present<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<()> {
    delete_boxed(record, Erased::new(db), NAMED).await
}

const NAMED: DestroyMode = DestroyMode {
    force: false,
    assoc: None,
    present: true,
    owner_key: None,
};

/// The destroy of a record the framework loaded, one of several or of an association: the destroy of another one may
/// have taken its row already (replies under replies of one topic), and it is passed over.
pub(crate) async fn delete_record<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<()> {
    delete_mode::<M, E>(record, db, false, None).await
}

/// A delete a `dependent: :destroy` replace or clear makes: the `before_destroy` hooks see
/// `destroyed_by_association()`.
pub(crate) async fn delete_record_by_association<M: Keyed, E: Executor>(
    record: &M,
    db: &E,
) -> Result<()> {
    delete_mode::<M, E>(record, db, false, Some(true)).await
}

/// `force_destroy`: a real `DELETE` on a `#[soft_delete]` model, and for its `dependent`
/// children too.
pub(crate) async fn force_delete_record<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<()> {
    let how = DestroyMode {
        force: true,
        ..NAMED
    };
    delete_boxed(record, Erased::new(db), how).await
}

/// The table name a force delete leaves in the transaction's `deleting` list, so the
/// `dependent` cascade under it really deletes.
const FORCING: &str = "\0force";

/// The name of the entry the transaction's `deleting` list ends with while a record counts its parents down:
/// the key columns of the owner it goes with.
const OWNED: &str = "\0owned";

/// Whether the parent that `columns` name is the owner whose delete takes the record with it. Rails'
/// `destroy_row` passes over that counter (`destroyed_by_association`), so the owner's version does not move either.
#[doc(hidden)]
pub fn counts_with_owner<E: Executor>(delta: i8, columns: &[&str], db: &E) -> bool {
    delta < 0
        && db.__deleting().is_some_and(|rows| {
            rows.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .last()
                .is_some_and(|(table, key)| *table == OWNED && *key == columns.join(","))
        })
}

/// Count the parents of a destroyed record down, all but the owner that goes with it.
async fn count_down(
    count: steps::CountParents,
    record: &dyn Destroys,
    db: &Erased<'_>,
    how: DestroyMode,
) -> Result<()> {
    let lock = |rows: &crate::exec::DeletingRows, entry: Option<String>| {
        let mut rows = rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match entry {
            Some(columns) => rows.push((OWNED, columns)),
            None => drop(rows.pop()),
        }
    };
    let owner = db.__deleting().zip(how.owner_key);
    if let Some((rows, (first, rest))) = owner {
        let columns: Vec<_> = std::iter::once(first)
            .chain(rest.iter().map(|(_, to)| *to))
            .collect();
        lock(rows, Some(columns.join(",")));
    }
    let done = count(record, None, -1, true, *db).await;
    if let Some((rows, _)) = owner {
        lock(rows, None);
    }
    done
}

/// Whether the cascade this executor runs belongs to a delete that removes rows for real:
/// a `force_destroy`, or the delete of a model that is not soft.
fn forcing<E: Executor>(db: &E) -> bool {
    db.__deleting().is_some_and(|rows| {
        rows.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|(table, _)| *table == FORCING)
    })
}

/// Whether the innermost delete running on `db` is a soft delete of an `S` row: `delete_in`
/// pushes the row's id last, and a delete that really deletes pushes [`FORCING`] after it.
fn soft_deleting<S: Model, E: Executor>(db: &E) -> bool {
    S::SOFT_DELETE.is_some()
        && db.__deleting().is_some_and(|rows| {
            rows.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .last()
                .is_some_and(|(table, _)| *table == S::TABLE)
        })
}

// Each step of a delete is boxed: a `dependent` cascade runs `delete_mode` -> `delete_in` -> `delete_body` once per
// level of the model graph, and in a debug build the inline futures of five levels outgrow a 2 MB test stack.
//
// The steps run on an `Erased` executor: one copy per model, whatever executor the delete was handed.
// The box is a `dyn Future + Send`: a boxed concrete future still names the next level's future, and
// proving a deep cascade `Send` would walk every level and overflow the caller's recursion limit.
fn delete_mode<'a, M: Keyed, E: Executor>(
    record: &'a M,
    db: &'a E,
    force: bool,
    assoc: Option<bool>,
) -> std::pin::Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
    let how = DestroyMode {
        force,
        assoc,
        present: false,
        owner_key: None,
    };
    delete_boxed(record, Erased::new(db), how)
}

/// Boxed here, not by its caller: the body is compiled with this crate.
fn delete_boxed<'a>(record: &'a dyn Destroys, db: Erased<'a>, how: DestroyMode) -> TxFuture<'a> {
    Box::pin(delete_erased(record, db, how))
}

async fn delete_erased(record: &dyn Destroys, db: Erased<'_>, how: DestroyMode) -> Result<()> {
    let db = &db;
    let kind = record.kind();
    let pool = if kind.multi {
        pool_for(kind.facts.name, db)?
    } else {
        None
    };
    match pool {
        Some(pool) => in_transaction(pool, &mut (record, how)).await,
        // A delete that runs dependents is several statements: inside an open transaction it
        // runs in a savepoint, so a dependent that halts or fails takes the owner's row back
        // (Rails joins the transaction and leaves what the dependents did).
        None if kind.dependents || kind.dependents_after || (kind.hooked && joins_nothing(db)) => {
            match db.__savepoint().await? {
                Some(savepoint) => {
                    let outcome = Box::pin(delete_in(record, &Erased::new(&savepoint), how)).await;
                    settled(savepoint, outcome).await
                }
                None => Box::pin(delete_in(record, db, how)).await,
            }
        }
        None => match probe::listened(kind, db) {
            Some(pool) => {
                let (record, db) = (record.held(), pool.clone());
                let delete = async move { delete_in(&*record, &Erased::new(&db), how).await };
                crate::exec::carry::write(pool, delete).await
            }
            None => Box::pin(delete_in(record, db, how)).await,
        },
    }
}

async fn delete_in(record: &dyn Destroys, db: &Erased<'_>, how: DestroyMode) -> Result<()> {
    let model = record.kind().facts;
    let Some(rows) = db.__deleting() else {
        return Box::pin(delete_body(record, db, how, how.assoc.unwrap_or(false))).await;
    };
    // A cascade that reaches a row this delete is already working on leaves it to the outer one.
    let id = (model.table, format!("{:?}", record.key_bind()));
    let lock = || {
        rows.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if lock().contains(&id) {
        return Ok(());
    }
    // A delete that starts while another record's delete is running is a `dependent` one:
    // its `before_destroy` hooks see `destroyed_by_association()`.
    // `Some(_)` is the caller's word (a belongs_to `dependent` destroys its target as itself).
    let by_association = how
        .assoc
        .unwrap_or_else(|| lock().iter().any(|(table, _)| *table != FORCING));
    lock().push(id);
    // A model that is not soft, or a forced delete, takes its `dependent` rows with it for
    // real; the marker stays while the cascade runs.
    let really = how.force || model.soft_delete.is_none();
    if really {
        lock().push((FORCING, String::new()));
    }
    let done = Box::pin(delete_body(record, db, how, by_association)).await;
    if really {
        lock().pop();
    }
    lock().pop();
    done
}

/// The error of a destroy its `before_destroy` halted.
fn destroy_refused(
    error: Error,
    model: &'static str,
    key_columns: &[&str],
    key: &dyn Fn() -> Bind,
) -> Error {
    match error {
        Error::Aborted {
            operation: Op::Delete,
            ..
        } => Error::NotDestroyed {
            model,
            key: assoc::key_named(key_columns, &key()),
        },
        other => other,
    }
}

/// The labelled statement that destroys the row `filter` names: a `DELETE`, or the `UPDATE`
/// setting `soft`, the marker of a soft delete. A soft delete is one lock-checked `UPDATE`: the
/// marker and `updated_at` take the clock. A row already marked is not stamped again.
fn destroy_statement(
    model: &crate::facts::Facts,
    soft: Option<&'static str>,
    lock: Option<(&'static str, Bind)>,
    filter: Node,
    now: Timestamp,
    dialect: Dialect,
) -> Result<Statement> {
    let statement = match soft {
        Some(marker) => {
            let mut sets = soft_sets(model, marker, now);
            if let Some((column, held)) = lock {
                sets.push((column, bumped(model, column, &held)));
            }
            let alive = Node::IsNull(Box::new(Node::column(model.table, marker)));
            crate::render::update(
                &UpdateAst {
                    table: model.table,
                    sets,
                    filter: Some(filter.and(alive)),
                    returning: Vec::new(),
                },
                dialect,
            )?
        }
        None => crate::render::delete(
            &DeleteAst {
                table: model.table,
                filter: Some(filter),
            },
            dialect,
        )?,
    };
    Ok(statement.labelled(model.name, crate::ast::StatementKind::Destroy))
}

#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
async fn delete_body(
    record: &dyn Destroys,
    db: &Erased<'_>,
    how: DestroyMode,
    by_association: bool,
) -> Result<()> {
    let force = how.force;
    let kind = record.kind();
    let model = kind.facts;
    // A record deleted in the transaction is no longer persisted: its queued touch is dropped
    // (Rails skips `touch_later` of a record that is not `persisted?`).
    db.__take_later(&format!("{}:{}", model.table, record.key_text()), false);
    let soft = model.soft_delete.filter(|_| !force);
    // A `before_destroy` that throws `:abort` is Rails' `RecordNotDestroyed`, "Failed to destroy
    // Note with id=5" (`persistence.rb:984`); `Error::Aborted` stays for the save paths.
    let not_destroyed = |error: Error| {
        destroy_refused(error, model.name, record.key_columns(), &|| {
            record.key_bind()
        })
    };
    // Rails adds the record to the transaction when its destroy starts, before its dependents
    // are destroyed: its commit and rollback callbacks come before theirs. A halted
    // `before_destroy`, or a `DELETE` that failed, still runs none: `deferred` says whether the row went.
    let mut deferred: Option<crate::exec::Written> = None;
    if let Some(hooked) = kind.hooked_row(record)? {
        hooked.before_delete().map_err(not_destroyed)?;
        if !probe::Idle::of(kind).has(probe::Hook::BeforeDeleteIn) {
            let primary = AsPrimary::over(db);
            hooked
                .before_delete_in(&primary)
                .await
                .map_err(not_destroyed)?;
        }
    }
    let mut callbacks = kind
        .hooked
        .then(|| row::Destroying::of(record, by_association));
    // A soft-deleted parent stays, so its dependents count it down and move its version: it is
    // checked first, and the `UPDATE` no longer names it. A `DELETE` names it, as in Rails: a direct dependent
    // leaves the parent's count alone, and whatever else moved the version makes the delete stale.
    let checked = soft.is_some() && kind.dependents && model.lock_version.is_some();
    // Rails runs `dependent: :destroy` as a `before_destroy` callback at the place the association
    // is declared, and the associations come first: the owner's own `before_destroy` callbacks see
    // the dependents already gone (a halt then takes them back with the savepoint). A chain
    // that wants its hooks first says so with `destroy_hooks_before_dependents`, and one that
    // places the cascade among its callbacks says so with `dependents()`: the callbacks before
    // the marker run now, the ones after it follow the cascade.
    if let Some(mut own) = callbacks.take() {
        if own.before_cascade().map_err(not_destroyed)? == Begun::Skipped {
            return own.skipped().map_err(not_destroyed);
        }
        callbacks = Some(own);
    }

    if kind.hooked && kind.dependents {
        let written = crate::exec::Written::default();
        defer_written(record, Op::Delete, Some(written.clone()), db)?;
        deferred = Some(written);
    }
    if checked {
        let mut ast = SelectAst::new(model.table, Vec::new());
        ast.and_filter(record_filter(record));
        // The `UPDATE` below no longer names the version, so nobody may write the row in between.
        // SQLite's write transaction already keeps them out.
        if db.dialect() == Dialect::Postgres {
            ast.lock = Some(crate::ast::LockAst {
                strength: crate::ast::LockStrength::Update,
                wait: crate::ast::LockWait::Wait,
            });
        }
        if !crate::query::exists_rows::<Erased<'_>>(ast, false, db).await? {
            if let Some(own) = callbacks.as_mut() {
                own.unwind_marked();
            }
            return Err(stale(record, "destroy"));
        }
    }
    if let Some(cascade) = kind.cascade {
        // Boxed: a cascade can come back to this model (`User` -> `Room` -> `User`), and an
        // async fn cannot contain itself.
        if let Err(error) = cascade(record, *db, force).await {
            if let Some(own) = callbacks.as_mut() {
                own.unwind();
            }
            return Err(error);
        }
    }
    if let Some(mut own) = callbacks.take() {
        if own.after_cascade().map_err(not_destroyed)? == Begun::Skipped {
            return own.skipped().map_err(not_destroyed);
        }
        callbacks = Some(own);
    }

    let statement = destroy_statement(
        model,
        soft,
        soft.and_then(|_| lock_value(record)),
        filter_of(record, None, !checked),
        db.now(),
        db.dialect(),
    )?;
    match db.__execute(statement).await? {
        0 if model.lock_version.is_some() => Err(stale(record, "destroy")),
        0 if how.present => Err(gone(record)),
        0 => {
            if let Some(cascade) = kind.cascade_after {
                cascade(record, *db).await?;
            }
            let hooks = match callbacks {
                Some(own) => own.settle_gone(*db).await,
                None => Ok(()),
            };
            let touched = match kind.touch_parents {
                Some(touch) => touch(record, None, false, *db).await,
                None => Ok(()),
            };
            hooks.and(touched)
        }
        _ => {
            if let Some(written) = &deferred {
                written.store(true, std::sync::atomic::Ordering::Release);
            }
            if soft.is_none()
                && let Some(rows) = db.__destroyed()
            {
                rows.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((model.table, format!("{:?}", record.key_bind())));
            }
            // A force delete of a row already marked: its counters moved down at the soft delete.
            let counted = kind.counts && (soft.is_some() || !already_marked(record));
            if let Some(count) = kind.count_parents.filter(|_| counted) {
                count_down(count, record, db, how).await?;
            }
            if let Some(cascade) = kind.cascade_after {
                cascade(record, *db).await?;
            }
            let hooks = match callbacks {
                Some(own) => own.settle(*db, deferred.is_some()).await,
                // No callbacks of its own: only the runtime ones are queued.
                None if listens(db) => defer_written(record, Op::Delete, None, db),
                None => Ok(()),
            };
            // After the model's own `after_destroy` callbacks, failed or not, as Rails' `belongs_to .. touch` callback is
            // declared before them; and not for a parent that is being destroyed itself (its `touch_later` finds it gone).
            let touched = match kind.touch_parents {
                Some(touch) => touch(record, None, counted, *db).await,
                None => Ok(()),
            };
            hooks.and(touched)
        }
    }
}

/// The timestamp columns `touch_columns` may name: a tuple of columns of the model
/// whose type is a timestamp.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a list of timestamp columns of `{M}`",
    label = "`touch_columns` takes one column, or a tuple of columns, of `{M}` that are `Timestamp` or `NaiveDateTime`"
)]
#[doc(hidden)]
pub trait StampColumns<M: Model> {
    /// The column names.
    #[doc(hidden)]
    fn __names(&self) -> Vec<&'static str>;
}

/// The timestamps [`update_columns_touching`](ChangeSetOne::update_columns_touching) writes: Rails'
/// `touch:` option.
#[derive(Clone, Debug)]
pub struct Stamps<M> {
    time: Option<Timestamp>,
    columns: Vec<&'static str>,
    _model: PhantomData<fn() -> M>,
}

impl<M: Model> Stamps<M> {
    /// `touch: true`: the clock's time in every `updated_at` column.
    #[must_use]
    pub const fn now() -> Self {
        Self {
            time: None,
            columns: Vec::new(),
            _model: PhantomData,
        }
    }

    /// `touch: { time: .. }`: this time instead of the clock's.
    #[must_use]
    pub const fn at(time: Timestamp) -> Self {
        Self {
            time: Some(time),
            columns: Vec::new(),
            _model: PhantomData,
        }
    }

    /// `touch: :written_on`: these timestamp columns as well.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: columns are passed as a tuple value
    pub fn and<C: StampColumns<M>>(mut self, columns: C) -> Self {
        self.columns.extend(columns.__names());
        self
    }
}

/// A column a write may set: not the key, the lock version or a `#[column(readonly)]` one. The
/// macro implements it; `touch_columns` takes only these (Rails raises `ActiveRecordError` for
/// `touch(:readonly_column)`).
#[doc(hidden)]
pub trait Assignable {}

/// A column type `touch` can write the clock to.
#[doc(hidden)]
pub trait Stamped: SqlType {}
impl Stamped for Timestamp {}
impl Stamped for crate::types::NaiveDateTime {}

impl<M: Model, C> StampColumns<M> for C
where
    C: Column<Model = M> + Assignable,
    C::Type: Stamped,
{
    fn __names(&self) -> Vec<&'static str> {
        vec![C::NAME]
    }
}

macro_rules! stamp_tuples {
    ($(($($c:ident),+)),+ $(,)?) => {$(
        impl<M: Model, $($c),+> StampColumns<M> for ($($c,)+)
        where
            $($c: Column<Model = M> + Assignable, $c::Type: Stamped,)+
        {
            fn __names(&self) -> Vec<&'static str> {
                vec![$($c::NAME),+]
            }
        }
    )+};
}
stamp_tuples!((A), (A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));

/// `UPDATE … SET updated_at = now, <named> = now WHERE key` (and the lock version):
/// the record as stored. A model with no timestamp and no named column sends nothing.
pub(crate) async fn touch_record<M, E>(record: &M, named: Vec<&'static str>, db: &E) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    touch_record_at(record, named, None, db).await
}

/// Rails `encrypt` / `decrypt` on a record: every encrypted column rewritten by key as ciphertext
/// (`plain` false) or plaintext (`plain` true), with no callbacks, validation or timestamps.
#[cfg(feature = "encryption")]
pub(crate) async fn rewrite_encrypted<M, E>(record: &M, plain: bool, db: &E) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    crate::encryption_context::ensure_writable()
        .map_err(|e| Error::Configuration(e.to_string()))?;
    let mut sets: Vec<(&'static str, Node)> = Vec::new();
    for (at, bind) in record.__binds().into_iter().enumerate() {
        let Some(info) = M::COLUMNS.get(at) else {
            continue;
        };
        let Some(encryption) = info.encryption else {
            continue;
        };
        let bind = match (plain, bind) {
            (true, Bind::Text(stored)) => match (encryption.open)(&stored) {
                Some(text) => Bind::Text(text),
                None => Bind::Text(stored),
            },
            (_, other) => other,
        };
        sets.push((info.name, Node::Bind(bind)));
    }
    if sets.is_empty() {
        return Ok(record.clone());
    }
    let ast = UpdateAst {
        table: M::TABLE,
        sets,
        filter: Some(record_filter(record)),
        returning: column_names(crate::facts::facts::<M>()),
    };
    let mut statement = crate::render::update(&ast, db.dialect())?;
    statement.single = true;
    let rows = db.__fetch(statement).await?;
    let stored = decode_returned::<M>(rows)?;
    watch::note(&stored, None, &ast.sets.iter().map(|(name, _)| *name));
    Ok(stored)
}

/// The columns a touch stamps with `now`: `UPDATED_AT` and `named`, and what a `touch_later` of
/// the record (queued under `key`) still waiting had named.
fn touch_sets<M: Model, E: Executor>(
    key: &str,
    mut named: Vec<&'static str>,
    now: Timestamp,
    db: &E,
) -> Vec<(&'static str, Node)> {
    if let Some(waiting) = db.__take_later(key, true) {
        named.extend(waiting.into_iter().filter(|c| !M::UPDATED_AT.contains(c)));
    }
    let mut sets: Vec<(&'static str, Node)> = Vec::new();
    for column in M::UPDATED_AT.iter().copied().chain(named) {
        if !sets.iter().any(|(name, _)| *name == column) {
            sets.push((
                column,
                Node::Bind(stamp_bind(crate::facts::facts::<M>(), column, now)),
            ));
        }
    }
    sets
}

/// `touch(time: t)`: the stamps are `time` instead of the clock's reading.
pub(crate) async fn touch_record_at<M, E>(
    record: &M,
    named: Vec<&'static str>,
    time: Option<Timestamp>,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    touch_record_moving(record, named, time, None, db).await
}

/// What a touch of `record` wrote.
pub(crate) fn touched<M: Keyed + Writable>(record: &M, stored: M) -> Saved<M> {
    let changes = dirty::diff::<M>(
        &record.__binds(),
        M::COLUMNS
            .iter()
            .map(|c| c.name)
            .zip(stored.__binds().into_iter().map(Some)),
    );
    Saved::new(stored, changes, Wrote::Touched)
}

/// [`touch_record_at`] of a record that a pending change makes `pending`.
async fn touch_record_moving<M, E>(
    record: &M,
    named: Vec<&'static str>,
    time: Option<Timestamp>,
    pending: Option<M>,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    let pending = pending.as_ref();
    // Rails wraps `touch` in a transaction, so a hooked model's `before_commit` and
    // `after_commit` run at its commit, after `after_touch` (`transactions.rb` `touch`).
    if M::HOOKED
        && let Some(pool) = db.__pool()
    {
        return watch::one(
            pool.transaction(async |tx| {
                touch_inner::<M, _>(record, named, time, pending, tx).await
            }),
        )
        .await;
    }
    watch::one(touch_inner::<M, E>(record, named, time, pending, db)).await
}

pub(crate) async fn touch_inner<M, E>(
    record: &M,
    named: Vec<&'static str>,
    time: Option<Timestamp>,
    pending: Option<&M>,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor,
{
    if db.__no_touch(M::TABLE) {
        return Ok(record.clone());
    }
    // A `touch_later` of this record still waiting stamps what it named with this touch.
    let key = format!("{}:{:?}", M::TABLE, record.key());
    let mut sets = touch_sets::<M, E>(&key, named, time.unwrap_or_else(|| db.now()), db);
    if sets.is_empty() {
        // Nothing of its own to stamp: the touched record still touches what it points at.
        if M::TOUCHES {
            match pending {
                Some(pending) => steps::touch_moving(pending, record, db).await?,
                None => steps::touch_on(record, db).await?,
            }
        }
        return Ok(record.clone());
    }
    crate::facts::facts::<M>().writable(sets.iter().map(|(name, _)| *name))?;
    if let Some((column, current)) = lock_value(record) {
        sets.push((column, bumped(crate::facts::facts::<M>(), column, &current)));
    }
    let ast = UpdateAst {
        table: M::TABLE,
        sets,
        filter: Some(record_filter(record)),
        returning: column_names(crate::facts::facts::<M>()),
    };
    let mut statement = crate::render::update(&ast, db.dialect())?;
    statement.single = true;
    let rows = db.__fetch(statement).await?;
    let stored = match rows.first() {
        None if M::LOCK_VERSION.is_some() => return Err(stale(record, "touch")),
        _ => decode_returned::<M>(rows)?,
    };
    watch::note(&stored, None, &ast.sets.iter().map(|(name, _)| *name));
    if M::HOOKED {
        // `touch` runs no save callbacks, but the commit ones (as an update) and `after_touch`.
        if M::HOOKED
            && let Some(chain) = M::__chain()
        {
            chain.__touched(&stored)?;
        }
        defer_written(&stored, Op::Update, None, &Erased::new(db))?;
    }
    if M::TOUCHES {
        // A touched record touches the parents (and owned rows) of its `touch` relations, after its own
        // `after_touch` (the `belongs_to` callback is declared before the model's).
        match pending {
            Some(pending) => steps::touch_moving(pending, &stored, db).await?,
            None => steps::touch_on(&stored, db).await?,
        }
    }
    Ok(stored)
}

/// `touch_later`: inside a transaction the record's `UPDATE` is queued and sent once, just
/// before the commit (Rails `touch_later` + `before_committed!`); a rollback drops it. With no
/// transaction it is `touch`. Nothing is read back and no `after_touch` hook runs.
pub(crate) async fn touch_later_record<M, E>(
    record: &M,
    named: Vec<&'static str>,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    if db.__no_touch(M::TABLE) {
        return Ok(record.clone());
    }
    if !db.__in_transaction() {
        return touch_record_at(record, named, None, db).await;
    }
    // Rails ORs the attributes of repeated `touch_later`s into one `UPDATE` stamped with the latest
    // reading: an earlier ask still waiting is taken and sent again with what this one names.
    let key = format!("{}:{:?}", M::TABLE, record.key());
    let mut sets = touch_sets::<M, E>(&key, named, db.now(), db);
    if sets.is_empty() {
        return Ok(record.clone());
    }
    crate::facts::facts::<M>().writable(sets.iter().map(|(name, _)| *name))?;
    let stamped: Vec<(&'static str, Bind)> = sets
        .iter()
        .filter_map(|(name, node)| match node {
            Node::Bind(bind) => Some((*name, bind.clone())),
            _ => None,
        })
        .collect();
    if let Some((column, current)) = lock_value(record) {
        sets.push((column, bumped(crate::facts::facts::<M>(), column, &current)));
    }
    let columns: Vec<&'static str> = stamped.iter().map(|(name, _)| *name).collect();
    let ast = UpdateAst {
        table: M::TABLE,
        sets,
        filter: Some(record_filter(record)),
        returning: Vec::new(),
    };
    let statement = crate::render::update(&ast, db.dialect())?;
    db.__later(key, columns, true, statement);
    // Rails touches the parents at once, as it does not run the save callbacks (`touch_later`
    // calls `belongs_to` touch with `:touch_later`): they are queued behind this record.
    if M::TOUCHES {
        steps::touch_on(record, db).await?;
    }
    let stored = record.__with_binds(&stamped);
    watch::note(&stored, None, &stamped.iter().map(|(name, _)| *name));
    Ok(stored)
}

/// Whether a `#[soft_delete]` record in hand carries its marker.
fn already_marked(record: &dyn Row) -> bool {
    let model = record.kind().facts;
    let Some(marker) = model.soft_delete else {
        return false;
    };
    let Some(at) = crate::model::column_index(model.columns, marker) else {
        return false;
    };
    record
        .bound(at)
        .is_some_and(|bind| !matches!(bind, Bind::Null(_)))
}

/// The `SET` of a soft delete: the marker and `updated_at` take `now`.
fn soft_sets(
    model: &crate::facts::Facts,
    marker: &'static str,
    now: Timestamp,
) -> Vec<(&'static str, Node)> {
    let mut sets = vec![(marker, Node::Bind(stamp_bind(model, marker, now)))];
    if model.record_timestamps {
        for updated_at in model.updated_at.iter().copied() {
            sets.push((updated_at, Node::Bind(stamp_bind(model, updated_at, now))));
        }
    }
    sets
}

/// [`soft_sets`] for rows the write has not read: a lock version moves too.
fn soft_all_sets(
    model: &crate::facts::Facts,
    marker: &'static str,
    now: Timestamp,
) -> Vec<(&'static str, Node)> {
    let mut sets = soft_sets(model, marker, now);
    sets.extend(lock_moved(model));
    sets
}

/// `delete_all`: `DELETE … WHERE`, or on a `#[soft_delete]` model one `UPDATE` setting
/// the marker (and `updated_at`, and bumping a lock version) of the rows not yet marked.
pub(crate) async fn delete_matching<M: Model, E: Executor>(
    query: SelectAst,
    db: &E,
) -> Result<u64> {
    delete_matching_mode::<M, E>(query, db, false).await
}

/// Rails `delete` of one loaded record: one statement by key (with an `all_queries` default
/// scope) and by the lock version the record holds, so no callbacks, `dependent` relations,
/// counter caches or touches. A `#[soft_delete]` model marks the row. How many rows went: 0 for a
/// row that is gone or that somebody else wrote since (Rails' `delete` is silent about both).
pub(crate) async fn delete_row<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<u64> {
    delete_held(record, Erased::new(db)).await
}

/// [`delete_row`] without its model.
fn delete_held<'a>(
    record: &'a dyn Destroys,
    db: Erased<'a>,
) -> std::pin::Pin<Box<dyn Future<Output = Result<u64>> + Send + 'a>> {
    let model = record.kind().facts;
    Box::pin(async move {
        let statement = destroy_statement(
            model,
            model.soft_delete,
            model.soft_delete.and_then(|_| lock_value(record)),
            filter_of(record, None, true),
            db.now(),
            db.dialect(),
        )?;
        db.__execute(statement).await
    })
}

/// `force_delete_all`: a real `DELETE` on a `#[soft_delete]` model. The query's own
/// soft-delete filter stays, so it removes the live rows; add `with_deleted()` for all.
pub(crate) async fn force_delete_matching<M: Model, E: Executor>(
    query: SelectAst,
    db: &E,
) -> Result<u64> {
    delete_matching_mode::<M, E>(query, db, true).await
}

async fn delete_matching_mode<M: Model, E: Executor>(
    query: SelectAst,
    db: &E,
    force: bool,
) -> Result<u64> {
    delete_rows(crate::facts::facts::<M>(), query, &Erased::new(db), force).await
}

/// [`delete_matching_mode`], for the table `model` names.
async fn delete_rows(
    model: &'static crate::facts::Facts,
    mut query: SelectAst,
    db: &Erased<'_>,
    force: bool,
) -> Result<u64> {
    db.__report(&query.reports)?;
    crate::query::resolve_written(&mut query, db).await?;
    let notes = query.annotations.clone();
    let never = query.none || query.filter.as_ref().is_some_and(Node::matches_nothing);
    if never {
        return Ok(0);
    }
    // Rails refuses `delete_all` on a relation with a CTE ("delete_all doesn't support with"):
    // `bulk_filter` answers `Error::Unsupported` for it, as it does for DISTINCT.
    let filter = bulk_filter(model, query, "delete_all", db.dialect())?;
    let statement = match model.soft_delete.filter(|_| !force) {
        Some(marker) => {
            let sets = soft_all_sets(model, marker, db.now());
            crate::render::update(
                &UpdateAst {
                    table: model.table,
                    sets,
                    filter,
                    returning: Vec::new(),
                },
                db.dialect(),
            )?
        }
        None => crate::render::delete(
            &DeleteAst {
                table: model.table,
                filter,
            },
            db.dialect(),
        )?,
    };
    db.__execute(annotated(
        statement.labelled(model.name, crate::ast::StatementKind::DeleteAll),
        &notes,
    ))
    .await
}

/// `restore`: an update that clears the marker. Its hooks run (`before_update`,
/// the update callbacks, commit hooks), validation does not; `updated_at` takes the clock,
/// a lock version is checked and bumped, and a `counter_cache` counts the row in again.
pub(crate) async fn restore_record<M, E>(record: M, db: &E) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    let Some(marker) = M::SOFT_DELETE else {
        return Err(Error::Configuration(format!(
            "`{}` has no `#[soft_delete]` field",
            M::NAME
        )));
    };
    let logical =
        crate::model::column_info(M::COLUMNS, marker).map_or(LogicalType::Timestamp, |c| c.logical);
    let mut changes = Changes::<M, OneRow>::for_record(record);
    changes.skip_validation = true;
    changes.sets.push((marker, Node::Bind(Bind::Null(logical))));
    let counts = M::COUNTS;
    let (stored, _) = changes.update_in(db, false).await?;
    if counts {
        stored.__count_parents(None, 1, false, db).await?;
    }
    Ok(stored)
}

/// Picks the `ON CONFLICT` clause from the insert's columns and the returned ones.
type ConflictFn<'a> =
    dyn Fn(&[&'static str], &[&'static str]) -> Option<crate::ast::ConflictAst> + 'a;

/// An in-flight `update_in`: the record and what it changed.
type UpdateFuture<'a, M> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<(M, Vec<AttributeChange<M>>)>> + Send + 'a>,
>;

/// `dependent: :destroy_async` (Rails `DestroyAssociationAsyncJob`): the owner's children are not destroyed
/// in its transaction; a [`DestroyJob`](crate::exec::DestroyJob) naming them goes to the pool's destroyer
/// once that transaction commits. The job looks the owner up first and fails with
/// `Error::OwnerNotDestroyed` when it still exists. Over a `through` the children are the target's rows, as
/// in Rails; the join rows stay with the relation `through` names.
pub async fn run_dependent_async<R, E>(source: &R::Source, db: &E) -> Result<()>
where
    R: crate::load::Relation,
    R::Source: crate::model::Record + Keyed + Writable,
    R::Target: crate::model::Record + Keyed + Writable,
    crate::exec::Db: Suits<<R::Target as Model>::Write>,
    E: Executor,
{
    let keys = dependent_keys::<R, E>(source, db).await?;
    enqueue_destroys::<R::Source, R::Target, E>(source, keys, None, db).await
}

/// The keys of the owner's children a `destroy_async` job destroys.
async fn dependent_keys<R, E>(source: &R::Source, db: &E) -> Result<Vec<<R::Target as Keyed>::Key>>
where
    R: crate::load::Relation,
    R::Target: crate::model::Record + Keyed + Writable,
    E: Executor,
{
    let Some(key) = R::source_key(source) else {
        return Ok(Vec::new());
    };
    if soft_deleting::<R::Source, E>(db) && <R::Target as Model>::SOFT_DELETE.is_none() {
        return Ok(Vec::new());
    }
    let mut query = crate::query::related_query::<R>(&key);
    if forcing(db) {
        query = query.lifted();
    }
    Ok(query.__in_all(db).await?.iter().map(Keyed::key).collect())
}

/// `dependent: :destroy_async, ensuring_owner_was: :method`: like [`run_dependent_async`], but an owner that
/// still exists is no error when `ensuring` answers true for it (Rails
/// `DestroyAssociationAsyncJob#ensuring_owner_was`).
pub async fn run_dependent_async_ensuring<R, E>(
    source: &R::Source,
    db: &E,
    ensuring: fn(&R::Source) -> bool,
) -> Result<()>
where
    R: crate::load::Relation,
    R::Source: crate::model::Record + Keyed + Writable,
    R::Target: crate::model::Record + Keyed + Writable,
    crate::exec::Db: Suits<<R::Target as Model>::Write>,
    E: Executor,
{
    let keys = dependent_keys::<R, E>(source, db).await?;
    enqueue_destroys::<R::Source, R::Target, E>(source, keys, Some(ensuring), db).await
}

/// The `destroy_async` of a polymorphic `belongs_to`: a job for the row of `T` that `key` names, unless it is
/// already gone.
#[doc(hidden)]
pub async fn run_target_async<S, T, E>(
    source: &S,
    key: T::Key,
    ensuring: Option<fn(&S) -> bool>,
    db: &E,
) -> Result<()>
where
    S: crate::model::Record + Keyed + Writable,
    T: crate::model::Record + Keyed + Writable + 'static,
    crate::exec::Db: Suits<T::Write>,
    E: Executor,
{
    match T::__in_find(key.clone(), db).await {
        Ok(_) => enqueue_destroys::<S, T, E>(source, vec![key], ensuring, db).await,
        Err(Error::NotFound { .. }) => Ok(()),
        Err(other) => Err(other),
    }
}

/// Hand the destroys of `keys` over after the commit, in jobs of the owner's `DESTROY_ASYNC_BATCH_SIZE`
/// keys (Rails `destroy_association_async_batch_size`), or in one.
async fn enqueue_destroys<S, T, E>(
    source: &S,
    keys: Vec<T::Key>,
    ensuring: Option<fn(&S) -> bool>,
    db: &E,
) -> Result<()>
where
    S: crate::model::Record + Keyed + Writable,
    T: crate::model::Record + Keyed + Writable + 'static,
    crate::exec::Db: Suits<T::Write>,
    E: Executor,
{
    let size = S::DESTROY_ASYNC_BATCH_SIZE.unwrap_or(keys.len()).max(1);
    let mut keys = keys.into_iter();
    loop {
        let batch: Vec<T::Key> = keys.by_ref().take(size).collect();
        if batch.is_empty() {
            return Ok(());
        }
        let owner_key = source.key();
        let check: OwnerCheck = Box::new(move |db| {
            Box::pin(async move {
                match S::__in_find(owner_key, db).await {
                    Ok(owner) if ensuring.is_some_and(|ensuring| ensuring(&owner)) => Ok(()),
                    Ok(_) => Err(Error::OwnerNotDestroyed { model: S::NAME }),
                    Err(Error::NotFound { .. }) => Ok(()),
                    Err(other) => Err(other),
                }
            })
        });
        crate::exec::enqueue_after_commit(destroy_job::<T>(batch, check), db).await?;
    }
}

/// Fails when the owner still exists.
type OwnerCheck = Box<
    dyn for<'a> FnOnce(
            &'a crate::exec::Db,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>,
        > + Send,
>;

/// The job that destroys `keys` of `T` later (`association_class.where(pk => ids).find_each(&:destroy)`):
/// each row through its own delete, so callbacks and dependents run; a row already gone is skipped.
fn destroy_job<T>(keys: Vec<T::Key>, check: OwnerCheck) -> crate::exec::DestroyJob
where
    T: crate::model::Record + Keyed + Writable + 'static,
    crate::exec::Db: Suits<T::Write>,
{
    let ids = keys.iter().map(|k| format!("{k:?}")).collect();
    crate::exec::DestroyJob::new(
        T::NAME,
        T::TABLE,
        ids,
        Box::new(move |db| {
            Box::pin(async move {
                check(db).await?;

                let mut destroyed = 0;
                for key in keys {
                    match T::__in_find(key, db).await {
                        Ok(row) => {
                            delete_record(&row, db).await?;
                            destroyed += 1;
                        }
                        Err(Error::NotFound { .. }) => {}
                        Err(other) => return Err(other),
                    }
                }
                Ok(destroyed)
            })
        }),
    )
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[model]
    pub struct Ledger {
        pub id: Id<Ledger>,
        pub note: String,
        pub visits: i32,
        #[lock_version]
        pub lock_version: i32,
        pub created_at: Timestamp,
        pub updated_at: Timestamp,
    }

    fn ledger(visits: i32, lock_version: i32) -> Ledger {
        let now = Timestamp::from_timestamp(1_700_000_000, 0).unwrap_or_default();
        Ledger {
            id: Id::new(7),
            note: "n".to_owned(),
            visits,
            lock_version,
            created_at: now,
            updated_at: now,
        }
    }

    fn changed_names(saved: &Saved<Ledger>) -> Vec<&'static str> {
        saved
            .saved_changes()
            .iter()
            .map(|c| c.column().name())
            .collect()
    }

    /// The cached update text a write of `sets` to `record` would take.
    fn static_update<M: Keyed>(
        record: &M,
        sets: &[(&'static str, Node)],
    ) -> Option<&'static crate::model::StaticSql> {
        super::cached_key(record)
            .and_then(|_| super::static_update(crate::facts::facts::<M>(), sets))
    }

    /// The shape a partial write of `sets` to `record` would take.
    fn partial_update<M: Keyed>(
        record: &M,
        sets: &[(&'static str, Node)],
        dialect: Dialect,
    ) -> Option<shapes::Shape> {
        super::cached_key(record)
            .and_then(|key| super::partial_update(crate::facts::facts::<M>(), &key, sets, dialect))
    }

    fn update_binds<M: Keyed>(sets: Vec<(&'static str, Node)>, record: &M) -> Vec<Bind> {
        let key = crate::model::normalize_key_bind::<M>(record.key().to_bind());
        super::update_binds(sets, key)
    }

    #[test]
    fn bumped_matches_the_lock_column_width() {
        let col = || Node::column(Ledger::TABLE, "lock_version");
        assert_eq!(
            bumped(
                crate::facts::facts::<Ledger>(),
                "lock_version",
                &Bind::I64(4)
            ),
            col().binary(BinOp::Add, Node::Bind(Bind::I64(1)))
        );
        assert_eq!(
            bumped(
                crate::facts::facts::<Ledger>(),
                "lock_version",
                &Bind::Null(LogicalType::BigInt)
            ),
            Node::Func(Func::Coalesce, vec![col(), Node::Bind(Bind::I64(0))])
                .binary(BinOp::Add, Node::Bind(Bind::I64(1)))
        );
        assert_eq!(
            bumped(
                crate::facts::facts::<Ledger>(),
                "lock_version",
                &Bind::Null(LogicalType::Integer)
            ),
            Node::Func(Func::Coalesce, vec![col(), Node::Bind(Bind::I32(0))])
                .binary(BinOp::Add, Node::Bind(Bind::I32(1)))
        );
    }

    #[test]
    fn bumped_value_is_what_bumped_leaves() {
        assert_eq!(bumped_value(&Bind::I32(4)), Some(Bind::I32(5)));
        assert_eq!(bumped_value(&Bind::I64(4)), Some(Bind::I64(5)));
        assert_eq!(
            bumped_value(&Bind::Null(LogicalType::BigInt)),
            Some(Bind::I64(1))
        );
        assert_eq!(
            bumped_value(&Bind::Null(LogicalType::Integer)),
            Some(Bind::I32(1))
        );
        assert_eq!(bumped_value(&Bind::I32(i32::MAX)), None);
        assert_eq!(bumped_value(&Bind::I64(i64::MAX)), None);
        assert_eq!(bumped_value(&Bind::Text("1".into())), None);
    }

    #[test]
    fn updated_in_memory_applies_binds_and_the_bump() {
        let bump = Node::column(Ledger::TABLE, "lock_version")
            .binary(BinOp::Add, Node::Bind(Bind::I32(1)));
        let sets = vec![("visits", Node::Bind(Bind::I32(9))), ("lock_version", bump)];
        let Some(row) =
            updated_in_memory::<Ledger>(&ledger(1, 2), &sets, Some(("lock_version", Bind::I32(3))))
        else {
            panic!("bind sets and the lock bump are worked out in memory");
        };
        assert_eq!(
            (row.visits, row.lock_version, row.note.as_str()),
            (9, 3, "n")
        );

        let row = updated_in_memory::<Ledger>(&ledger(1, 2), &sets[..1], None);
        assert_eq!(row.map(|r| (r.visits, r.lock_version)), Some((9, 2)));
    }

    #[test]
    fn updated_in_memory_refuses_what_it_cannot_work_out() {
        let counter =
            Node::column(Ledger::TABLE, "visits").binary(BinOp::Add, Node::Bind(Bind::I32(1)));
        // An expression that is not the lock bump needs the row read back.
        assert!(updated_in_memory::<Ledger>(&ledger(1, 2), &[("visits", counter)], None).is_none());
        // A value the record does not hold as written (a text into an integer) too.
        let text = [("visits", Node::Bind(Bind::Text("x".into())))];
        assert!(updated_in_memory::<Ledger>(&ledger(1, 2), &text, None).is_none());
    }

    #[test]
    fn a_range_set_reads_the_row_back() {
        use crate::pg_value::{PgKind, PgRange};
        let range = PgRange::<i32>::from(3..3).to_bind();
        assert!(
            matches!(&range, Bind::Pg(PgKind::Int4Range, _)),
            "{range:?}"
        );
        assert!(canonicalised_by_the_server(&range));
        assert!(!canonicalised_by_the_server(&Bind::Null(LogicalType::Pg(
            PgKind::Int4Range
        ))));
        assert!(!canonicalised_by_the_server(&Bind::I32(3)));
        let sets = [("note", Node::Bind(range))];
        assert!(updated_in_memory::<Ledger>(&ledger(1, 2), &sets, None).is_none());
    }

    #[test]
    fn kept_decimals_keeps_given_decimals_on_sqlite_only() {
        let price: crate::types::Decimal = "1.10".parse().unwrap_or_default();
        let columns = ["note", "price"];
        let binds = [Bind::Text("n".into()), Bind::Decimal(price)];
        let kept = kept_decimals(&columns, &binds, Dialect::Sqlite);
        assert_eq!(kept, vec![("price", Bind::Decimal(price))]);
        assert!(matches!(&kept[0].1, Bind::Decimal(d) if d.to_string() == "1.10"));
        assert!(kept_decimals(&columns, &binds, Dialect::Postgres).is_empty());
    }

    #[test]
    fn stamp_of_keeps_the_column_type() {
        let now = Timestamp::from_timestamp(1_700_000_000, 0).unwrap_or_default();
        assert_eq!(
            stamp_of(LogicalType::NaiveDateTime, now),
            Bind::NaiveDateTime(now.naive_utc())
        );
        assert_eq!(
            stamp_of(LogicalType::Date, now),
            Bind::Date(now.date_naive())
        );
        assert_eq!(stamp_of(LogicalType::Timestamp, now), now.to_bind());
    }

    #[test]
    fn lock_expected_binds_the_lock_column_width() {
        assert_eq!(
            lock_expected(
                crate::facts::facts::<Ledger>(),
                "lock_version",
                Bind::Null(LogicalType::Integer),
                Some(5)
            ),
            Bind::I32(5)
        );
        assert_eq!(
            lock_expected(
                crate::facts::facts::<Ledger>(),
                "lock_version",
                Bind::Null(LogicalType::Integer),
                Some(0)
            ),
            Bind::Null(LogicalType::Integer)
        );
        assert_eq!(
            lock_expected(
                crate::facts::facts::<Ledger>(),
                "id",
                Bind::Null(LogicalType::Integer),
                Some(5)
            ),
            Bind::I64(5)
        );
    }

    #[test]
    fn scope_condition_of_a_joined_scope_matches_the_single_key() {
        let mut scope = Ledger::query().into_ast();
        scope
            .raw_joins
            .push("JOIN other ON other.id = ledgers.id".to_owned());
        let Some(Node::InQuery { expr, .. }) =
            scope_condition(crate::facts::facts::<Ledger>(), scope)
        else {
            panic!("a joined scope becomes `key IN (SELECT ..)`");
        };
        assert_eq!(*expr, Node::column(Ledger::TABLE, "id"));
    }

    #[test]
    fn saved_of_insert_reports_given_columns_only() {
        let saved = saved_of_insert::<Ledger>(&["note", "visits"], ledger(0, 0));
        let names = changed_names(&saved);
        // A given column holding 0 is a change; a lock column starting at 0 is not.
        assert!(names.contains(&"visits"), "{names:?}");
        assert!(names.contains(&"note"), "{names:?}");
        assert!(!names.contains(&"lock_version"), "{names:?}");
        // The key and the managed timestamps are changes; an ungiven column is not.
        assert!(names.contains(&"id"), "{names:?}");
        assert!(names.contains(&"created_at"), "{names:?}");
        let saved = saved_of_insert::<Ledger>(&["note"], ledger(3, 2));
        let names = changed_names(&saved);
        assert!(!names.contains(&"visits"), "{names:?}");
    }

    /// A scheme no test here encrypts with: the rules below read only which columns are encrypted.
    #[cfg(feature = "encryption")]
    pub struct NoKeys;
    #[cfg(feature = "encryption")]
    impl crate::encryption::Scheme for NoKeys {
        fn encryptor() -> &'static crate::encryption::Encryptor {
            panic!("nothing here encrypts")
        }
    }

    #[cfg(feature = "encryption")]
    #[model(table_name = "write_vaults")]
    pub struct Vault {
        pub id: Id<Vault>,
        pub secret: Option<crate::encryption::Encrypted<NoKeys>>,
        pub note: String,
    }

    #[model(table_name = "write_badges")]
    pub struct Badge {
        pub id: Id<Badge>,
        #[validate(presence, strict)]
        pub code: Option<String>,
    }

    #[cfg(feature = "encryption")]
    fn protected_errors(column: &'static str, protected: bool) -> crate::error::ValidationErrors {
        let vault = Vault {
            id: Id::new(1),
            secret: None,
            note: String::new(),
        };
        let mut sets = vec![(column, Node::Bind(Bind::Text("s".into())))];
        let mut errors = crate::error::ValidationErrors::new();
        let mut check =
            || protected_encryption_rule(&Draft::updating(&vault, &mut sets).__core, &mut errors);
        if protected {
            crate::encryption_context::protecting_encrypted_data_sync(check);
        } else {
            check();
        }
        errors
    }

    #[cfg(feature = "encryption")]
    #[test]
    fn protected_mode_refuses_only_an_encrypted_column() {
        assert!(!protected_errors("secret", true).is_empty());
        assert!(protected_errors("note", true).is_empty());
        assert!(protected_errors("secret", false).is_empty());
    }

    #[cfg(feature = "encryption")]
    #[test]
    fn a_plain_write_has_no_validation_to_run() {
        let mut note = vec![("note", Bind::Text("n".into()))];
        assert!(!steps::validates::<Vault>());
        assert!(plain_validation(&Draft::<Vault>::creating(&mut note).__core).is_ok());
        let mut secret = vec![("secret", Bind::Text("s".into()))];
        assert!(crate::encryption_context::protecting_encrypted_data_sync(
            || plain_validation(&Draft::<Vault>::creating(&mut secret).__core).is_err()
        ));
    }

    #[test]
    fn a_strict_rule_fails_validation() {
        assert!(validate_new_rules::<Badge>(&[]).is_err());
        assert!(validate_new::<Badge>(&[]).is_err());
        let code = [("code", Bind::Text("c".into()))];
        assert!(validate_new_rules::<Badge>(&code).is_ok());
        assert!(validate_new::<Badge>(&code).is_ok());
    }

    #[cfg(feature = "encryption")]
    #[tokio::test]
    async fn bulk_inserts_share_a_transaction_only_when_several() -> Result<()> {
        let db = Db::connect("sqlite::memory:").await?;
        assert!(!listens(&Erased::new(&db)));
        crate::raw::execute(
            "CREATE TABLE write_vaults (id INTEGER PRIMARY KEY, secret TEXT, note TEXT NOT NULL)",
        )
        .run()
        .on(&db)
        .await?;
        // Statements carry their transaction's id while a transaction hook is set.
        db.on_transaction(|_| {});
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&seen);
        db.on_statement(move |event| {
            if event.sql().starts_with("INSERT") {
                log.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(event.transaction().is_some());
            }
        });
        // A runtime callback is settled after the write.
        db.set_callback::<Ledger>(
            crate::exec::CallbackPhase::AfterCommit,
            "t",
            None,
            |_, _| {},
        );
        assert!(listens(&Erased::new(&db)));
        let ast = |id: i64| InsertAst {
            table: "write_vaults",
            columns: vec!["id", "note"],
            rows: crate::ast::InsertRows::one(vec![Bind::I64(id), Bind::Text("n".into())]),
            conflict: None,
            returning: vec!["id"],
            returning_exprs: Vec::new(),
        };
        let label = (Vault::NAME, crate::ast::StatementKind::Create);
        let id = |row: &crate::driver::Row| row.get_i64(0);
        assert_eq!(
            fetch_asts(vec![ast(1)], &db, label, Names::listed, id).await?,
            [Some(1)]
        );
        assert_eq!(
            fetch_asts(vec![ast(2), ast(3)], &db, label, Names::listed, id).await?,
            [Some(2), Some(3)]
        );
        let insert = (Vault::NAME, crate::ast::StatementKind::Create);
        assert_eq!(run_asts(vec![ast(4)], &db, insert).await?, 1);
        assert_eq!(run_asts(vec![ast(5), ast(6)], &db, insert).await?, 2);
        let seen = seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert_eq!(seen, [false, true, true, false, true, true]);
        Ok(())
    }

    fn eq(table: &'static str, column: &'static str, bind: Bind) -> Node {
        Node::column(table, column).binary(BinOp::Eq, Node::Bind(bind))
    }

    fn and(left: Node, right: Node) -> Node {
        left.binary(BinOp::And, right)
    }

    #[test]
    fn equalities_take_only_this_tables_pins() {
        let filter = and(
            and(
                eq(Ledger::TABLE, "visits", Bind::I32(3)),
                eq("elsewhere", "lock_version", Bind::I32(9)),
            ),
            and(
                Node::IsNull(Box::new(Node::column(Ledger::TABLE, "note"))),
                Node::IsNull(Box::new(Node::column("elsewhere", "lock_version"))),
            ),
        );
        assert_eq!(
            equalities::<Ledger>(filter),
            [
                ("visits", Bind::I32(3)),
                ("note", Bind::Null(LogicalType::Text)),
            ]
        );
    }

    #[test]
    fn in_lists_take_only_this_tables_positive_lists() {
        let list = |table: &'static str, column: &'static str, negated: bool| Node::In {
            expr: Box::new(Node::column(table, column)),
            list: vec![
                Node::Bind(Bind::I32(1)),
                Node::column(Ledger::TABLE, "visits"),
                Node::Bind(Bind::I32(2)),
            ],
            negated,
        };
        let filter = and(
            and(
                list(Ledger::TABLE, "visits", false),
                list("elsewhere", "note", false),
            ),
            and(
                list(Ledger::TABLE, "note", true),
                Node::In {
                    expr: Box::new(Node::column(Ledger::TABLE, "note")),
                    list: vec![Node::Bind(Bind::Text("a".into()))],
                    negated: false,
                },
            ),
        );
        assert_eq!(
            in_lists::<Ledger>(filter),
            [
                ("visits", vec![Bind::I32(1), Bind::I32(2)]),
                ("note", vec![Bind::Text("a".into())]),
            ]
        );
        assert!(in_lists::<Ledger>(list(Ledger::TABLE, "nope", false)).is_empty());
    }

    fn mine(q: crate::query::Query<Memo>) -> crate::query::Query<Memo> {
        q.filter(Memo::owner.eq("me"))
    }

    #[model(table_name = "write_memos", default_scope = mine)]
    pub struct Memo {
        pub id: Id<Memo>,
        pub owner: String,
    }

    #[test]
    fn a_scoped_create_starts_from_the_scope() {
        let mut given = Vec::new();
        scope_defaults::<Memo>(&mut given);
        assert_eq!(given, [("owner", Bind::Text("me".into()))]);
        let mut given = vec![("owner", Bind::Text("you".into()))];
        scope_defaults::<Memo>(&mut given);
        assert_eq!(given, [("owner", Bind::Text("you".into()))]);
        let mut given = Vec::new();
        scope_defaults::<Ledger>(&mut given);
        assert!(given.is_empty());
    }

    #[model(table_name = "write_spans")]
    pub struct Span {
        pub id: Id<Span>,
        #[allow(
            clippy::struct_field_names,
            reason = "field name is the SQL-facing name"
        )]
        pub span: crate::pg_value::PgRange<i32>,
        pub spans: Vec<crate::pg_value::PgRange<i32>>,
        pub host: crate::pg_value::Inet,
    }

    #[test]
    fn a_range_update_reads_its_row_back() {
        use crate::pg_value::{Inet, PgRange};
        let record = Span {
            id: Id::new(1),
            span: PgRange::from(1..5),
            spans: vec![PgRange::from(1..5)],
            host: Inet {
                addr: std::net::Ipv4Addr::LOCALHOST.into(),
                prefix: 32,
            },
        };
        let set = |column: &'static str, bind: Bind| [(column, Node::Bind(bind))];
        // The server stores `[1,5]` as `[1,6)`: the record cannot know that, so the update
        // reads the row back, for a range and for an array of ranges.
        let range = set("span", PgRange::from(1..=5).to_bind());
        assert!(updated_in_memory::<Span>(&record, &range, None).is_none());
        let ranges = set("spans", vec![PgRange::from(1..=5)].to_bind());
        assert!(updated_in_memory::<Span>(&record, &ranges, None).is_none());
        // Another PostgreSQL value is stored as sent: worked out in memory.
        let host = Inet {
            addr: std::net::Ipv4Addr::new(10, 0, 0, 1).into(),
            prefix: 32,
        };
        let row = updated_in_memory::<Span>(&record, &set("host", host.to_bind()), None);
        assert_eq!(row.map(|r| r.host), Some(host));
    }

    #[model(table_name = "kill_plain_rows")]
    pub struct KillPlain {
        pub id: Id<KillPlain>,
        pub note: String,
        pub visits: i32,
    }

    fn kill_sets(columns: &[&'static str]) -> Vec<(&'static str, Node)> {
        columns
            .iter()
            .map(|c| (*c, Node::Bind(Bind::I32(1))))
            .collect()
    }

    fn kill_plain() -> KillPlain {
        KillPlain {
            id: Id::new(1),
            note: "n".to_owned(),
            visits: 2,
        }
    }

    #[test]
    fn kill_static_update_takes_exactly_the_text_columns() {
        let sql = KillPlain::__static_sql().expect("a plain model has compile-time text");
        let columns = sql.columns(StaticKind::Update);
        assert_eq!(columns, ["note", "visits"]);
        let record = kill_plain();
        let fast = static_update::<KillPlain>(&record, &kill_sets(columns));
        assert!(fast.is_some_and(|f| std::ptr::eq(f, sql)));
        // fewer sets than columns: a prefix of the columns is not the text's shape
        assert!(static_update::<KillPlain>(&record, &kill_sets(&columns[..1])).is_none());
        // as many sets as columns, under other names
        assert!(static_update::<KillPlain>(&record, &kill_sets(&["visits", "note"])).is_none());
        assert!(static_update::<KillPlain>(&record, &kill_sets(&["note", "other"])).is_none());
        // a bind the renderer casts is not sent from the text
        let mut sets = kill_sets(columns);
        sets[0].1 = Node::Bind(Bind::Array(crate::types::Element::Integer, Vec::new()));
        assert!(static_update::<KillPlain>(&record, &sets).is_none());
    }

    #[test]
    fn kill_static_update_refuses_a_lock_version_model() {
        let sql = Ledger::__static_sql().expect("a lock-version model has compile-time text");
        let columns = sql.columns(StaticKind::Update);
        let sets = kill_sets(columns);
        assert!(static_update::<Ledger>(&ledger(1, 2), &sets).is_none());
    }

    // ---- touch and counter statements, over SQLite --------------------------------------------

    #[model(table_name = "kill_cats")]
    pub struct KillCat {
        pub id: Id<KillCat>,
        pub name: String,
        #[column(default)]
        pub items_count: i32,
        pub updated_at: Timestamp,
        pub pinned_at: Option<Timestamp>,
        #[lock_version]
        pub lock_version: i32,
    }

    #[model(table_name = "kill_hooked", callbacks)]
    pub struct KillHooked {
        pub id: Id<KillHooked>,
        pub name: String,
        pub updated_at: Timestamp,
    }

    impl Callbacks for KillHooked {
        fn callbacks(_chain: &mut Chain<Self>) {}
    }

    #[model(table_name = "kill_leaves")]
    #[belongs_to(cat: KillCat, foreign_key = cat_id, touch)]
    pub struct KillLeaf {
        pub id: Id<KillLeaf>,
        pub cat_id: Option<Id<KillCat>>,
        pub updated_at: Timestamp,
    }

    #[model(table_name = "kill_bare")]
    pub struct KillBare {
        pub id: Id<KillBare>,
        pub name: String,
    }

    /// An in-memory database with the `kill_*` tables, and a log of the statements it runs.
    struct KillDb {
        db: Db,
        seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl KillDb {
        async fn new() -> Result<Self> {
            let db = Db::connect("sqlite::memory:").await?;
            for ddl in [
                "CREATE TABLE kill_cats (id INTEGER PRIMARY KEY, name TEXT NOT NULL, \
                 items_count INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL, \
                 pinned_at TEXT, lock_version INTEGER NOT NULL DEFAULT 0)",
                "CREATE TABLE kill_hooked (id INTEGER PRIMARY KEY, name TEXT NOT NULL, \
                 updated_at TEXT NOT NULL)",
                "CREATE TABLE kill_leaves (id INTEGER PRIMARY KEY, cat_id INTEGER, \
                 updated_at TEXT NOT NULL)",
                "CREATE TABLE kill_bare (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
                "CREATE UNIQUE INDEX kill_cats_name_count ON kill_cats (name, items_count)",
                "CREATE UNIQUE INDEX kill_hooked_name ON kill_hooked (name)",
            ] {
                crate::raw::execute(ddl).run().on(&db).await?;
            }
            let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let log = std::sync::Arc::clone(&seen);
            db.on_statement(move |event| {
                log.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(event.sql().to_owned());
            });
            Ok(Self { db, seen })
        }

        /// The statements starting with `prefix` since the last call.
        fn take(&self, prefix: &str) -> Vec<String> {
            std::mem::take(
                &mut *self
                    .seen
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            )
            .into_iter()
            .filter(|sql| sql.starts_with(prefix))
            .collect()
        }

        async fn cat(&self, name: &str) -> Result<KillCat> {
            let cat = KillCat::new()
                .set(KillCat::name, name)
                .create()
                .on(&self.db)
                .await?;
            self.take("");
            Ok(cat)
        }
    }

    const KILL_CAT_UPDATE: &str = "UPDATE \"kill_cats\"";

    #[tokio::test]
    async fn kill_touch_parent_on_stamps_each_parent_once() -> Result<()> {
        let k = KillDb::new().await?;
        let a = k.cat("a").await?;
        let b = k.cat("b").await?;
        touch_parent_on::<KillCat, String, _>("name", None, Some("a".into()), None, &k.db).await?;
        let sent = k.take(KILL_CAT_UPDATE);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("updated_at") && sent[0].contains("lock_version"));
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.lock_version, 1);
        assert_eq!(KillCat::find(b.id).on(&k.db).await?.lock_version, 0);
        // the reference moved: both the new and the old parent are stamped
        touch_parent_on::<KillCat, String, _>(
            "name",
            None,
            Some("a".into()),
            Some("b".into()),
            &k.db,
        )
        .await?;
        assert_eq!(k.take(KILL_CAT_UPDATE).len(), 2);
        assert_eq!(KillCat::find(b.id).on(&k.db).await?.lock_version, 1);
        // the same key twice is one parent, not two stamps
        touch_parent_on::<KillCat, String, _>(
            "name",
            None,
            Some("a".into()),
            Some("a".into()),
            &k.db,
        )
        .await?;
        assert_eq!(k.take(KILL_CAT_UPDATE).len(), 1);
        // no key, no statement
        touch_parent_on::<KillCat, String, _>("name", None, None, None, &k.db).await?;
        assert!(k.take("UPDATE").is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn kill_touch_parent_stamps_the_key() -> Result<()> {
        let k = KillDb::new().await?;
        let a = k.cat("a").await?;
        touch_parent::<KillCat, _>(None, Some(a.id), None, &k.db).await?;
        assert_eq!(k.take(KILL_CAT_UPDATE).len(), 1);
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.lock_version, 1);
        // a parent this transaction deleted is not stamped, when its queued touch is sent
        k.db.transaction(async |tx| {
            KillCat::find(a.id).on(tx).await?.destroy().on(tx).await?;
            touch_parent::<KillCat, _>(None, Some(a.id), None, tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert!(k.take(KILL_CAT_UPDATE).is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn kill_queued_touches_send_the_union_of_their_columns() -> Result<()> {
        let k = KillDb::new().await?;
        let cat = k.cat("a").await?;
        k.db.transaction(async |tx| {
            touch_parent_cols::<KillCat, _>(&["pinned_at"], None, Some(cat.id), None, tx).await?;
            touch_parent::<KillCat, _>(None, Some(cat.id), None, tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        let sent = k.take(KILL_CAT_UPDATE);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(
            sent[0].contains("pinned_at") && sent[0].contains("updated_at"),
            "{}",
            sent[0]
        );
        Ok(())
    }

    #[tokio::test]
    async fn kill_no_touching_and_a_model_without_stamps_send_nothing() -> Result<()> {
        let k = KillDb::new().await?;
        k.cat("a").await?;
        let quiet = k.db.no_touching::<KillCat>();
        touch_parent_on::<KillCat, String, _>("name", None, Some("a".into()), None, &quiet).await?;
        assert!(k.take("UPDATE").is_empty());
        // a model with no `updated_at` has nothing to stamp
        KillBare::new()
            .set(KillBare::name, "x")
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        touch_parent_on::<KillBare, String, _>("name", None, Some("x".into()), None, &k.db).await?;
        assert!(k.take("UPDATE").is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn kill_queued_touches_merge_unless_the_parent_listens() -> Result<()> {
        let k = KillDb::new().await?;
        let cat = k.cat("a").await?;
        // a plain parent touched twice in a transaction: one statement at its end
        k.db.transaction(async |tx| {
            touch_parent::<KillCat, _>(None, Some(cat.id), None, tx).await?;
            touch_parent::<KillCat, _>(None, Some(cat.id), None, tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(k.take(KILL_CAT_UPDATE).len(), 1);
        // a parent with callbacks is touched at once, each time
        let hooked = KillHooked::new()
            .set(KillHooked::name, "h")
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        k.db.transaction(async |tx| {
            touch_parent::<KillHooked, _>(None, Some(hooked.id), None, tx).await?;
            touch_parent::<KillHooked, _>(None, Some(hooked.id), None, tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(k.take("UPDATE \"kill_hooked\"").len(), 2);
        // a parent with its own touch relations is touched at once too
        let leaf = KillLeaf::new()
            .set(KillLeaf::cat_id, cat.id)
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        k.db.transaction(async |tx| {
            touch_parent::<KillLeaf, _>(None, Some(leaf.id), None, tx).await?;
            touch_parent::<KillLeaf, _>(None, Some(leaf.id), None, tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(k.take("UPDATE \"kill_leaves\"").len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn kill_counters_move_one_parent_by_a_named_column() -> Result<()> {
        let k = KillDb::new().await?;
        let a = k.cat("a").await?;
        let b = k.cat("b").await?;
        count_parent_on::<KillCat, String, _>("items_count", "name", Some("a".into()), 2, &k.db)
            .await?;
        let sent = k.take(KILL_CAT_UPDATE);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(!sent[0].contains("updated_at"), "{}", sent[0]);
        let a = KillCat::find(a.id).on(&k.db).await?;
        assert_eq!((a.items_count, a.lock_version), (2, 1));
        assert_eq!(KillCat::find(b.id).on(&k.db).await?.items_count, 0);
        count_parent_on::<KillCat, String, _>("items_count", "name", Some("a".into()), -1, &k.db)
            .await?;
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.items_count, 1);
        k.take("");
        count_parent_on::<KillCat, String, _>("items_count", "name", None, 1, &k.db).await?;
        assert!(k.take("UPDATE").is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn kill_counter_and_touch_are_one_statement() -> Result<()> {
        let k = KillDb::new().await?;
        let a = k.cat("a").await?;
        count_parent_on_touch::<KillCat, String, _>(
            "items_count",
            "name",
            Some("a".into()),
            1,
            &[],
            &k.db,
        )
        .await?;
        let sent = k.take(KILL_CAT_UPDATE);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("updated_at"), "{}", sent[0]);
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.items_count, 1);
        // no_touching leaves the stamps out and still counts
        let quiet = k.db.no_touching::<KillCat>();
        count_parent_on_touch::<KillCat, String, _>(
            "items_count",
            "name",
            Some("a".into()),
            1,
            &[],
            &quiet,
        )
        .await?;
        let sent = k.take(KILL_CAT_UPDATE);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(!sent[0].contains("updated_at"), "{}", sent[0]);
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.items_count, 2);
        // a model with no stamp column asked for no extra column leaves the stamps out
        count_parent_touch::<KillCat, _>("items_count", Some(a.id), 1, &["updated_at"], &k.db)
            .await?;
        assert_eq!(KillCat::find(a.id).on(&k.db).await?.items_count, 3);
        Ok(())
    }

    #[tokio::test]
    async fn kill_a_belongs_to_with_touch_stamps_through_the_record() -> Result<()> {
        let k = KillDb::new().await?;
        let cat = k.cat("a").await?;
        let leaf = KillLeaf::new()
            .set(KillLeaf::cat_id, cat.id)
            .create()
            .on(&k.db)
            .await?;
        assert_eq!(KillCat::find(cat.id).on(&k.db).await?.lock_version, 1);
        leaf.touch().on(&k.db).await?;
        assert_eq!(KillCat::find(cat.id).on(&k.db).await?.lock_version, 2);
        Ok(())
    }

    // ---- statement text selection ------------------------------------------------------------

    #[model(table_name = "kill_qc", query_constraints = (blog_id, id))]
    pub struct KillQc {
        pub id: Id<KillQc>,
        pub blog_id: Option<i32>,
        pub body: String,
    }

    #[model(table_name = "kill_all_queries", default_scope_all_queries = |q| q.filter(KillAll::owner.eq("me")))]
    pub struct KillAll {
        pub id: Id<KillAll>,
        pub owner: String,
        pub note: String,
    }

    fn kill_label(model: &'static str, kind: crate::ast::StatementKind, retry: bool) -> Statement {
        Statement {
            label: Some(crate::ast::Label::with_retry(model, kind, retry)),
            ..Statement::new("SELECT 1", Vec::new())
        }
    }

    #[test]
    fn kill_labelled_keeps_only_a_label_that_matches_in_full() {
        use crate::ast::StatementKind::{Create, Update};
        let of = |statement: Statement| {
            statement
                .label
                .map(|label| (label.model, label.kind, label.retryable))
        };
        let want = Some((KillCat::NAME, Create, true));
        for (model, kind, retry) in [
            (KillCat::NAME, Create, true),
            ("Other", Create, true),
            (KillCat::NAME, Update, true),
            (KillCat::NAME, Create, false),
        ] {
            assert_eq!(
                of(labelled(
                    crate::facts::facts::<KillCat>(),
                    kill_label(model, kind, retry),
                    Create
                )),
                want,
                "{model} {kind:?} {retry}"
            );
        }
        let bare = Statement::new("SELECT 1", Vec::new());
        assert_eq!(
            of(labelled(crate::facts::facts::<KillCat>(), bare, Create)),
            want
        );
    }

    #[tokio::test]
    async fn kill_a_unique_index_covers_only_columns_the_rule_names() -> Result<()> {
        let k = KillDb::new().await?;
        let spec = |column| crate::validate::UniqueSpec {
            column,
            scope: &[],
            case_insensitive: false,
            case_option: false,
            allow_null: false,
            conditions: None,
            rows: None,
        };
        // `(name, items_count)` is unique, but a rule on `name` alone is not covered by it
        assert!(!covered_by_unique_index::<KillCat, _>(&k.db, &spec("name")).await?);
        let scope = ["items_count"];
        let both = crate::validate::UniqueSpec {
            scope: &scope,
            ..spec("name")
        };
        assert!(covered_by_unique_index::<KillCat, _>(&k.db, &both).await?);
        // `(name)` is unique: a rule on `name` is covered
        assert!(covered_by_unique_index::<KillHooked, _>(&k.db, &spec("name")).await?);
        assert!(!covered_by_unique_index::<KillBare, _>(&k.db, &spec("name")).await?);
        Ok(())
    }

    #[test]
    fn kill_update_binds_are_the_set_values_then_the_key() {
        let sets = vec![
            ("note", Node::Bind(Bind::Text("x".into()))),
            ("visits", Node::Bind(Bind::I32(5))),
        ];
        assert_eq!(
            update_binds::<KillPlain>(sets, &kill_plain()),
            [Bind::Text("x".into()), Bind::I32(5), Bind::I64(1)]
        );
        // a set that is not a bind has none to send
        let sets = vec![
            ("visits", Node::column(KillPlain::TABLE, "visits")),
            ("note", Node::Bind(Bind::Text("y".into()))),
        ];
        assert_eq!(
            update_binds::<KillPlain>(sets, &kill_plain()),
            [Bind::Text("y".into()), Bind::I64(1)]
        );
    }

    #[test]
    fn kill_partial_update_is_for_plain_binds_on_a_plain_key() {
        let one = |name: &'static str| vec![(name, Node::Bind(Bind::I32(1)))];
        let lookup = |record: &KillPlain, sets: &[(&'static str, Node)]| {
            partial_update::<KillPlain>(record, sets, Dialect::Sqlite).is_some()
        };
        assert!(lookup(&kill_plain(), &one("note")));
        assert!(lookup(&kill_plain(), &one("visits")));
        // a bind the renderer casts, a computed set, and a column that is not the model's
        let array = vec![(
            "note",
            Node::Bind(Bind::Array(crate::types::Element::Integer, Vec::new())),
        )];
        assert!(!lookup(&kill_plain(), &array));
        let computed = vec![("visits", Node::column(KillPlain::TABLE, "visits"))];
        assert!(!lookup(&kill_plain(), &computed));
        assert!(!lookup(&kill_plain(), &one("nope")));
        // a lock version, an `all_queries` scope and `query_constraints` each take the AST
        assert!(partial_update::<Ledger>(&ledger(1, 2), &one("visits"), Dialect::Sqlite).is_none());
        let scoped = KillAll {
            id: Id::new(1),
            owner: "me".to_owned(),
            note: "n".to_owned(),
        };
        assert!(partial_update::<KillAll>(&scoped, &one("note"), Dialect::Sqlite).is_none());
        let qc = KillQc {
            id: Id::new(1),
            blog_id: Some(2),
            body: "b".to_owned(),
        };
        assert!(partial_update::<KillQc>(&qc, &one("body"), Dialect::Sqlite).is_none());
    }

    #[test]
    fn kill_static_update_refuses_an_all_queries_scope() {
        let scoped = KillAll {
            id: Id::new(1),
            owner: "me".to_owned(),
            note: "n".to_owned(),
        };
        let columns = ["owner", "note"];
        assert!(static_update::<KillAll>(&scoped, &kill_sets(&columns)).is_none());
        let qc = KillQc {
            id: Id::new(1),
            blog_id: Some(2),
            body: "b".to_owned(),
        };
        assert!(static_update::<KillQc>(&qc, &kill_sets(&["blog_id", "body"])).is_none());
    }

    #[test]
    fn kill_a_dependent_write_refuses_a_pending_or_joining_scope() {
        let writable = crate::load::HopScope::default();
        assert!(scope_writable(&writable, Dialect::Sqlite).is_ok());
        let pending = crate::load::HopScope {
            pending: Some("a pending scope"),
            ..Default::default()
        };
        assert!(matches!(
            scope_writable(&pending, Dialect::Sqlite),
            Err(Error::Unsupported {
                feature: "a pending scope",
                ..
            })
        ));
        let joins = crate::load::HopScope {
            joins: vec![crate::ast::plain_join("t", Node::Bind(Bind::Bool(true)))],
            ..Default::default()
        };
        assert!(matches!(
            scope_writable(&joins, Dialect::Sqlite),
            Err(Error::Unsupported {
                feature: crate::load::WRITE_SCOPE_JOINS,
                ..
            })
        ));
        let text = crate::load::HopScope {
            raw_joins: vec!["JOIN t ON true".to_owned()],
            ..Default::default()
        };
        assert!(scope_writable(&text, Dialect::Sqlite).is_err());
        let limited = crate::load::HopScope {
            limit: Some(1),
            ..Default::default()
        };
        assert!(scope_writable(&limited, Dialect::Sqlite).is_err());
    }

    fn kill_text_state(kind: StaticKind, dialect: Dialect) -> &'static str {
        let sql = KillPlain::__static_sql().expect("a plain model has compile-time text");
        match sql.prepared(kind, dialect) {
            Prepared::Ready(_) => "ready",
            Prepared::Refused => "refused",
            Prepared::Unchecked => "unchecked",
        }
    }

    #[tokio::test]
    async fn kill_the_first_full_write_checks_the_compile_time_text() -> Result<()> {
        let db = Db::connect("sqlite::memory:").await?;
        crate::raw::execute(
            "CREATE TABLE kill_plain_rows (id INTEGER PRIMARY KEY, note TEXT NOT NULL, \
             visits INTEGER NOT NULL)",
        )
        .run()
        .on(&db)
        .await?;
        assert_eq!(
            kill_text_state(StaticKind::Insert, Dialect::Sqlite),
            "unchecked"
        );
        assert_eq!(
            kill_text_state(StaticKind::Update, Dialect::Sqlite),
            "unchecked"
        );
        let row = KillPlain::new()
            .set(KillPlain::note, "a")
            .set(KillPlain::visits, 1)
            .create()
            .on(&db)
            .await?;
        assert_eq!(
            kill_text_state(StaticKind::Insert, Dialect::Sqlite),
            "ready"
        );
        // the full text covers the insert: no cached shape is kept beside it
        let insert = shapes::shape(
            crate::facts::facts::<KillPlain>(),
            shapes::Write::Insert,
            Dialect::Sqlite,
            ["note", "visits"],
        );
        assert!(matches!(
            insert.map(|s| s.lookup()),
            Some(shapes::Lookup::Miss)
        ));
        // one column changed: the cached shape of a partial update, not the full text
        let row = row
            .change()
            .set(KillPlain::note, "b")
            .update()
            .on(&db)
            .await?;
        assert_eq!(
            kill_text_state(StaticKind::Update, Dialect::Sqlite),
            "unchecked"
        );
        let shape = shapes::shape(
            crate::facts::facts::<KillPlain>(),
            shapes::Write::Update,
            Dialect::Sqlite,
            ["note"],
        );
        assert!(matches!(
            shape.map(|s| s.lookup()),
            Some(shapes::Lookup::Hit(_))
        ));
        // every column changed: the full text
        row.change()
            .set(KillPlain::note, "c")
            .set(KillPlain::visits, 2)
            .update()
            .on(&db)
            .await?;
        assert_eq!(
            kill_text_state(StaticKind::Update, Dialect::Sqlite),
            "ready"
        );
        Ok(())
    }

    #[model(table_name = "kill_totals")]
    pub struct KillTotal {
        pub id: Id<KillTotal>,
        pub price: i64,
        pub qty: i64,
        #[column(generated)]
        pub total: Option<i64>,
    }

    async fn kill_generated_total(url: &str, ddl: &str) -> Result<Option<i64>> {
        let db = Db::connect(url).await?;
        crate::raw::execute("DROP TABLE IF EXISTS kill_totals")
            .run()
            .on(&db)
            .await?;
        crate::raw::execute(ddl).run().on(&db).await?;
        let created = KillTotal::new()
            .set(KillTotal::price, 3)
            .set(KillTotal::qty, 4)
            .create()
            .on(&db)
            .await?;
        // reading the row back always gives the computed value
        assert_eq!(KillTotal::find(created.id).on(&db).await?.total, Some(12));
        Ok(created.total)
    }

    #[tokio::test]
    async fn kill_a_generated_column_is_read_back_by_postgres_only() -> Result<()> {
        // SQLite leaves a generated column unset in the record an insert returns
        let sqlite = kill_generated_total(
            "sqlite::memory:",
            "CREATE TABLE kill_totals (id INTEGER PRIMARY KEY, price INTEGER NOT NULL, \
             qty INTEGER NOT NULL, total INTEGER GENERATED ALWAYS AS (price * qty) STORED)",
        )
        .await?;
        assert_eq!(sqlite, None);
        if let Ok(url) = std::env::var("ORM_PG_URL") {
            let pg = kill_generated_total(
                &url,
                "CREATE TABLE kill_totals (id bigserial PRIMARY KEY, price bigint NOT NULL, \
                 qty bigint NOT NULL, total bigint GENERATED ALWAYS AS (price * qty) STORED)",
            )
            .await?;
            assert_eq!(pg, Some(12));
        }
        Ok(())
    }

    // ---- has_one touch, dependent writes and a nullable counter ------------------------------

    #[model(table_name = "kill_owners")]
    #[has_one(badge: KillBadge, foreign_key = owner_id, dependent = nullify, touch)]
    #[has_many(tags: KillTag, foreign_key = owner_id, dependent = nullify)]
    pub struct KillOwner {
        pub id: Id<KillOwner>,
        pub name: String,
    }

    #[model(table_name = "kill_badges")]
    pub struct KillBadge {
        pub id: Id<KillBadge>,
        pub owner_id: Option<Id<KillOwner>>,
        pub updated_at: Timestamp,
    }

    #[model(table_name = "kill_tags")]
    pub struct KillTag {
        pub id: Id<KillTag>,
        pub owner_id: Option<Id<KillOwner>>,
    }

    #[model(table_name = "kill_tallies")]
    pub struct KillTally {
        pub id: Id<KillTally>,
        pub hits: Option<i32>,
        pub updated_at: Timestamp,
    }

    async fn kill_owners_db() -> Result<KillDb> {
        let k = KillDb::new().await?;
        for ddl in [
            "CREATE TABLE kill_owners (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            "CREATE TABLE kill_badges (id INTEGER PRIMARY KEY, owner_id INTEGER, \
             updated_at TEXT NOT NULL)",
            "CREATE TABLE kill_tags (id INTEGER PRIMARY KEY, owner_id INTEGER)",
            "CREATE TABLE kill_tallies (id INTEGER PRIMARY KEY, hits INTEGER, \
             updated_at TEXT NOT NULL)",
        ] {
            crate::raw::execute(ddl).run().on(&k.db).await?;
        }
        Ok(k)
    }

    #[tokio::test]
    async fn kill_a_has_one_touch_stamps_the_owned_row() -> Result<()> {
        let k = kill_owners_db().await?;
        let owner = KillOwner::new()
            .set(KillOwner::name, "a")
            .create()
            .on(&k.db)
            .await?;
        // no owned row: nothing to stamp, whatever the statement count
        owner
            .change()
            .set(KillOwner::name, "b")
            .update()
            .on(&k.db)
            .await?;
        KillBadge::new()
            .set(KillBadge::owner_id, owner.id)
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        touch_children::<kill_owner::badge, _>(&owner, &k.db).await?;
        let sent = k.take("UPDATE \"kill_badges\"");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("updated_at"), "{}", sent[0]);
        Ok(())
    }

    #[tokio::test]
    async fn kill_a_nullify_acts_on_a_has_one_only_when_there_is_one() -> Result<()> {
        let k = kill_owners_db().await?;
        let alone = KillOwner::new()
            .set(KillOwner::name, "a")
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        run_dependent::<kill_owner::badge, _>(Dependent::Nullify, &alone, &k.db).await?;
        assert!(k.take("UPDATE \"kill_badges\"").is_empty());
        // a has_many sends its one statement whatever is there
        run_dependent::<kill_owner::tags, _>(Dependent::Nullify, &alone, &k.db).await?;
        assert_eq!(k.take("UPDATE \"kill_tags\"").len(), 1);

        let owner = KillOwner::new()
            .set(KillOwner::name, "b")
            .create()
            .on(&k.db)
            .await?;
        let badge = KillBadge::new()
            .set(KillBadge::owner_id, owner.id)
            .create()
            .on(&k.db)
            .await?;
        k.take("");
        run_dependent::<kill_owner::badge, _>(Dependent::Nullify, &owner, &k.db).await?;
        assert_eq!(k.take("UPDATE \"kill_badges\"").len(), 1);
        assert_eq!(KillBadge::find(badge.id).on(&k.db).await?.owner_id, None);
        Ok(())
    }

    #[tokio::test]
    async fn kill_a_counter_starts_from_a_null_column() -> Result<()> {
        let k = kill_owners_db().await?;
        let row = KillTally::new().create().on(&k.db).await?;
        count_parent::<KillTally, _>("hits", Some(row.id), 1, &k.db).await?;
        assert_eq!(KillTally::find(row.id).on(&k.db).await?.hits, Some(1));
        count_parent::<KillTally, _>("hits", Some(row.id), 2, &k.db).await?;
        count_parent::<KillTally, _>("hits", Some(row.id), -1, &k.db).await?;
        assert_eq!(KillTally::find(row.id).on(&k.db).await?.hits, Some(2));
        let fresh = KillTally::new().create().on(&k.db).await?;
        count_parent_touch::<KillTally, _>("hits", Some(fresh.id), -1, &[], &k.db).await?;
        assert_eq!(KillTally::find(fresh.id).on(&k.db).await?.hits, Some(-1));
        Ok(())
    }
}
