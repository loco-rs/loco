//! `update_counters` and `reset_counters` (Rails `CounterCache`): one builder over the
//! keys of the rows, `Topic::counters([id]).add(Topic::replies_count, 2).update().on(&db)`.
//!
//! A delta is `col = COALESCE(col, 0) + n` (never a read-modify-write), the lock version of a
//! `#[lock_version]` model moves with it unless it is counted itself, and `updated_at` does not
//! move unless `touch` says so.

use std::future::Future;

use super::{bumped, stamp_bind, StampColumns, Writable};
use crate::ast::{BinOp, Func, Node, UpdateAst};
use crate::error::{Error, Result};
use crate::exec::{Executor, Suits};
use crate::load::{Counted, Relation};
use crate::model::{key_filter, Column, Keyed, Model};
use crate::types::{Bind, LogicalType, Timestamp};

/// The counters to reset from a count of related rows: `()` (none), a has-many relation that
/// names its column with `counter_cache = col`, or a tuple of them.
pub trait CounterReset<M: Keyed>: Send {
    /// Whether anything is to be reset (an owner is read only then).
    #[doc(hidden)]
    const ACTIVE: bool;
    /// `(column, count)` for one owner.
    #[doc(hidden)]
    fn counts<E: Executor>(
        &self,
        key: &M::Key,
        db: &E,
    ) -> impl Future<Output = Result<Vec<(&'static str, i64)>>> + Send;
}

impl<M: Keyed> CounterReset<M> for () {
    const ACTIVE: bool = false;
    #[allow(clippy::unused_async_trait_impl, reason = "trait method is async")]
    async fn counts<E: Executor>(
        &self,
        _key: &M::Key,
        _db: &E,
    ) -> Result<Vec<(&'static str, i64)>> {
        Ok(Vec::new())
    }
}

impl<M: Keyed, R> CounterReset<M> for R
where
    R: Counted + Relation<Source = M, Key = M::Key>,
{
    const ACTIVE: bool = true;
    async fn counts<E: Executor>(&self, key: &M::Key, db: &E) -> Result<Vec<(&'static str, i64)>> {
        let column = R::counter();
        let n = R::live_count(key, db).await?;
        Ok(vec![(column, n)])
    }
}

macro_rules! reset_tuple {
    ($($r:ident $i:tt),+) => {
        impl<M: Keyed, $($r: Counted + Relation<Source = M, Key = M::Key>),+> CounterReset<M> for ($($r,)+) {
            const ACTIVE: bool = true;
            async fn counts<E: Executor>(
                &self,
                key: &M::Key,
                db: &E,
            ) -> Result<Vec<(&'static str, i64)>> {
                let mut out = Vec::new();
                $( out.extend(CounterReset::<M>::counts(&self.$i, key, db).await?); )+
                Ok(out)
            }
        }
    };
}
reset_tuple!(A 0, B 1);
reset_tuple!(A 0, B 1, C 2);

/// A counter update of the rows with some keys; see the module.
#[must_use]
pub struct Counters<M: Keyed, Rs = ()> {
    keys: Vec<M::Key>,
    deltas: Vec<(&'static str, i64)>,
    touch: Option<Vec<&'static str>>,
    time: Option<Timestamp>,
    resets: Rs,
}

/// `update_counters`, `increment_counter`, `decrement_counter` and `reset_counters`, which
/// Rails defines on the class and takes the keys of the rows (`Topic.update_counters(id, ..)`).
pub trait CounterCache: Keyed + Writable {
    /// Counter updates of the rows with these keys (a missing row is not an error, as in
    /// Rails). `Topic::counters([topic.id]).add(Topic::replies_count, 2).update().on(&db)`.
    fn counters<K: Into<Self::Key>>(keys: impl IntoIterator<Item = K>) -> Counters<Self> {
        Counters {
            keys: keys.into_iter().map(Into::into).collect(),
            deltas: Vec::new(),
            touch: None,
            time: None,
            resets: (),
        }
    }
}

impl<M: Keyed + Writable> CounterCache for M {}

#[loco_orm_macros::terminals]
impl<M: Keyed + Writable, Rs: CounterReset<M>> Counters<M, Rs> {
    /// Add `by` (negative to take away) to a counter column: `Topic::replies_count, -3`.
    pub fn add<C: Column<Model = M>>(mut self, _column: C, by: i64) -> Self {
        self.deltas.push((C::NAME, by));
        self
    }

    /// Set the counters of has-many relations to their rows' count (`reset_counters`).
    pub fn reset<R: CounterReset<M>>(self, relations: R) -> Counters<M, R> {
        Counters {
            keys: self.keys,
            deltas: self.deltas,
            touch: self.touch,
            time: self.time,
            resets: relations,
        }
    }

    /// Also set `updated_at` (`touch: true`).
    pub fn touch(mut self) -> Self {
        self.touch.get_or_insert_with(Vec::new);
        self
    }

    /// Also set `updated_at` and these timestamp columns (`touch: :written_on`).
    #[allow(clippy::needless_pass_by_value)] // reason: columns are passed as a tuple value, `touch_columns((a, b))`
    pub fn touch_columns<C: StampColumns<M>>(mut self, columns: C) -> Self {
        self.touch
            .get_or_insert_with(Vec::new)
            .extend(columns.__names());
        self
    }

    /// Touch with this time instead of the clock (`touch: { time: .. }`).
    pub fn touch_at(mut self, time: Timestamp) -> Self {
        self.touch.get_or_insert_with(Vec::new);
        self.time = Some(time);
        self
    }

    /// Send the update; returns the rows written.
    pub async fn update<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            keys,
            deltas,
            touch,
            time,
            resets,
        } = self;
        if keys.is_empty() {
            return Ok(0);
        }
        let now = time.unwrap_or_else(|| db.now());
        if !Rs::ACTIVE {
            let filter = if let [key] = keys.as_slice() {
                key_filter::<M>(key)
            } else {
                crate::model::keys_filter::<M>(keys.iter())
            };
            return write::<M, E>(&deltas, &[], touch.as_deref(), now, Some(filter), db).await;
        }
        let mut written = 0;
        for key in &keys {
            let counts = resets.counts(key, db).await?;
            written += write::<M, E>(
                &deltas,
                &counts,
                touch.as_deref(),
                now,
                Some(key_filter::<M>(key)),
                db,
            )
            .await?;
        }
        Ok(written)
    }
}

/// `col = COALESCE(col, 0) + by` on the one row with `key` (a through relation's own counter).
pub(super) async fn bump<M, E>(column: &'static str, by: i64, key: &M::Key, db: &E) -> Result<u64>
where
    M: Keyed + Writable,
    E: Executor,
{
    // The caller is a through writer whose public method already requires `Suits<M::Write>`
    // (the guard that a replica cannot write); the transaction it runs in is a primary.
    write_unchecked::<M, E>(
        &[(column, by)],
        &[],
        None,
        db.now(),
        Some(key_filter::<M>(key)),
        db,
    )
    .await
    .inspect(|_| {
        super::watch::moved_named(Some(&super::watch::row_name(M::TABLE, key)), &[], false);
    })
}

/// The count columns of `owner` after the records of a graph `moved` them, as `(column, value)`.
/// The moves were written already; the value in memory follows (Rails `target.increment!`). A
/// column that moved by a number only the table knows is read back.
pub(super) async fn moved<M, E>(
    owner: &M,
    moved: &[super::graph::Moved],
    db: &E,
) -> Result<Vec<(&'static str, Bind)>>
where
    M: Keyed + Writable,
    E: Executor,
{
    use super::graph::Moved;
    let mut read: Vec<&'static str> = Vec::new();
    let mut deltas: Vec<(&'static str, i64)> = Vec::new();
    for one in moved {
        match one {
            Moved::Read(column) if !read.contains(column) => read.push(column),
            Moved::Read(_) => {}
            Moved::By(column, by) => match deltas.iter_mut().find(|(name, _)| name == column) {
                Some((_, sum)) => *sum += by,
                None => deltas.push((column, *by)),
            },
        }
    }
    let mut sets = Vec::new();
    if !read.is_empty() {
        let mut ast = crate::query::Query::<M>::raw().into_ast();
        crate::query::lift_soft_delete(crate::facts::facts::<M>(), &mut ast);
        ast.and_filter(key_filter::<M>(&owner.key()));
        if let Some(row) = crate::query::fetch_models::<M, E>(ast, db).await?.first() {
            sets.extend(
                read.iter()
                    .filter_map(|column| Some((*column, crate::model::bind_of(row, column)?))),
            );
        }
    }
    for (column, by) in deltas {
        // A column the record was read without stays as it is.
        if by != 0 && !read.contains(&column) && crate::model::bind_of(owner, column).is_some() {
            sets.push((column, added(owner, column, by)?));
        }
    }
    Ok(sets)
}

async fn write<M: Writable, E>(
    deltas: &[(&'static str, i64)],
    resets: &[(&'static str, i64)],
    touch: Option<&[&'static str]>,
    now: Timestamp,
    filter: Option<Node>,
    db: &E,
) -> Result<u64>
where
    E: Executor + Suits<M::Write>,
{
    write_unchecked::<M, E>(deltas, resets, touch, now, filter, db).await
}

pub(super) async fn write_unchecked<M: Writable, E>(
    deltas: &[(&'static str, i64)],
    resets: &[(&'static str, i64)],
    touch: Option<&[&'static str]>,
    now: Timestamp,
    filter: Option<Node>,
    db: &E,
) -> Result<u64>
where
    E: Executor,
{
    let Some(ast) = statement::<M>(deltas, resets, touch, now, filter)? else {
        return Ok(0);
    };
    db.__execute(crate::render::update(&ast, db.dialect())?)
        .await
}

/// The `UPDATE` of counter deltas and resets; `None` when it has nothing to write.
fn statement<M: Writable>(
    deltas: &[(&'static str, i64)],
    resets: &[(&'static str, i64)],
    touch: Option<&[&'static str]>,
    now: Timestamp,
    filter: Option<Node>,
) -> Result<Option<UpdateAst>> {
    // No column is set twice, which PostgreSQL refuses: what is added to one is added up, and
    // a counted one takes its count.
    let mut sums: Vec<(&'static str, i64)> = Vec::new();
    for (column, by) in deltas {
        if resets.iter().any(|(name, _)| name == column) {
            continue;
        }
        match sums.iter_mut().find(|(name, _)| name == column) {
            Some((_, sum)) => {
                *sum = sum.checked_add(*by).ok_or_else(|| {
                    Error::Configuration(format!("what is added to `{column}` does not fit it"))
                })?;
            }
            None => sums.push((column, *by)),
        }
    }
    let mut sets: Vec<(&'static str, Node)> = Vec::new();
    for (column, by) in sums {
        sets.push((column, shifted::<M>(column, by)?));
    }
    crate::ast::narrow(&mut sets, M::COLUMNS);
    for (at, (column, count)) in resets.iter().enumerate() {
        if resets[..at].iter().any(|(name, _)| name == column) {
            continue;
        }
        let bind = fit(wide::<M>(column), Some(*count), *count)?;
        sets.push((column, Node::Bind(bind)));
    }
    // A touch alone (`update_counters(touch: ..)`) still writes the stamps and the lock.
    if sets.is_empty() && touch.is_none() {
        return Ok(None);
    }
    // As in Rails, a lock version that is itself counted moves by what is given, and no more.
    if let Some(lock) = M::LOCK_VERSION
        && !sets.iter().any(|(name, _)| *name == lock)
    {
        let held = if wide::<M>(lock) {
            LogicalType::BigInt
        } else {
            LogicalType::Integer
        };
        sets.push((
            lock,
            bumped(crate::facts::facts::<M>(), lock, &Bind::Null(held)),
        ));
    }
    if let Some(named) = touch {
        for column in M::UPDATED_AT.iter().copied().chain(named.iter().copied()) {
            if !sets.iter().any(|(name, _)| *name == column) {
                sets.push((
                    column,
                    Node::Bind(stamp_bind(crate::facts::facts::<M>(), column, now)),
                ));
            }
        }
    }
    Ok(Some(UpdateAst {
        table: M::TABLE,
        sets,
        filter,
        returning: Vec::new(),
    }))
}

/// Rails `increment!(column, by)` on one record: the `update_counters` statement of its row
/// (`col = COALESCE(col, 0) + by`, the lock version moved, no `updated_at`), returning the
/// row as stored. `Error::NotFound` when the row is gone, `Error::ReadonlyAttribute` for a
/// `#[column(readonly)]` counter ([`CounterCache::counters`] moves one).
pub async fn increment_row<M, E>(record: &M, column: &'static str, by: i64, db: &E) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor + Suits<M::Write>,
{
    if db.__suppressed(M::TABLE) {
        return Err(Error::Suppressed { model: M::NAME });
    }
    crate::facts::facts::<M>().writable([column])?;
    let filter = Some(super::filter_of(record, None, false));
    let Some(mut ast) = statement::<M>(&[(column, by)], &[], None, db.now(), filter)? else {
        return Err(Error::not_found(M::NAME));
    };
    ast.returning = if M::SELECT_STAR {
        vec!["*"]
    } else {
        super::column_names(crate::facts::facts::<M>())
    };
    let statement = crate::render::update(&ast, db.dialect())?
        .labelled(M::NAME, crate::ast::StatementKind::Update);
    let rows = db.__fetch(statement).await?;
    if rows.is_empty() {
        return Err(crate::model::record_gone(record));
    }
    super::decode_returned::<M>(rows)
}

/// Rails `increment(column, by)` in memory: the record's value of `column` plus `by`, NULL
/// read as 0, as the bind of the column's width. An overflow is `Error::Configuration`.
pub fn added<M: Model>(record: &M, column: &'static str, by: i64) -> Result<Bind> {
    let too_big = || Error::Configuration(format!("{column} + {by} does not fit the column"));
    let now = match super::tracked::read_attribute(record, column) {
        Some(Bind::I16(n)) => i64::from(n),
        Some(Bind::I32(n)) => i64::from(n),
        Some(Bind::I64(n)) => n,
        _ => 0,
    };
    let sum = now.checked_add(by).ok_or_else(too_big)?;
    match crate::model::column_info(M::COLUMNS, column).map(|c| c.logical) {
        Some(LogicalType::SmallInt) => i16::try_from(sum).map(Bind::I16).map_err(|_| too_big()),
        Some(LogicalType::BigInt) => Ok(Bind::I64(sum)),
        _ => i32::try_from(sum).map(Bind::I32).map_err(|_| too_big()),
    }
}

/// `COALESCE(column, 0) + by`, or `-` for a negative delta.
pub(super) fn shifted<M: Model>(column: &'static str, by: i64) -> Result<Node> {
    let wide = wide::<M>(column);
    let amount = fit(wide, by.checked_abs(), by)?;
    let zero = if wide { Bind::I64(0) } else { Bind::I32(0) };
    let base = Node::Func(
        Func::Coalesce,
        vec![Node::column(M::TABLE, column), Node::Bind(zero)],
    );
    let op = if by < 0 { BinOp::Sub } else { BinOp::Add };
    Ok(base.binary(op, Node::Bind(amount)))
}

fn wide<M: Model>(column: &str) -> bool {
    crate::model::column_info(M::COLUMNS, column).is_some_and(|c| c.logical == LogicalType::BigInt)
}

/// `n` as the bind of a counter column (`wide`: 64 bits, else 32), or an error: a delta that
/// does not fit the column is never clamped.
fn fit(wide: bool, n: Option<i64>, shown: i64) -> Result<Bind> {
    let too_big = || Error::Configuration(format!("counter value {shown} does not fit the column"));
    let n = n.ok_or_else(too_big)?;
    if wide {
        Ok(Bind::I64(n))
    } else {
        i32::try_from(n).map(Bind::I32).map_err(|_| too_big())
    }
}
