//! `in_batches` (Rails `Relation#in_batches`): walk a query in key order, `of` rows at a
//! time, and hand each batch over as a *relation* (a [`Batch`]) that an `UPDATE` or `DELETE`
//! can be run on without loading the rows.
//!
//! The statements are Rails' own. An unconstrained query batches by *range*: one
//! `SELECT key … ORDER BY key LIMIT 1 OFFSET of-1` finds the last key of the batch, and the
//! batch relation is `key > previous AND key <= last`. A constrained query (or one that opts
//! out with `use_ranges(false)`) plucks the keys and the batch relation is `key IN (..)`;
//! `load(true)` loads the rows instead and the batch carries them.
//!
//! Rails' `BatchEnumerator` is an `Enumerator`; Rust has no lazy async iterator, so the
//! terminal verbs are `each`, `each_record`, `first`, `take`, `collect`, and the bulk writes.

use crate::ast::{BinOp, Node, OrderAst, SelectAst};
use crate::error::{Error, Result};
use crate::exec::{Executor, Suits};
use crate::load::LoadSet;
use crate::model::Column;
use crate::model::{Keyed, Record, Writable};
use crate::query::{fetch_models, Query};
use crate::types::{CompositeKey, SqlType, Timestamp};
use crate::write::{Changes, ManyRows};
use std::marker::PhantomData;

/// The message Rails raises when a query with an order is batched and the order would be
/// ignored.
const ORDER_IGNORED: &str =
    "Scoped order is ignored, use :cursor with :order to configure custom order.";

/// A batch walk drops the query's own order: fail when asked to (`error_on_ignore`), else
/// log a warning (Rails `act_on_ignored_order`).
pub fn act_on_ignored_order(error_on_ignore: bool) -> Result<()> {
    if error_on_ignore {
        return Err(Error::Configuration(ORDER_IGNORED.to_owned()));
    }
    tracing::warn!(target: "loco_orm::batches", "{ORDER_IGNORED}");
    Ok(())
}

/// Which way the key is walked (Rails' `order: :asc | :desc`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BatchOrder {
    /// Smallest key first (the default).
    #[default]
    Asc,
    /// Largest key first.
    Desc,
}

/// One batch of [`Query::in_batches`]: a relation selecting exactly the batch's rows, and
/// the rows themselves when the batch was loaded (`load(true)`).
#[derive(Clone)]
pub struct Batch<M: Keyed> {
    relation: Query<M>,
    rows: Option<Vec<M>>,
    len: u64,
}

#[allow(clippy::missing_fields_in_debug, reason = "identifying fields only")]
impl<M: Keyed> std::fmt::Debug for Batch<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Batch")
            .field("model", &M::NAME)
            .field("len", &self.len)
            .field("loaded", &self.rows.is_some())
            .finish()
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed> Batch<M> {
    /// The relation of this batch: `key IN (..)`, or the key range, over the batched query's
    /// own conditions. Sorted and limited by nothing.
    #[must_use]
    pub fn relation(&self) -> Query<M> {
        self.relation.clone()
    }

    /// How many rows the batch holds.
    #[must_use]
    pub const fn len(&self) -> u64 {
        self.len
    }

    /// Whether the batch holds no rows (never true for a yielded batch).
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the rows were loaded with the batch (`load(true)`, Rails `loaded?`).
    #[must_use]
    pub const fn loaded(&self) -> bool {
        self.rows.is_some()
    }

    /// The loaded rows, when the batch was loaded.
    #[must_use]
    pub fn rows(&self) -> Option<&[M]> {
        self.rows.as_deref()
    }

    /// The batch's rows: the loaded ones with no query, else one `SELECT`.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<M>> {
        match self.rows {
            Some(rows) => Ok(rows),
            None => self.relation.__in_all(db).await,
        }
    }

    /// `relation.delete_all`: one `DELETE` of the batch; returns the rows deleted.
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        M: Writable,
        E: Executor + Suits<M::Write>,
    {
        self.relation.__in_delete_all(db).await
    }
}

/// The column or columns a batch walk is ordered and bounded by (Rails' `cursor:`): the
/// model's key by default ([`PrimaryKey`]), or a typed column (`Post::id`), or a tuple of two to
/// four columns (`(Post::author_id, Post::id)`) whose values `start` / `finish` then take as a
/// tuple. A cursor other than the key must be unique: it covers the primary key or a full
/// (non-partial) unique index, or the walk fails with `Error::Configuration`.
pub trait Cursor<M: Keyed>: Sized {
    /// The value of the cursor: one column's type, or the tuple of the columns' types.
    type Key: SqlType + std::fmt::Debug;
    /// Whether this is the model's own key.
    const PRIMARY: bool = false;
    /// The cursor's column names, in cursor order.
    #[doc(hidden)]
    fn columns() -> Vec<&'static str>;
    /// The cursor value of a loaded row, when the cursor is the key.
    #[doc(hidden)]
    fn of_row(_row: &M) -> Option<Self::Key> {
        None
    }
}

/// The value a loaded row holds in column `name` (`None` for NULL or a column the row lacks).
fn row_value<M: Keyed, T: SqlType>(row: &M, name: &str) -> Option<T> {
    let at = crate::model::column_index(M::COLUMNS, name)?;
    T::from_bind(&row.__bind_at(at)?)
}

/// The default cursor: the model's primary key.
#[derive(Clone, Copy, Debug, Default)]
pub struct PrimaryKey;

impl<M: Keyed> Cursor<M> for PrimaryKey {
    type Key = M::Key;
    const PRIMARY: bool = true;
    fn columns() -> Vec<&'static str> {
        M::KEY_COLUMNS.to_vec()
    }
    fn of_row(row: &M) -> Option<M::Key> {
        Some(row.key())
    }
}

impl<M: Keyed, C: Column<Model = M>> Cursor<M> for C
where
    C::Type: std::fmt::Debug,
{
    type Key = C::Type;
    fn columns() -> Vec<&'static str> {
        vec![C::NAME]
    }
    // The cursor value comes from the loaded row: no extra read per batch.
    fn of_row(row: &M) -> Option<C::Type> {
        row_value::<M, C::Type>(row, C::NAME)
    }
}

macro_rules! tuple_cursor {
    ($(($($c:ident),+)),+) => {$(
        impl<M: Keyed, $($c: Column<Model = M>),+> Cursor<M> for ($($c,)+)
        where
            $($c::Type: std::fmt::Debug,)+
        {
            type Key = CompositeKey<($($c::Type,)+)>;
            fn columns() -> Vec<&'static str> {
                vec![$($c::NAME),+]
            }
            // The cursor value comes from the loaded row: no extra read per batch.
            fn of_row(row: &M) -> Option<Self::Key> {
                Some(CompositeKey(($(row_value::<M, $c::Type>(row, $c::NAME)?,)+)))
            }
        }
    )+};
}
tuple_cursor!((A, B), (A, B, C), (A, B, C, D));

/// A walk over a query in cursor order, `of` rows at a time. Built by [`Query::in_batches`].
#[must_use]
pub struct InBatches<M: Keyed, S, L, C: Cursor<M> = PrimaryKey> {
    query: Query<M, S, L>,
    of: u64,
    start: Option<C::Key>,
    finish: Option<C::Key>,
    cursor: PhantomData<C>,
    load: bool,
    use_ranges: Option<bool>,
    /// One direction for every key column, or one per column (Rails `order: [:asc, :desc]`).
    orders: Vec<BatchOrder>,
    /// `None`: the `Db`'s `error_on_ignored_order` default.
    error_on_ignore: Option<bool>,
}

/// Which bound of the key a cursor condition states.
#[derive(Clone, Copy)]
enum Bound {
    /// Past a key already handed over: `>` (descending `<`).
    After,
    /// From a key, inclusive: `>=` (descending `<=`), Rails' `start:`.
    From,
    /// Up to a key, inclusive: `<=` (descending `>=`), Rails' `finish:` and a range's end.
    Through,
}

impl<M: Keyed, S, L> Query<M, S, L> {
    /// Walk the matching rows in key order, [`batch_size`](Query::batch_size) at a time (1000 by
    /// default; Rails `in_batches(of:)`). Nothing
    /// is sent until a terminal verb runs: [`each`](InBatches::each),
    /// [`each_record`](InBatches::each_record), [`delete_all`](InBatches::delete_all) and so
    /// on. The query's own order is ignored (see
    /// [`error_on_ignore`](InBatches::error_on_ignore)); a limit bounds the total.
    pub fn in_batches(mut self) -> InBatches<M, S, L>
    where
        L: LoadSet<M>,
    {
        self = self.resolved();
        self.ast.refined();
        InBatches {
            of: self.ast.batch_size.take().unwrap_or(1000),
            query: self,
            start: None,
            finish: None,
            load: false,
            use_ranges: None,
            orders: vec![BatchOrder::Asc],
            error_on_ignore: None,
            cursor: PhantomData,
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S, L: Send + Sync, C: Cursor<M> + Send + Sync> InBatches<M, S, L, C> {
    /// The batch size (`batch_size`).
    pub const fn batch_size(&self) -> u64 {
        self.of
    }

    /// How many rows the walk hands over (Rails `find_each.size`): one `COUNT`, no batch is read.
    pub async fn record_count<E: Executor>(self, db: &E) -> Result<u64> {
        let directions = self.directions()?;
        let mut counted = self.query.ast.clone();
        for (bound, key) in [(Bound::From, &self.start), (Bound::Through, &self.finish)] {
            if let Some(key) = key {
                counted.and_filter(self.bound_node(bound, key, &directions));
            }
        }
        Ok(crate::query::count_rows(counted, db).await?.unsigned_abs())
    }

    /// How many batches the walk hands over (Rails `find_in_batches.size`): one `COUNT`, no batch
    /// is read.
    pub async fn batch_count<E: Executor>(self, db: &E) -> Result<u64> {
        let of = self.of.max(1);
        Ok(self.__in_record_count(db).await?.div_ceil(of))
    }

    /// The first key walked, inclusive (`start:`).
    pub const fn start_at(&self) -> Option<&C::Key> {
        self.start.as_ref()
    }

    /// The last key walked, inclusive (`finish:`).
    pub const fn finish_at(&self) -> Option<&C::Key> {
        self.finish.as_ref()
    }

    /// The batched query (`BatchEnumerator#relation`).
    pub fn relation(&self) -> Query<M, S, L>
    where
        L: Clone,
    {
        self.query.clone()
    }

    /// Start at this key, inclusive (`start:`).
    pub fn start(mut self, key: impl Into<C::Key>) -> Self {
        self.start = Some(key.into());
        self
    }

    /// End at this key, inclusive (`finish:`).
    pub fn finish(mut self, key: impl Into<C::Key>) -> Self {
        self.finish = Some(key.into());
        self
    }

    /// Load every batch's rows (`load: true`): the batch holds them and the relation is `key IN
    /// (..)`.
    pub const fn load(mut self, load: bool) -> Self {
        self.load = load;
        self
    }

    /// Force range batches (`key > a AND key <= b`) on a constrained query, or `false` to
    /// force `key IN (..)` on an unconstrained one (`use_ranges:`).
    pub const fn use_ranges(mut self, ranges: bool) -> Self {
        self.use_ranges = Some(ranges);
        self
    }

    /// Walk every key column in this direction (`order: :desc`).
    pub fn order(mut self, order: BatchOrder) -> Self {
        self.orders = vec![order];
        self
    }

    /// Walk each key column of a composite key in its own direction
    /// (`order: [:asc, :desc]`): one direction per key column, or the walk fails with
    /// `Error::Configuration` (Rails: ":order must be :asc or :desc or an array consisting
    /// of :asc or :desc").
    pub fn orders(mut self, orders: impl IntoIterator<Item = BatchOrder>) -> Self {
        self.orders = orders.into_iter().collect();
        self
    }

    /// Fail with `Error::Configuration` ("Scoped order is ignored") when the query has an
    /// order of its own, instead of dropping it (`error_on_ignore: true`).
    pub const fn error_on_ignore(mut self, error: bool) -> Self {
        self.error_on_ignore = Some(error);
        self
    }

    /// Walk by these columns instead of the key (`cursor: [:author_id, :id]`): one typed column
    /// or a tuple of two to four, whose values `start` and `finish` then take. The columns must
    /// include the primary key or cover a unique, non-partial index, or the walk fails with
    /// `Error::Configuration` (":cursor must include a primary key or other unique column(s)").
    /// Bounds set before the call are dropped, being values of another cursor.
    pub fn cursor<C2: Cursor<M>>(self, _columns: C2) -> InBatches<M, S, L, C2> {
        InBatches {
            query: self.query,
            of: self.of,
            start: None,
            finish: None,
            cursor: PhantomData,
            load: self.load,
            use_ranges: self.use_ranges,
            orders: self.orders,
            error_on_ignore: self.error_on_ignore,
        }
    }

    /// The direction of each key column, one per column.
    fn directions(&self) -> Result<Vec<BatchOrder>> {
        match self.orders.as_slice() {
            [one] => Ok(vec![*one; C::columns().len()]),
            many if many.len() == C::columns().len() => Ok(many.to_vec()),
            _ => Err(Error::Configuration(
                ":order must be :asc or :desc or an array consisting of :asc or :desc, one per key column"
                    .to_owned(),
            )),
        }
    }

    /// The condition on the key at `bound`, Rails' `batch_condition`: for one column
    /// `key <op> ?`; for a composite key the chain `a > ? OR a = ? AND b >= ?`, strict on every
    /// column but the last, each column compared in its own direction.
    #[allow(clippy::unused_self, reason = "kept to read like its sibling methods")]
    fn bound_node(&self, bound: Bound, key: &C::Key, directions: &[BatchOrder]) -> Node {
        let binds = match key.to_bind() {
            crate::types::Bind::Row(items) => items,
            one => vec![one],
        };
        let mut columns: Vec<(Node, crate::types::Bind, BinOp, BinOp)> = C::columns()
            .iter()
            .zip(binds)
            .zip(directions)
            .map(|((column, bind), order)| {
                let desc = *order == BatchOrder::Desc;
                let (strict, inclusive) = match (bound, desc) {
                    (Bound::After, false) => (BinOp::Gt, BinOp::Gt),
                    (Bound::After, true) => (BinOp::Lt, BinOp::Lt),
                    (Bound::From, false) | (Bound::Through, true) => (BinOp::Gt, BinOp::Ge),
                    (Bound::From, true) | (Bound::Through, false) => (BinOp::Lt, BinOp::Le),
                };
                (Node::column(M::TABLE, column), bind, strict, inclusive)
            })
            .collect();
        let Some((column, bind, _, inclusive)) = columns.pop() else {
            return Node::Bind(crate::types::Bind::Bool(true));
        };
        let mut node = column.binary(inclusive, Node::Bind(bind));
        while let Some((column, bind, strict, _)) = columns.pop() {
            node = column
                .clone()
                .binary(strict, Node::Bind(bind.clone()))
                .or(column.binary(BinOp::Eq, Node::Bind(bind)).and(node));
        }
        node
    }

    /// The query with the walk's order, the batch limit and the start and finish bounds.
    fn walk_relation(
        &self,
        original: &SelectAst,
        batch_limit: u64,
        directions: &[BatchOrder],
    ) -> SelectAst {
        let mut relation = original.clone();
        relation.offset = None;
        relation.limit = Some(batch_limit);
        // A walk goes by its own order, not by the ids of a `disable_joins` link.
        if let Some(disabled) = relation.disabled.as_mut() {
            disabled.memory_order = false;
        }
        // Every key column in turn: SQLite has no row value in `ORDER BY`.
        relation.order = C::columns()
            .iter()
            .zip(directions)
            .map(|(column, order)| OrderAst {
                expr: Node::column(M::TABLE, column),
                desc: *order == BatchOrder::Desc,
                nulls: None,
                bare: false,
            })
            .collect();
        relation.skip_cache = true;
        if let Some(start) = &self.start {
            relation.and_filter(self.bound_node(Bound::From, start, directions));
        }
        if let Some(finish) = &self.finish {
            relation.and_filter(self.bound_node(Bound::Through, finish, directions));
        }
        relation
    }

    /// One batch read with its rows: its size, last key and the batch to hand over.
    async fn read_loaded<E: Executor>(
        &self,
        db: &E,
        original: &SelectAst,
        current: &SelectAst,
        directions: &[BatchOrder],
    ) -> Result<(u64, Option<C::Key>, Batch<M>)> {
        let rows = fetch_models::<M, E>(current.clone(), db).await?;
        let size = rows.len() as u64;
        let keys: Option<Vec<C::Key>> = rows.iter().map(C::of_row).collect();
        if let Some(keys) = keys {
            let last = keys.last().cloned();
            let yielded = Batch {
                relation: self.in_relation(original, &keys),
                rows: Some(rows),
                len: size,
            };
            return Ok((size, last, yielded));
        }
        // A cursor other than the key: its last value is one more read.
        let mut peek = current.clone();
        peek.limit = Some(1);
        peek.offset = Some(size.saturating_sub(1));
        let last = if size == 0 {
            None
        } else {
            pluck_cursor::<M, C, E>(peek, db).await?.pop()
        };
        let yielded = Batch {
            relation: last.as_ref().map_or_else(
                || self.in_relation(original, &[]),
                |last| self.range_relation(current, last, directions),
            ),
            rows: Some(rows),
            len: size,
        };
        Ok((size, last, yielded))
    }

    /// One batch read as a range of keys: its size, last key and the batch to hand over.
    async fn read_ranged<E: Executor>(
        &self,
        db: &E,
        original: &SelectAst,
        current: &SelectAst,
        want: u64,
        directions: &[BatchOrder],
    ) -> Result<(u64, Option<C::Key>, Batch<M>)> {
        // The last key of the batch: `LIMIT 1 OFFSET size-1`.
        let mut peek = current.clone();
        peek.limit = Some(1);
        peek.offset = Some(want - 1);
        let mut found = pluck_cursor::<M, C, E>(peek, db).await?.pop();
        let mut got = want;
        if found.is_none() {
            // At most one more, shorter, batch: read it whole.
            let keys = pluck_cursor::<M, C, E>(current.clone(), db).await?;
            got = keys.len() as u64;
            found = keys.last().cloned();
        }
        let size = if found.is_some() { got } else { 0 };
        let yielded = Batch {
            relation: found.as_ref().map_or_else(
                || self.in_relation(original, &[]),
                |last| self.range_relation(current, last, directions),
            ),
            rows: None,
            len: size,
        };
        Ok((size, found, yielded))
    }

    /// One batch read as its keys: its size, last key and the batch to hand over.
    async fn read_keyed<E: Executor>(
        &self,
        db: &E,
        original: &SelectAst,
        current: &SelectAst,
    ) -> Result<(u64, Option<C::Key>, Batch<M>)> {
        let keys = pluck_cursor::<M, C, E>(current.clone(), db).await?;
        let size = keys.len() as u64;
        let last = keys.last().cloned();
        let yielded = Batch {
            relation: self.in_relation(original, &keys),
            rows: None,
            len: size,
        };
        Ok((size, last, yielded))
    }

    /// Check the query and the cursor before a walk: the directions, one per key column.
    async fn validate<E: Executor>(&self, db: &E) -> Result<Vec<BatchOrder>> {
        if !self.query.ast.order.is_empty() {
            let default = db.__hooks().is_some_and(|h| h.error_on_ignored_order());
            act_on_ignored_order(self.error_on_ignore.unwrap_or(default))?;
        }
        let directions = self.directions()?;
        if !C::PRIMARY {
            check_cursor::<M, E>(&C::columns(), db).await?;
        }
        Ok(directions)
    }

    /// Whether the batches are ranges. A cursor other than the key has no `key IN (..)` form.
    fn uses_ranges(&self, original: &SelectAst) -> bool {
        !C::PRIMARY
            || match self.use_ranges {
                Some(ranges) => ranges,
                None => *original == Query::<M>::new().into_ast(),
            }
    }

    /// Read the next batch the way the walk was set up (`load`, `ranges`): its size, last key
    /// and the batch to hand over. `shape` is `(ranges, rows wanted)`.
    async fn read_batch<E: Executor>(
        &self,
        db: &E,
        original: &SelectAst,
        current: &SelectAst,
        shape: (bool, u64),
        directions: &[BatchOrder],
    ) -> Result<(u64, Option<C::Key>, Batch<M>)> {
        if self.load {
            self.read_loaded(db, original, current, directions).await
        } else if shape.0 {
            self.read_ranged(db, original, current, shape.1, directions)
                .await
        } else {
            self.read_keyed(db, original, current).await
        }
    }

    /// Start the walk: [`Walk::next`] reads the batches one by one.
    ///
    /// The terminals pull the batches in a loop of their own. An async closure passed to one
    /// shared loop would make their futures not `Send` where the caller needs it (a handler, a
    /// job).
    pub(crate) async fn walk<E: Executor>(self, db: &E) -> Result<Walk<M, S, L, C>> {
        let directions = self.validate(db).await?;
        let original = self.query.ast.clone();
        let remaining = original.limit;
        let of = self.of.max(1);
        let batch_limit = remaining.map_or(of, |r| of.min(r));
        let relation = self.walk_relation(&original, batch_limit, &directions);
        Ok(Walk {
            ranges: self.uses_ranges(&original),
            current: (remaining != Some(0)).then(|| relation.clone()),
            relation,
            original,
            directions,
            remaining,
            batch_limit,
            set: self,
        })
    }

    /// `key > previous AND key <= last` (descending: `<` and `>=`), over the query's own
    /// conditions, with no order and no limit.
    fn range_relation(
        &self,
        current: &SelectAst,
        last: &C::Key,
        directions: &[BatchOrder],
    ) -> Query<M> {
        let mut ast = current.clone();
        ast.and_filter(self.bound_node(Bound::Through, last, directions));
        ast.order.clear();
        ast.limit = None;
        ast.offset = None;
        ast.skip_cache = false;
        Query::from_ast(ast)
    }

    /// `key IN (keys)` in place of the query's own conditions on the key (Rails `rewhere`).
    #[allow(clippy::unused_self, reason = "kept to read like its sibling methods")]
    fn in_relation(&self, original: &SelectAst, keys: &[C::Key]) -> Query<M> {
        let mut ast = original.clone();
        if let Some(filter) = ast.filter.take() {
            let mut kept = Some(filter);
            for column in C::columns() {
                kept = kept.and_then(|f| f.without_conditions_on(M::TABLE, column));
            }
            ast.filter = kept;
        }
        // One key reads `key = ?`, as Rails writes a one-element `IN`.
        // (A composite key reads `(a = ? AND b = ?) OR ..`: SQLite has no row-value `IN` list.)
        ast.and_filter(Self::cursor_filter(keys));
        ast.order.clear();
        ast.limit = None;
        ast.offset = None;
        ast.skip_cache = false;
        Query::from_ast(ast)
    }

    /// The rows with one of these cursor values: `col = ?`, `col IN (..)`, or for several
    /// columns `(a = ? AND b = ?) OR (..)`.
    fn cursor_filter(keys: &[C::Key]) -> Node {
        let columns = C::columns();
        let equal = |key: &C::Key| -> Node {
            let binds = match key.to_bind() {
                crate::types::Bind::Row(items) => items,
                one => vec![one],
            };
            columns
                .iter()
                .zip(binds)
                .map(|(column, bind)| {
                    Node::column(M::TABLE, column).binary(BinOp::Eq, Node::Bind(bind))
                })
                .reduce(|all, next| all.binary(BinOp::And, next))
                .unwrap_or(Node::Bind(crate::types::Bind::Bool(true)))
        };
        match (columns.as_slice(), keys) {
            ([_], [only]) => equal(only),
            ([column], many) => Node::In {
                expr: Box::new(Node::column(M::TABLE, column)),
                list: many.iter().map(|k| Node::Bind(k.to_bind())).collect(),
                negated: false,
            },
            _ => crate::load::balanced_or(keys.iter().map(equal).collect()),
        }
    }

    /// Hand every batch to `each`; answers how many batches ran (`in_batches { .. }`).
    /// A closure that changes a local variable is written as for [`Query::find_each`].
    pub async fn each<Fut, E: Executor>(
        self,
        db: &E,
        mut each: impl FnMut(Batch<M>) -> Fut,
    ) -> Result<u64>
    where
        Fut: Future<Output = Result<()>>,
    {
        let mut walk = self.walk(db).await?;
        let mut batches = 0;
        while let Some(batch) = walk.next(db).await? {
            batches += 1;
            crate::exec::in_caller(each(batch)).await?;
        }
        Ok(batches)
    }

    /// Every batch, collected (`in_batches.to_a`).
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<Batch<M>>> {
        let mut walk = self.walk(db).await?;
        let mut out = Vec::new();
        while let Some(batch) = walk.next(db).await? {
            out.push(batch);
        }
        Ok(out)
    }

    /// The first batch, and no further statement (`in_batches.first`).
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<Batch<M>>> {
        Ok(self.__in_first_n(1, db).await?.into_iter().next())
    }

    /// The first `n` batches (`in_batches.first(n)`).
    pub async fn first_n<E: Executor>(self, n: u64, db: &E) -> Result<Vec<Batch<M>>> {
        let mut out = Vec::new();
        if n == 0 {
            return Ok(out);
        }
        let mut walk = self.walk(db).await?;
        while (out.len() as u64) < n
            && let Some(batch) = walk.next(db).await?
        {
            out.push(batch);
        }
        Ok(out)
    }

    /// Hand every row to `each`, loading a batch at a time (`each_record`); answers how many
    /// rows were handed over.
    /// A closure that changes a local variable is written as for [`Query::find_each`].
    pub async fn each_record<Fut, E: Executor>(
        self,
        db: &E,
        mut each: impl FnMut(M) -> Fut,
    ) -> Result<u64>
    where
        Fut: Future<Output = Result<()>>,
    {
        let mut walk = self.load(true).walk(db).await?;
        let mut n = 0;
        while let Some(batch) = walk.next(db).await? {
            for row in batch.rows.unwrap_or_default() {
                crate::exec::in_caller(each(row)).await?;
                n += 1;
            }
        }
        Ok(n)
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed + Writable, S, L: Send + Sync, C: Cursor<M> + Send + Sync> InBatches<M, S, L, C> {
    /// One `DELETE` per batch; answers the rows deleted (`in_batches.delete_all`).
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        let mut walk = self.walk(db).await?;
        while let Some(batch) = walk.next(db).await? {
            total += batch.__in_delete_all(db).await?;
        }
        Ok(total)
    }

    /// One `UPDATE` per batch with the setters `set` applies to the batch's changeset;
    /// answers the rows written (`in_batches.update_all(title: "x")`):
    /// `posts.in_batches(2).update_all(|c| c.title("x")).on(&db)`.
    pub async fn update_all<E, F, R>(self, db: &E, set: F) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
        F: Fn(M::Changes<ManyRows>) -> R + Send + Sync,
        R: Into<Changes<M, ManyRows>>,
        L: Send,
        C: Send,
    {
        let mut total = 0;
        let mut walk = self.walk(db).await?;
        while let Some(batch) = walk.next(db).await? {
            let changes: M::Changes<ManyRows> = Changes::for_query(batch.relation.ast).into();
            let changes: Changes<M, ManyRows> = set(changes).into();
            total += changes.__in_update_all(db).await?;
        }
        Ok(total)
    }

    /// One `UPDATE` of the timestamp columns per batch, to `time` or the clock; answers the
    /// rows written (`in_batches.touch_all`).
    pub async fn touch_all<E>(self, time: Option<Timestamp>, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        let mut walk = self.walk(db).await?;
        while let Some(batch) = walk.next(db).await? {
            total += Changes::<M, ManyRows>::for_query(batch.relation.ast)
                .__in_touch_all(time, db)
                .await?;
        }
        Ok(total)
    }

    /// Delete each row of each batch through its own `delete`, hooks included
    /// (`in_batches.destroy_all`); answers the rows destroyed (a row a `before_destroy` hook
    /// aborts stays and is not counted).
    pub async fn destroy_all<E>(self, db: &E) -> Result<u64>
    where
        M: Record,
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        let mut walk = self.load(true).walk(db).await?;
        while let Some(batch) = walk.next(db).await? {
            for row in batch.rows.unwrap_or_default() {
                match row.__in_destroy(db).await {
                    Ok(()) => total += 1,
                    // `throw :abort` in `before_destroy`: the row stays, uncounted.
                    Err(Error::Aborted { .. } | Error::NotDestroyed { .. }) => {}
                    Err(other) => return Err(other),
                }
            }
        }
        Ok(total)
    }
}

/// A walk under way, started by [`InBatches::walk`].
pub struct Walk<M: Keyed, S, L, C: Cursor<M>> {
    set: InBatches<M, S, L, C>,
    /// The query as it was given.
    original: SelectAst,
    /// The query of a batch, before the condition on the previous batch's last key.
    relation: SelectAst,
    /// The query of the next batch; `None` once the walk is over.
    current: Option<SelectAst>,
    directions: Vec<BatchOrder>,
    ranges: bool,
    /// How many rows the query's own limit still allows.
    remaining: Option<u64>,
    batch_limit: u64,
}

impl<M: Keyed, S, L: Send + Sync, C: Cursor<M> + Send + Sync> Walk<M, S, L, C> {
    /// Read the next batch; `None`, with no statement, after a batch that was not full.
    pub(crate) async fn next<E: Executor>(&mut self, db: &E) -> Result<Option<Batch<M>>> {
        let Some(current) = self.current.take() else {
            return Ok(None);
        };
        let want = self
            .remaining
            .map_or(self.batch_limit, |r| r.min(self.batch_limit));
        let (size, last, batch) = self
            .set
            .read_batch(
                db,
                &self.original,
                &current,
                (self.ranges, want),
                &self.directions,
            )
            .await?;
        if size == 0 {
            return Ok(None);
        }
        if size >= self.batch_limit
            && advance(
                &mut self.remaining,
                size,
                self.batch_limit,
                &mut self.relation,
            )
            && let Some(last) = last
        {
            let mut next = self.relation.clone();
            next.and_filter(self.set.bound_node(Bound::After, &last, &self.directions));
            self.current = Some(next);
        }
        Ok(Some(batch))
    }
}

/// The cursor values of the rows `ast` selects, in its order.
async fn pluck_cursor<M: Keyed, C: Cursor<M>, E: Executor>(
    mut ast: SelectAst,
    db: &E,
) -> Result<Vec<C::Key>> {
    if ast.is_empty_set() {
        return Ok(Vec::new());
    }
    let columns = C::columns();
    ast.columns = columns.iter().map(|c| Node::column(M::TABLE, c)).collect();
    // An eager load's join repeats a record. The order is of these columns too, so it is allowed.
    ast.distinct |= ast.repeated().is_some();
    let statement = crate::render::select(&ast, db.dialect())?;
    let rows = db.__fetch(statement).await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        match <C::Key as SqlType>::decode(row, 0) {
            Ok(Some(key)) => out.push(key),
            Ok(None) => {
                return Err(Error::decode(0, "NULL cursor value").in_column(M::NAME, columns[0]));
            }
            Err(e) => return Err(e.in_column(M::NAME, columns[0])),
        }
    }
    Ok(out)
}

/// Rails' `ensure_valid_options_for_batching!`: a cursor other than the key must hold the
/// primary key or cover a full unique index, or the walk is not repeatable.
async fn check_cursor<M: Keyed, E: Executor>(columns: &[&'static str], db: &E) -> Result<()> {
    if M::KEY_COLUMNS.iter().all(|key| columns.contains(key)) {
        return Ok(());
    }
    let indexes = crate::write::unique_index_columns::<M, E>(db).await?;
    let covered = indexes
        .iter()
        .any(|index| !index.is_empty() && index.iter().all(|c| columns.contains(&c.as_str())));
    if covered {
        Ok(())
    } else {
        Err(Error::Configuration(
            ":cursor must include a primary key or other unique column(s)".to_owned(),
        ))
    }
}

/// In-memory batching of rows already loaded (Rails `loaded_relation.in_batches`): no
/// statement is sent. Rows are sorted by key (descending for `BatchOrder::Desc`), filtered to
/// `start..=finish`, and cut into slices of `of`.
#[must_use]
pub fn loaded_batches<M: Keyed>(
    mut rows: Vec<M>,
    of: u64,
    start: Option<&M::Key>,
    finish: Option<&M::Key>,
    order: BatchOrder,
) -> Vec<Vec<M>>
where
    M::Key: Ord,
{
    let desc = order == BatchOrder::Desc;
    let within = |key: &M::Key| {
        let (low, high) = if desc {
            (finish, start)
        } else {
            (start, finish)
        };
        low.is_none_or(|l| key >= l) && high.is_none_or(|h| key <= h)
    };
    rows.retain(|r| within(&r.key()));
    rows.sort_by(|a, b| {
        if desc {
            b.key().cmp(&a.key())
        } else {
            a.key().cmp(&b.key())
        }
    });
    slices(rows, of)
}

/// `rows` cut into slices of `of` (at least one row each).
fn slices<M>(rows: Vec<M>, of: u64) -> Vec<Vec<M>> {
    let of = usize::try_from(of.max(1)).unwrap_or(usize::MAX);
    let mut out = Vec::new();
    let mut it = rows.into_iter().peekable();
    while it.peek().is_some() {
        out.push(it.by_ref().take(of).collect());
    }
    out
}

/// Order two key components (Rails sorts a loaded relation by the cursor columns).
fn component_cmp(a: &crate::types::Bind, b: &crate::types::Bind) -> std::cmp::Ordering {
    use crate::types::Bind as B;
    match (a, b) {
        (B::Bool(a), B::Bool(b)) => a.cmp(b),
        (B::I16(a), B::I16(b)) => a.cmp(b),
        (B::I32(a), B::I32(b)) => a.cmp(b),
        (B::I64(a), B::I64(b)) => a.cmp(b),
        (B::F32(a), B::F32(b)) => a.total_cmp(b),
        (B::F64(a), B::F64(b)) => a.total_cmp(b),
        (B::Text(a), B::Text(b)) => a.cmp(b),
        (B::Timestamp(a), B::Timestamp(b)) => a.cmp(b),
        (B::NaiveDateTime(a), B::NaiveDateTime(b)) => a.cmp(b),
        (B::Date(a), B::Date(b)) => a.cmp(b),
        (B::Time(a), B::Time(b)) => a.cmp(b),
        (B::Uuid(a), B::Uuid(b)) => a.cmp(b),
        (B::Decimal(a), B::Decimal(b)) => a.cmp(b),
        _ => std::cmp::Ordering::Equal,
    }
}

/// [`loaded_batches`] for a composite key walked with a direction per key column
/// (`order: [:desc, :asc]`): rows are sorted column by column, each in its own direction,
/// filtered to `start..=finish` (inclusive, in walk order), and cut into slices of `of`.
/// `orders` is one direction for every column or one per key column.
#[must_use]
pub fn loaded_batches_by<M: Keyed>(
    mut rows: Vec<M>,
    of: u64,
    start: Option<&M::Key>,
    finish: Option<&M::Key>,
    orders: &[BatchOrder],
) -> Vec<Vec<M>> {
    use std::cmp::Ordering;
    let parts = |key: &M::Key| match key.to_bind() {
        crate::types::Bind::Row(items) => items,
        one => vec![one],
    };
    let direction = |i: usize| match orders {
        [one] => *one,
        many => many.get(i).copied().unwrap_or_default(),
    };
    // The walk-order comparison of two keys.
    let walk = |a: &M::Key, b: &M::Key| {
        let (a, b) = (parts(a), parts(b));
        for (i, (x, y)) in a.iter().zip(&b).enumerate() {
            let ord = component_cmp(x, y);
            let ord = if direction(i) == BatchOrder::Desc {
                ord.reverse()
            } else {
                ord
            };
            if ord != Ordering::Equal {
                return ord;
            }
        }
        Ordering::Equal
    };
    rows.retain(|r| {
        let key = r.key();
        start.is_none_or(|s| walk(&key, s) != Ordering::Less)
            && finish.is_none_or(|f| walk(&key, f) != Ordering::Greater)
    });
    rows.sort_by(|a, b| walk(&a.key(), &b.key()));
    slices(rows, of)
}

/// A walk over rows already in memory (Rails `loaded_relation.in_batches`): no executor is
/// taken, so no statement can be sent. Built by `Loaded::in_batches`; `None` there when the
/// relation is not loaded (it then walks the database with [`Query::in_batches`]).
#[must_use]
pub struct LoadedBatches<'a, M: Keyed> {
    rows: &'a [M],
    of: u64,
    start: Option<M::Key>,
    finish: Option<M::Key>,
    orders: Vec<BatchOrder>,
}

impl<M: Keyed + Clone> LoadedBatches<'_, M> {
    /// Start at this key, inclusive (`start:`), in walk order.
    pub fn start(mut self, key: impl Into<M::Key>) -> Self {
        self.start = Some(key.into());
        self
    }

    /// End at this key, inclusive (`finish:`), in walk order.
    pub fn finish(mut self, key: impl Into<M::Key>) -> Self {
        self.finish = Some(key.into());
        self
    }

    /// Walk every key column in this direction (`order:`).
    pub fn order(mut self, order: BatchOrder) -> Self {
        self.orders = vec![order];
        self
    }

    /// One direction per key column (`order: [:desc, :asc]`).
    pub fn orders(mut self, orders: impl IntoIterator<Item = BatchOrder>) -> Self {
        self.orders = orders.into_iter().collect();
        self
    }

    /// The batches, each a slice of at most `of` rows.
    pub fn all(self) -> Vec<Vec<M>> {
        loaded_batches_by(
            self.rows.to_vec(),
            self.of,
            self.start.as_ref(),
            self.finish.as_ref(),
            &self.orders,
        )
    }
}

impl<T: Keyed> crate::query::Loaded<T> {
    /// The key of every loaded row, in row order (Rails `ids` on a loaded relation); no statement.
    #[must_use]
    pub fn ids(&self) -> Vec<T::Key> {
        self.records().iter().map(Keyed::key).collect()
    }

    /// Slice the loaded rows into batches with no statement (Rails: `in_batches` on a loaded
    /// relation). `None` when the rows are not loaded.
    #[must_use]
    pub fn in_batches(&self, of: u64) -> Option<LoadedBatches<'_, T>> {
        self.loaded().then(|| LoadedBatches {
            rows: self.records(),
            of,
            start: None,
            finish: None,
            orders: vec![BatchOrder::Asc],
        })
    }
}

/// Account for a batch of `size` rows against the walk's `limit`: whether to go on. Narrows the
/// next batch (`relation.limit`) to what is left.
const fn advance(
    remaining: &mut Option<u64>,
    size: u64,
    batch_limit: u64,
    relation: &mut SelectAst,
) -> bool {
    if let Some(r) = remaining {
        *r -= size;
        if *r == 0 {
            return false;
        }
        if *r < batch_limit {
            relation.limit = Some(*r);
        }
    }
    true
}
