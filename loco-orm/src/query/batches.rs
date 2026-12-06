//! `in_batches` (Rails `Relation#in_batches`, D130): walk a query in key order, `of` rows at a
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
use crate::model::{Keyed, Record, Writable};
use crate::query::{fetch_models, Query};
use crate::types::{SqlType, Timestamp};
use crate::write::{Changes, ManyRows};

/// The message Rails raises when a query with an order is batched and the order would be
/// ignored.
const ORDER_IGNORED: &str = "Scoped order is ignored, it's forced to be batch order.";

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

impl<M: Keyed> Batch<M> {
    /// The relation of this batch: `key IN (..)`, or the key range, over the batched query's
    /// own conditions. Sorted and limited by nothing.
    pub fn relation(&self) -> Query<M> {
        self.relation.clone()
    }

    /// How many rows the batch holds.
    pub const fn len(&self) -> u64 {
        self.len
    }

    /// Whether the batch holds no rows (never true for a yielded batch).
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether the rows were loaded with the batch (`load(true)`, Rails `loaded?`).
    pub const fn is_loaded(&self) -> bool {
        self.rows.is_some()
    }

    /// The loaded rows, when the batch was loaded.
    pub fn rows(&self) -> Option<&[M]> {
        self.rows.as_deref()
    }

    /// The batch's rows: the loaded ones with no query, else one `SELECT`.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<M>> {
        match self.rows {
            Some(rows) => Ok(rows),
            None => self.relation.all(db).await,
        }
    }

    /// `relation.delete_all`: one `DELETE` of the batch; returns the rows deleted.
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        M: Writable,
        E: Executor + Suits<M::Write>,
    {
        self.relation.delete_all(db).await
    }
}

/// A walk over a query in key order, `of` rows at a time. Built by [`Query::in_batches`].
#[must_use]
pub struct InBatches<M: Keyed, S, L> {
    query: Query<M, S, L>,
    of: u64,
    start: Option<M::Key>,
    finish: Option<M::Key>,
    load: bool,
    use_ranges: Option<bool>,
    order: BatchOrder,
    error_on_ignore: bool,
}

impl<M: Keyed, S, L> Query<M, S, L> {
    /// Walk the matching rows in key order, `of` at a time (Rails `in_batches(of:)`). Nothing
    /// is sent until a terminal verb runs: [`each`](InBatches::each),
    /// [`each_record`](InBatches::each_record), [`delete_all`](InBatches::delete_all) and so
    /// on. The query's own order is ignored (see
    /// [`error_on_ignore`](InBatches::error_on_ignore)); a limit bounds the total.
    pub fn in_batches(self, of: u64) -> InBatches<M, S, L> {
        InBatches {
            query: self,
            of,
            start: None,
            finish: None,
            load: false,
            use_ranges: None,
            order: BatchOrder::Asc,
            error_on_ignore: false,
        }
    }
}

impl<M: Keyed, S, L> InBatches<M, S, L> {
    /// The batch size (`batch_size`).
    pub const fn batch_size(&self) -> u64 {
        self.of
    }

    /// The first key walked, inclusive (`start:`).
    pub fn start_at(&self) -> Option<&M::Key> {
        self.start.as_ref()
    }

    /// The last key walked, inclusive (`finish:`).
    pub fn finish_at(&self) -> Option<&M::Key> {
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
    pub fn start(mut self, key: impl Into<M::Key>) -> Self {
        self.start = Some(key.into());
        self
    }

    /// End at this key, inclusive (`finish:`).
    pub fn finish(mut self, key: impl Into<M::Key>) -> Self {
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

    /// Walk the key in this direction (`order:`).
    pub const fn order(mut self, order: BatchOrder) -> Self {
        self.order = order;
        self
    }

    /// Fail with `Error::Configuration` ("Scoped order is ignored") when the query has an
    /// order of its own, instead of dropping it (`error_on_ignore: true`).
    pub const fn error_on_ignore(mut self, error: bool) -> Self {
        self.error_on_ignore = error;
        self
    }

    fn key_node() -> Node {
        crate::model::key_node::<M>()
    }

    /// `key <op> value` where the operator follows the walk direction.
    fn cursor(&self, op_asc: BinOp, op_desc: BinOp, key: &M::Key) -> Node {
        let op = match self.order {
            BatchOrder::Asc => op_asc,
            BatchOrder::Desc => op_desc,
        };
        Self::key_node().binary(op, Node::Bind(key.to_bind()))
    }

    /// Visit every batch; `each` answers whether to go on. Answers how many batches ran.
    async fn drive<E: Executor>(
        self,
        db: &E,
        mut each: impl AsyncFnMut(Batch<M>) -> Result<bool>,
    ) -> Result<u64> {
        if self.error_on_ignore && !self.query.ast.order.is_empty() {
            return Err(Error::Configuration(ORDER_IGNORED.to_owned()));
        }
        let original = self.query.ast.clone();
        let empty_scope = original == Query::<M>::new().into_ast();
        let ranges = match self.use_ranges {
            Some(ranges) => ranges,
            None => empty_scope,
        };
        let mut remaining = original.limit;
        if remaining == Some(0) {
            return Ok(0);
        }
        let mut batch_limit = self.of.max(1);
        if let Some(r) = remaining {
            batch_limit = batch_limit.min(r);
        }
        // `relation`: the query with the walk's order, the batch limit and the start and
        // finish bounds; `current`: the same, past the keys already handed over.
        let mut relation = original.clone();
        relation.offset = None;
        relation.limit = Some(batch_limit);
        // Every key column in turn: SQLite has no row value in `ORDER BY`.
        relation.order = M::KEY_COLUMNS
            .iter()
            .map(|column| OrderAst {
                expr: Node::column(M::TABLE, column),
                desc: self.order == BatchOrder::Desc,
                nulls: None,
            })
            .collect();
        relation.skip_cache = true;
        if let Some(start) = &self.start {
            relation.and_filter(self.cursor(BinOp::Ge, BinOp::Le, start));
        }
        if let Some(finish) = &self.finish {
            relation.and_filter(self.cursor(BinOp::Le, BinOp::Ge, finish));
        }
        let mut current = relation.clone();
        let mut batches = 0;
        loop {
            let size;
            let last: Option<M::Key>;
            let yielded: Batch<M>;
            if self.load {
                let rows = fetch_models::<M, E>(current.clone(), db).await?;
                let keys: Vec<M::Key> = rows.iter().map(Keyed::key).collect();
                size = keys.len() as u64;
                last = keys.last().cloned();
                yielded = Batch {
                    relation: self.in_relation(&original, &keys),
                    rows: Some(rows),
                    len: size,
                };
            } else if ranges {
                // The last key of the batch: `LIMIT 1 OFFSET size-1`.
                let want = remaining.map_or(batch_limit, |r| r.min(batch_limit));
                let mut peek = current.clone();
                peek.limit = Some(1);
                peek.offset = Some(want - 1);
                let mut found = pluck_keys::<M, E>(peek, db).await?.pop();
                let mut got = want;
                if found.is_none() {
                    // At most one more, shorter, batch: read it whole.
                    let keys = pluck_keys::<M, E>(current.clone(), db).await?;
                    got = keys.len() as u64;
                    found = keys.last().cloned();
                }
                size = if found.is_some() { got } else { 0 };
                last = found;
                yielded = Batch {
                    relation: last.as_ref().map_or_else(
                        || self.in_relation(&original, &[]),
                        |last| self.range_relation(&current, last),
                    ),
                    rows: None,
                    len: size,
                };
            } else {
                let keys = pluck_keys::<M, E>(current.clone(), db).await?;
                size = keys.len() as u64;
                last = keys.last().cloned();
                yielded = Batch {
                    relation: self.in_relation(&original, &keys),
                    rows: None,
                    len: size,
                };
            }
            if size == 0 {
                break;
            }
            batches += 1;
            if !each(yielded).await? {
                break;
            }
            if size < batch_limit {
                break;
            }
            if let Some(r) = &mut remaining {
                *r -= size;
                if *r == 0 {
                    break;
                }
                if *r < batch_limit {
                    relation.limit = Some(*r);
                }
            }
            let Some(last) = last else { break };
            current = relation.clone();
            current.and_filter(self.cursor(BinOp::Gt, BinOp::Lt, &last));
        }
        Ok(batches)
    }

    /// `key > previous AND key <= last` (descending: `<` and `>=`), over the query's own
    /// conditions, with no order and no limit.
    fn range_relation(&self, current: &SelectAst, last: &M::Key) -> Query<M> {
        let mut ast = current.clone();
        ast.and_filter(self.cursor(BinOp::Le, BinOp::Ge, last));
        ast.order.clear();
        ast.limit = None;
        ast.offset = None;
        ast.skip_cache = false;
        Query::from_ast(ast)
    }

    /// `key IN (keys)` in place of the query's own conditions on the key (Rails `rewhere`).
    fn in_relation(&self, original: &SelectAst, keys: &[M::Key]) -> Query<M> {
        let mut ast = original.clone();
        if let Some(filter) = ast.filter.take() {
            let mut kept = Some(filter);
            for column in M::KEY_COLUMNS {
                kept = kept.and_then(|f| f.without_conditions_on(M::TABLE, column));
            }
            ast.filter = kept;
        }
        // One key reads `key = ?`, as Rails writes a one-element `IN`.
        // (A composite key reads `(a = ? AND b = ?) OR ..`: SQLite has no row-value `IN` list.)
        ast.and_filter(match keys {
            [only] => crate::model::key_filter::<M>(only),
            _ => crate::model::keys_filter::<M>(keys.iter()),
        });
        ast.order.clear();
        ast.limit = None;
        ast.offset = None;
        ast.skip_cache = false;
        Query::from_ast(ast)
    }

    /// Hand every batch to `each`; answers how many batches ran (`in_batches { .. }`).
    pub async fn each<E: Executor>(
        self,
        db: &E,
        mut each: impl AsyncFnMut(Batch<M>) -> Result<()>,
    ) -> Result<u64> {
        self.drive(db, async |batch| {
            each(batch).await?;
            Ok(true)
        })
        .await
    }

    /// Every batch, collected (`in_batches.to_a`).
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<Batch<M>>> {
        let mut out = Vec::new();
        self.drive(db, async |batch| {
            out.push(batch);
            Ok(true)
        })
        .await?;
        Ok(out)
    }

    /// The first batch, and no further statement (`in_batches.first`).
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<Batch<M>>> {
        Ok(self.first_n(1, db).await?.into_iter().next())
    }

    /// The first `n` batches (`in_batches.first(n)`).
    pub async fn first_n<E: Executor>(self, n: u64, db: &E) -> Result<Vec<Batch<M>>> {
        let mut out = Vec::new();
        if n == 0 {
            return Ok(out);
        }
        self.drive(db, async |batch| {
            out.push(batch);
            Ok((out.len() as u64) < n)
        })
        .await?;
        Ok(out)
    }

    /// Hand every row to `each`, loading a batch at a time (`each_record`); answers how many
    /// rows were handed over.
    pub async fn each_record<E: Executor>(
        self,
        db: &E,
        mut each: impl AsyncFnMut(M) -> Result<()>,
    ) -> Result<u64> {
        let mut n = 0;
        self.load(true)
            .drive(db, async |batch| {
                for row in batch.rows.unwrap_or_default() {
                    each(row).await?;
                    n += 1;
                }
                Ok(true)
            })
            .await?;
        Ok(n)
    }
}

impl<M: Keyed + Writable, S, L> InBatches<M, S, L> {
    /// One `DELETE` per batch; answers the rows deleted (`in_batches.delete_all`).
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        self.drive(db, async |batch| {
            total += batch.delete_all(db).await?;
            Ok(true)
        })
        .await?;
        Ok(total)
    }

    /// One `UPDATE` per batch with the setters `set` applies to the batch's changeset;
    /// answers the rows written (`in_batches.update_all(title: "x")`):
    /// `posts.in_batches(2).update_all(&db, |c| c.title("x"))`.
    pub async fn update_all<E, F, R>(self, db: &E, set: F) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
        F: Fn(M::Changes<ManyRows>) -> R,
        R: Into<Changes<M, ManyRows>>,
    {
        let mut total = 0;
        self.drive(db, async |batch| {
            let changes: M::Changes<ManyRows> = Changes::for_query(batch.relation.ast).into();
            let changes: Changes<M, ManyRows> = set(changes).into();
            total += changes.update_all(db).await?;
            Ok(true)
        })
        .await?;
        Ok(total)
    }

    /// One `UPDATE` of the timestamp columns per batch, to `time` or the clock; answers the
    /// rows written (`in_batches.touch_all`).
    pub async fn touch_all<E>(self, time: Option<Timestamp>, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        self.drive(db, async |batch| {
            total += Changes::<M, ManyRows>::for_query(batch.relation.ast)
                .touch_all(time, db)
                .await?;
            Ok(true)
        })
        .await?;
        Ok(total)
    }

    /// Delete each row of each batch through its own `delete`, hooks included
    /// (`in_batches.destroy_all`); answers the rows destroyed (a row a `before_delete` hook
    /// aborts stays and is not counted).
    pub async fn destroy_all<E>(self, db: &E) -> Result<u64>
    where
        M: Record,
        E: Executor + Suits<M::Write>,
    {
        let mut total = 0;
        self.load(true)
            .drive(db, async |batch| {
                for row in batch.rows.unwrap_or_default() {
                    match row.delete(db).await {
                        Ok(()) => total += 1,
                        // `throw :abort` in `before_destroy`: the row stays, uncounted.
                        Err(Error::Aborted { .. }) => {}
                        Err(other) => return Err(other),
                    }
                }
                Ok(true)
            })
            .await?;
        Ok(total)
    }
}

/// The keys of the rows `ast` selects, in its order.
async fn pluck_keys<M: Keyed, E: Executor>(mut ast: SelectAst, db: &E) -> Result<Vec<M::Key>> {
    if ast.is_empty_set() {
        return Ok(Vec::new());
    }
    ast.columns = crate::model::key_select_columns::<M>();
    let statement = crate::render::select(&ast, db.dialect())?;
    let rows = db.__fetch(statement).await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        match <M::Key as SqlType>::decode(row, 0) {
            Ok(Some(key)) => out.push(key),
            Ok(None) => {
                return Err(
                    Error::decode(0, "NULL primary key").in_column(M::NAME, M::KEY_COLUMNS[0])
                );
            }
            Err(e) => return Err(e.in_column(M::NAME, M::KEY_COLUMNS[0])),
        }
    }
    Ok(out)
}

/// In-memory batching of rows already loaded (Rails `loaded_relation.in_batches`): no
/// statement is sent. Rows are sorted by key (descending for `BatchOrder::Desc`), filtered to
/// `start..=finish`, and cut into slices of `of`.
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
    let of = usize::try_from(of.max(1)).unwrap_or(usize::MAX);
    let mut out = Vec::new();
    let mut it = rows.into_iter().peekable();
    while it.peek().is_some() {
        out.push(it.by_ref().take(of).collect());
    }
    out
}
