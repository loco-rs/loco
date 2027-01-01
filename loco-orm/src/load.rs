//! Relations and typed loaded state.
//!
//! `Query::includes(relation)` records the relation in the query's type. Each relation
//! is loaded with one extra statement (`WHERE key IN (..)`), whatever the number of
//! parent rows, and the result type has an accessor for exactly the relations that
//! were asked for.

use std::fmt::Debug;
use std::future::Future;
use std::hash::Hash;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use crate::ast::{BinOp, JoinAst, Node, OrderAst, SelectAst};
use crate::error::fx::{FxHashMap, FxHashSet};
use crate::error::{Error, Result};
use crate::exec::Executor;
use crate::expr::{Cond, IntoCond, IntoOrder};
use crate::model::{ColumnInfo, Keyed, Model, Morph, MorphTo};
use crate::names::Names;
use crate::query::{fetch_models, plain_join, Query, TargetMeta};
use crate::types::{Bind, CompositeKey, SqlType};

/// The most keys one preload statement binds.
const BIND_CHUNK: usize = 10_000;

/// A bind as a map key, without formatting it: an integer key (every `Id`) is held as itself,
/// anything else as its `Debug` text. Two binds are the same key exactly when their `Debug` text
/// is the same, as before; the integer case just skips the `String`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BindKey {
    /// A `smallint` (0), `integer` (1) or `bigint` (2) key and its value; the width is kept because a
    /// `smallint` 5 and a `bigint` 5 are different binds.
    Int(u8, i64),
    /// Any other bind (text, uuid, composite part, ...), as its `Debug` text, which tells the type
    /// and the value apart.
    Text(String),
}

impl std::hash::Hash for BindKey {
    // One word for an integer key (the width folded into the top bits), so a lookup costs one
    // hash step; equal keys still hash alike.
    #[inline]
    #[allow(clippy::cast_sign_loss, reason = "bit pattern or known non-negative")]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Int(width, v) => state.write_u64((*v as u64) ^ (u64::from(*width) << 62)),
            Self::Text(text) => text.hash(state),
        }
    }
}

/// The [`BindKey`] of `bind`.
pub(crate) fn bkey(bind: &Bind) -> BindKey {
    match bind {
        Bind::I16(v) => BindKey::Int(0, i64::from(*v)),
        Bind::I32(v) => BindKey::Int(1, i64::from(*v)),
        Bind::I64(v) => BindKey::Int(2, *v),
        other => BindKey::Text(format!("{other:?}")),
    }
}

/// Keys per statement for a key of `width` columns: a statement binds at most 32766 values on
/// SQLite, so a composite key takes `30000 / width` keys.
pub(crate) fn chunk_of(width: usize) -> usize {
    (30_000 / width.max(1)).clamp(1, BIND_CHUNK)
}

/// `slot AND node` (just `node` when the slot is empty).
fn and_in(slot: &mut Option<Node>, node: Node) {
    *slot = Some(match slot.take() {
        Some(held) => held.and(node),
        None => node,
    });
}

/// `a AND b` of two optional conditions: whichever is there when only one is.
fn and_opts(a: Option<Node>, b: Option<Node>) -> Option<Node> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.and(b)),
        (a, b) => a.or(b),
    }
}

/// `list` with `item` pushed unless it is there already.
fn push_new<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// The statements a batch of preloaders sends, merged by shape: includes whose
/// statement differs only in its key list are one entry with the union of their keys.
#[doc(hidden)]
#[derive(Default)]
pub struct Plan {
    entries: Vec<PlanEntry>,
    followers: Vec<Follower>,
    /// Shapes a later round will ask for again (the leaf of a nested level): an entry of such a
    /// shape waits while other statements are pending, so the later ask joins it (Rails'
    /// `Preloader::Batch` holds a loader back while another can still load its class).
    expected: Vec<SelectAst>,
}

/// Called after each round of statements with everything fetched so far; adds the next
/// round's statements (a hop-by-hop through preload).
/// Makes the statement for a chunk of keys.
type BuildFn = Box<dyn Fn(&[Bind]) -> SelectAst + Send + Sync>;

type Follower = Box<dyn Fn(&Fetched, &mut Plan) + Send + Sync>;

struct PlanEntry {
    /// What tells two statements of one shape apart (see [`ScopeLoads::tag`]).
    tag: String,
    shape: SelectAst,
    keys: Vec<Bind>,
    /// The keys held, for merging; built when a second ask merges in (`None` before).
    seen: Option<FxHashSet<BindKey>>,
    build: BuildFn,
    /// Sent already: a later ask for the same shape is a new statement.
    ran: bool,
}

impl Plan {
    /// Ask for the rows of `keys` (already distinct) read by the statement `shape` (its key
    /// list empty); `build` makes the statement for a chunk of keys. A new entry takes the keys
    /// without hashing each one.
    pub(crate) fn add_distinct(&mut self, shape: SelectAst, keys: Vec<Bind>, build: BuildFn) {
        self.add_inner(shape, keys, build, "", true);
    }

    /// As [`Plan::add_distinct`], for any `keys`, and a statement that only merges with one of
    /// the same `tag`.
    pub(crate) fn add_tagged(
        &mut self,
        shape: SelectAst,
        keys: Vec<Bind>,
        build: BuildFn,
        tag: &str,
    ) {
        self.add_inner(shape, keys, build, tag, false);
    }

    fn add_inner(
        &mut self,
        shape: SelectAst,
        keys: Vec<Bind>,
        build: BuildFn,
        tag: &str,
        distinct: bool,
    ) {
        let at = if let Some(at) = self.entries.iter().position(|entry| {
            !entry.ran
                && entry.tag == tag
                && (entry.shape == shape || star_twin(&entry.shape, &shape))
        }) {
            // A middle stage (`t.*`) and a plain read of the same table share one statement
            // (Rails' preloader reads `t.*` once for both): the one that names its columns
            // stays, the middle stage finds its keys by name.
            if is_star(&self.entries[at].shape) && !is_star(&shape) {
                self.entries[at].shape = shape;
                self.entries[at].build = build;
            }
            at
        } else {
            let mut entry = PlanEntry {
                tag: tag.to_owned(),
                shape,
                keys: Vec::new(),
                seen: None,
                build,
                ran: false,
            };
            if distinct {
                entry.keys = keys;
                self.entries.push(entry);
                return;
            }
            self.entries.push(entry);
            self.entries.len() - 1
        };
        let entry = &mut self.entries[at];
        let seen = entry.seen.get_or_insert_with(|| {
            let mut set =
                FxHashSet::with_capacity_and_hasher(entry.keys.len() + keys.len(), <_>::default());
            set.extend(entry.keys.iter().map(bkey));
            set
        });
        entry.keys.reserve(keys.len());
        for key in keys {
            if seen.insert(bkey(&key)) {
                entry.keys.push(key);
            }
        }
    }

    /// Note that a later round will ask for `shape` again: see [`Plan::expected`].
    pub(crate) fn expect(&mut self, shape: SelectAst) {
        if !self.expected.contains(&shape) {
            self.expected.push(shape);
        }
    }

    /// Run `follow` after every round (it must be idempotent past its last stage).
    pub(crate) fn follow(&mut self, follow: Follower) {
        self.followers.push(follow);
    }

    /// Send one statement per shape (per `BIND_CHUNK` keys), then the rounds the followers ask for.
    pub(crate) async fn run<E: Executor>(mut self, db: &E) -> Result<Fetched> {
        let mut fetched = Fetched::default();
        loop {
            let mut sent = false;
            // An entry of an expected shape waits while any other statement is pending.
            let others = self
                .entries
                .iter()
                .any(|entry| !entry.ran && !self.expected.contains(&entry.shape));
            let held: Vec<bool> = self
                .entries
                .iter()
                .map(|entry| others && self.expected.contains(&entry.shape))
                .collect();
            for (entry, held) in self.entries.iter_mut().zip(held) {
                if entry.ran || held {
                    continue;
                }
                entry.ran = true;
                sent = true;
                let mut rows = Vec::new();
                let width = entry
                    .keys
                    .first()
                    .map_or(1, |key| split_bind(key.clone()).len());
                for chunk in entry.keys.chunks(chunk_of(width)) {
                    let ast = (entry.build)(chunk);
                    if !ast.is_empty_set() {
                        let statement = crate::render::select(&ast, db.dialect())?;
                        let mut read =
                            Names::of_list(&ast.columns).rows(db.__fetch(statement).await?)?;
                        read.splice(..0, rows);
                        rows = read;
                    }
                }
                fetched.entries.push((entry.shape.clone(), rows));
            }
            if !sent {
                break;
            }
            if self.followers.is_empty() {
                if self.entries.iter().any(|entry| !entry.ran) {
                    continue;
                }
                break;
            }
            let before = self.entries.len();
            let followers = std::mem::take(&mut self.followers);
            for follower in &followers {
                follower(&fetched, &mut self);
            }
            // A follower may ask for followers of its own (the third level of a nest): keep them.
            let added = std::mem::take(&mut self.followers);
            self.followers = followers;
            self.followers.extend(added);
            if self.entries.len() == before && !self.entries.iter().any(|entry| !entry.ran) {
                break;
            }
        }
        Ok(fetched)
    }
}

/// The rows a [`Plan`] read, by statement shape.
#[doc(hidden)]
#[derive(Default)]
pub struct Fetched {
    entries: Vec<(SelectAst, Vec<crate::driver::Row>)>,
    /// The chains walked so far (`walk_stages`): a through preload plans and reads one walk.
    walks: Mutex<Vec<Walk>>,
}

/// A walk: (relation, from, stage), owners, the shapes walked, the entries then held, the result.
type Walk = (
    (std::any::TypeId, usize, usize),
    Vec<Bind>,
    Vec<SelectAst>,
    usize,
    Arc<Walked>,
);

impl Fetched {
    /// Whether a statement of this shape has been sent.
    pub(crate) fn has(&self, shape: &SelectAst) -> bool {
        self.entries.iter().any(|(known, _)| known == shape)
    }

    pub(crate) fn rows(&self, shape: &SelectAst) -> impl Iterator<Item = &crate::driver::Row> {
        // The statement itself; only when none ran, the twin that reads the same rows with
        // named columns (see `Plan::add_tagged`).
        let exact = self.entries.iter().any(|(known, _)| known == shape);
        self.entries
            .iter()
            .filter(move |(known, _)| {
                if exact {
                    known == shape
                } else {
                    star_twin(known, shape)
                }
            })
            .flat_map(|(_, rows)| rows.iter())
    }
}

/// A statement that reads `t.*` of its table (a middle stage of a through chain).
const fn is_star(shape: &SelectAst) -> bool {
    matches!(shape.columns.as_slice(), [Node::TableStar(..)])
}

/// Two statements that differ only in the columns, one of them reading `t.*`.
fn star_twin(a: &SelectAst, b: &SelectAst) -> bool {
    if is_star(a) == is_star(b) {
        return false;
    }
    // The shape of a plain read holds a placeholder key term (`col = 0`) a middle stage's does not.
    let bare = |ast: &SelectAst| {
        let mut ast = ast.clone();
        ast.columns.clear();
        ast.filter = ast.filter.take().and_then(|filter| {
            Node::from_terms(
                filter
                    .terms()
                    .into_iter()
                    .filter(|term| {
                        !matches!(
                            term,
                            Node::Binary(_, BinOp::Eq, right)
                                if matches!(right.as_ref(), Node::Bind(Bind::I64(0)))
                        )
                    })
                    .collect(),
            )
        });
        ast
    };
    bare(a) == bare(b)
}

/// How many target rows a relation reaches from one source row.
#[doc(hidden)]
pub trait Cardinality: Send + Sync + 'static {
    /// Whether the relation reaches at most one row from a source row.
    const SINGLE: bool;
    /// `T`, `Option<T>` or `Vec<T>`.
    type Wrap<T: Clone + Debug + Send + Sync + 'static>: Clone + Debug + Send + Sync + 'static;
    #[doc(hidden)]
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        model: &'static str,
    ) -> Result<Self::Wrap<T>>;
    /// `collect` undone: the rows of a loaded relation.
    #[doc(hidden)]
    fn items<T: Clone + Debug + Send + Sync + 'static>(value: Self::Wrap<T>) -> Vec<T>;
    /// `of` on each item.
    #[doc(hidden)]
    fn map<A, B>(wrapped: Self::Wrap<A>, of: impl FnMut(A) -> B) -> Self::Wrap<B>
    where
        A: Clone + Debug + Send + Sync + 'static,
        B: Clone + Debug + Send + Sync + 'static;
    /// What `record.related(rel)` answers: a [`Query`], or a [`ReadonlyQuery`](crate::ReadonlyQuery)
    /// for a relation declared `readonly`.
    #[doc(hidden)]
    type Rows<M: Model>;
    #[doc(hidden)]
    fn rows<M: Model>(query: Query<M>) -> Self::Rows<M>;
    /// [`Cardinality::Rows`] for the target of the relation `R`: the load list also carries the mark
    /// of a relation declared `strict_loading`.
    #[doc(hidden)]
    type RowsIn<R: Relation<Card = Self>>;
    #[doc(hidden)]
    fn rows_in<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        owner: Option<&R::Source>,
    ) -> Self::RowsIn<R>
    where
        Self: Sized;
    /// The load set `L` of rows read lazily through an owner, with the slot of the inverse `I` in
    /// front when `I` reaches one row (the owner is in hand: Rails' `inverse_of`).
    #[doc(hidden)]
    type LazySeed<I: Relation<Card = Self>, L: LoadSet<I::Source>>: LoadSet<I::Source>
    where
        Self: Sized;
    #[doc(hidden)]
    fn lazy_seed<I: Relation<Card = Self>, L: LoadSet<I::Source>>(
        owner: Option<&I::Target>,
        loads: L,
    ) -> Self::LazySeed<I, L>
    where
        Self: Sized;
    /// The mark a row carries when a record in `strict_loading!(mode: :n_plus_one_only)` read it lazily
    /// (Rails `Association#set_strict_loading`): a collection's rows are strict, a single row takes the mode on.
    #[doc(hidden)]
    type Below<M: Model>: Load<M> + Default;
    /// [`Cardinality::RowsIn`] with [`Cardinality::Below`] on every row.
    #[doc(hidden)]
    type RowsInN<R: Relation<Card = Self>>;
    #[doc(hidden)]
    fn rows_in_n<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        owner: Option<&R::Source>,
    ) -> Self::RowsInN<R>
    where
        Self: Sized;
    /// What `record.related(rel)` answers for a record in the strict-loading mode `X`. It is looked up
    /// on the cardinality, so that the compiler points at the argument when that is no relation.
    #[doc(hidden)]
    type RowsOf<R: Relation<Card = Self>, X: StrictMode>;
    #[doc(hidden)]
    fn rows_of<R: Relation<Card = Self>, X: StrictMode>(rows: X::Rows<R>) -> Self::RowsOf<R, X>
    where
        Self: Sized;
    /// The wrapped form of exactly one item.
    #[doc(hidden)]
    fn single<T: Clone + Debug + Send + Sync + 'static>(item: T) -> Self::Wrap<T>;
    /// The load set `N` of an `I` row's own relations, with the slot of the inverse `I`
    /// in front when `I` reaches one row: the inverse of a `has_many` is a `belongs_to`
    /// and is shared; a `has_many` inverse is not (Rails' `has_many_inversing`).
    #[doc(hidden)]
    type Seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>: LoadSet<I::Source>
    where
        Self: Sized;
    /// The values of [`Cardinality::Seed`]: `owner` goes in the inverse slot.
    #[doc(hidden)]
    fn seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>(
        owner: &I::Target,
        nested: N::Values,
    ) -> <Self::Seed<I, N> as LoadSet<I::Source>>::Values
    where
        Self: Sized;
}

/// Exactly one row (`belongs_to` over a NOT NULL key).
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct One;
/// At most one row (`has_one`, or `belongs_to` over a nullable key).
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct OptionalOne;
/// Any number of rows (`has_many`).
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct Many;

/// A record of a `#[model(wire)]` model, alone or with loaded relations: what a wire format writes and reads.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no wire format",
    note = "the model of the record needs `#[model(wire)]`"
)]
pub trait WireRow: Clone + Send + Sync + 'static {
    type Model: Model;
    type Loads: LoadSet<Self::Model>;
    fn __parts(&self) -> (&Self::Model, <Self::Loads as LoadSet<Self::Model>>::Values);
    fn __join(model: Self::Model, values: <Self::Loads as LoadSet<Self::Model>>::Values) -> Self;
}

/// The rows of a relation to at most one record, shared by [`One`] and [`OptionalOne`].
macro_rules! single_rows {
    () => {
        const SINGLE: bool = true;
        type Rows<M: Model> = Query<M, M, M::DefaultLoads>;
        fn rows<M: Model>(query: Query<M>) -> Self::Rows<M> {
            query.with_loads(M::__default_loads())
        }
        type LazySeed<I: Relation<Card = Self>, L: LoadSet<I::Source>> = (Seeded<I>, L);
        fn lazy_seed<I: Relation<Card = Self>, L: LoadSet<I::Source>>(
            owner: Option<&I::Target>,
            loads: L,
        ) -> (Seeded<I>, L) {
            (Seeded::lazy(owner), loads)
        }
        type Below<M: Model> = NPlusOneMark;
        type RowsInN<R: Relation<Card = Self>> =
            Query<R::Target, R::Target, (NPlusOneMark, LazyLoads<R>)>;
        fn rows_in_n<R: Relation<Card = Self>>(
            query: Query<R::Target>,
            owner: Option<&R::Source>,
        ) -> Self::RowsInN<R> {
            query.with_loads((
                NPlusOneMark,
                <R::Inv as Inverse<R>>::lazy(owner, <R::Target as Model>::__default_loads()),
            ))
        }
        type RowsIn<R: Relation<Card = Self>> = Query<R::Target, R::Target, LazyLoads<R>>;
        fn rows_in<R: Relation<Card = Self>>(
            query: Query<R::Target>,
            owner: Option<&R::Source>,
        ) -> Self::RowsIn<R> {
            query.with_loads(<R::Inv as Inverse<R>>::lazy(
                owner,
                <R::Target as Model>::__default_loads(),
            ))
        }
    };
}

impl Cardinality for One {
    type RowsOf<R: Relation<Card = Self>, X: StrictMode> = X::Rows<R>;
    fn rows_of<R: Relation<Card = Self>, X: StrictMode>(rows: X::Rows<R>) -> X::Rows<R> {
        rows
    }

    single_rows!();
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = T;
    fn single<T: Clone + Debug + Send + Sync + 'static>(item: T) -> T {
        item
    }
    fn items<T: Clone + Debug + Send + Sync + 'static>(value: T) -> Vec<T> {
        vec![value]
    }
    type Seed<I: Relation<Card = Self>, N: LoadSet<I::Source>> = (Seeded<I>, N);
    fn seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>(
        owner: &I::Target,
        nested: N::Values,
    ) -> (I::Target, N::Values) {
        (owner.clone(), nested)
    }
    fn map<A, B>(wrapped: Self::Wrap<A>, mut of: impl FnMut(A) -> B) -> Self::Wrap<B>
    where
        A: Clone + Debug + Send + Sync + 'static,
        B: Clone + Debug + Send + Sync + 'static,
    {
        of(wrapped)
    }
    fn collect<T: Clone + Debug + Send + Sync>(items: Vec<T>, model: &'static str) -> Result<T> {
        items
            .into_iter()
            .next()
            .ok_or_else(|| Error::not_found(model))
    }
}

impl Cardinality for OptionalOne {
    type RowsOf<R: Relation<Card = Self>, X: StrictMode> = X::Rows<R>;
    fn rows_of<R: Relation<Card = Self>, X: StrictMode>(rows: X::Rows<R>) -> X::Rows<R> {
        rows
    }

    single_rows!();
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = Option<T>;
    fn single<T: Clone + Debug + Send + Sync + 'static>(item: T) -> Option<T> {
        Some(item)
    }
    fn items<T: Clone + Debug + Send + Sync + 'static>(value: Option<T>) -> Vec<T> {
        value.into_iter().collect()
    }
    type Seed<I: Relation<Card = Self>, N: LoadSet<I::Source>> = (Seeded<I>, N);
    fn seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>(
        owner: &I::Target,
        nested: N::Values,
    ) -> (Option<I::Target>, N::Values) {
        (Some(owner.clone()), nested)
    }
    fn map<A, B>(wrapped: Self::Wrap<A>, of: impl FnMut(A) -> B) -> Self::Wrap<B>
    where
        A: Clone + Debug + Send + Sync + 'static,
        B: Clone + Debug + Send + Sync + 'static,
    {
        wrapped.map(of)
    }
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        _model: &'static str,
    ) -> Result<Option<T>> {
        Ok(items.into_iter().next())
    }
}

/// A relation declared `readonly` (Rails `-> { readonly }`): it reaches what `C` reaches,
/// and every row it loads is a [`Readonly`](crate::Readonly) one. No inverse slot is seeded.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct Frozen<C>(std::marker::PhantomData<fn() -> C>);

impl<C: Cardinality> Cardinality for Frozen<C> {
    type RowsOf<R: Relation<Card = Self>, X: StrictMode> = X::Rows<R>;
    fn rows_of<R: Relation<Card = Self>, X: StrictMode>(rows: X::Rows<R>) -> X::Rows<R> {
        rows
    }

    const SINGLE: bool = C::SINGLE;
    type Rows<M: Model> = crate::query::ReadonlyQuery<M>;
    fn rows<M: Model>(query: Query<M>) -> Self::Rows<M> {
        query.readonly()
    }
    type RowsIn<R: Relation<Card = Self>> = crate::query::ReadonlyQuery<R::Target>;
    fn rows_in<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        _owner: Option<&R::Source>,
    ) -> Self::RowsIn<R> {
        query.readonly()
    }
    type LazySeed<I: Relation<Card = Self>, L: LoadSet<I::Source>> = L;
    fn lazy_seed<I: Relation<Card = Self>, L: LoadSet<I::Source>>(
        _owner: Option<&I::Target>,
        loads: L,
    ) -> L {
        loads
    }
    type Below<M: Model> = C::Below<M>;
    type RowsInN<R: Relation<Card = Self>> =
        crate::query::ReadonlyQuery<R::Target, R::Target, (C::Below<R::Target>, ())>;
    fn rows_in_n<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        _owner: Option<&R::Source>,
    ) -> Self::RowsInN<R> {
        query.with_loads((C::Below::default(), ())).readonly()
    }
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = C::Wrap<crate::query::Readonly<T>>;
    fn single<T: Clone + Debug + Send + Sync + 'static>(item: T) -> Self::Wrap<T> {
        C::single(crate::query::Readonly::new(item))
    }
    fn items<T: Clone + Debug + Send + Sync + 'static>(value: Self::Wrap<T>) -> Vec<T> {
        let rows = C::items(value).into_iter();
        rows.map(crate::query::Readonly::__into_row).collect()
    }
    type Seed<I: Relation<Card = Self>, N: LoadSet<I::Source>> = N;
    fn seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>(
        _owner: &I::Target,
        nested: N::Values,
    ) -> N::Values {
        nested
    }
    fn map<A, B>(wrapped: Self::Wrap<A>, mut of: impl FnMut(A) -> B) -> Self::Wrap<B>
    where
        A: Clone + Debug + Send + Sync + 'static,
        B: Clone + Debug + Send + Sync + 'static,
    {
        C::map(wrapped, |row| {
            crate::query::Readonly::new(of(row.into_writable()))
        })
    }
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        model: &'static str,
    ) -> Result<Self::Wrap<T>> {
        C::collect(
            items.into_iter().map(crate::query::Readonly::new).collect(),
            model,
        )
    }
}

impl<C: SingleCard> SingleCard for Frozen<C> {}

impl Cardinality for Many {
    type RowsOf<R: Relation<Card = Self>, X: StrictMode> = X::Rows<R>;
    fn rows_of<R: Relation<Card = Self>, X: StrictMode>(rows: X::Rows<R>) -> X::Rows<R> {
        rows
    }

    const SINGLE: bool = false;
    type Rows<M: Model> = Query<M, M, M::DefaultLoads>;
    fn rows<M: Model>(query: Query<M>) -> Self::Rows<M> {
        query.with_loads(M::__default_loads())
    }
    type LazySeed<I: Relation<Card = Self>, L: LoadSet<I::Source>> = L;
    fn lazy_seed<I: Relation<Card = Self>, L: LoadSet<I::Source>>(
        _owner: Option<&I::Target>,
        loads: L,
    ) -> L {
        loads
    }
    type Below<M: Model> = CollectionMark;
    type RowsInN<R: Relation<Card = Self>> =
        Query<R::Target, R::Target, (CollectionMark, LazyLoads<R>)>;
    fn rows_in_n<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        owner: Option<&R::Source>,
    ) -> Self::RowsInN<R> {
        query.with_loads((
            CollectionMark,
            <R::Inv as Inverse<R>>::lazy(owner, <R::Target as Model>::__default_loads()),
        ))
    }
    type RowsIn<R: Relation<Card = Self>> = Query<R::Target, R::Target, LazyLoads<R>>;
    fn rows_in<R: Relation<Card = Self>>(
        query: Query<R::Target>,
        owner: Option<&R::Source>,
    ) -> Self::RowsIn<R> {
        query.with_loads(<R::Inv as Inverse<R>>::lazy(
            owner,
            <R::Target as Model>::__default_loads(),
        ))
    }
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = Vec<T>;
    fn single<T: Clone + Debug + Send + Sync + 'static>(item: T) -> Vec<T> {
        vec![item]
    }
    fn items<T: Clone + Debug + Send + Sync + 'static>(value: Vec<T>) -> Vec<T> {
        value
    }
    type Seed<I: Relation<Card = Self>, N: LoadSet<I::Source>> = N;
    fn seed<I: Relation<Card = Self>, N: LoadSet<I::Source>>(
        _owner: &I::Target,
        nested: N::Values,
    ) -> N::Values {
        nested
    }
    fn map<A, B>(wrapped: Self::Wrap<A>, of: impl FnMut(A) -> B) -> Self::Wrap<B>
    where
        A: Clone + Debug + Send + Sync + 'static,
        B: Clone + Debug + Send + Sync + 'static,
    {
        wrapped.into_iter().map(of).collect()
    }
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        _model: &'static str,
    ) -> Result<Vec<T>> {
        Ok(items)
    }
}

/// The decoder [`Hop::key`] holds for a relation whose key is `K`.
#[doc(hidden)]
#[inline(always)]
pub fn decode_key<K: SqlType>(row: &crate::driver::Row, index: usize) -> Result<Option<Bind>> {
    match K::decode(row, index) {
        Ok(Some(key)) => Ok(Some(key.to_bind())),
        Ok(None) => Ok(None),
        Err(failed) => Err(failed),
    }
}

/// One link of a relation: `to_table.to_col = from_table.from_col`, and when `extra` is
/// set `extra.0.extra.1 = 'extra.2'` too (the type column of a polymorphic link).
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Hop {
    /// The table the link starts from.
    pub from_table: &'static str,
    /// The column read on it.
    pub from_col: &'static str,
    /// The table the link reaches.
    pub to_table: &'static str,
    /// The model of the rows the link reaches (`None`: the join table of a `many_to_many`).
    pub model: Option<&'static str>,
    /// The columns of that model when it is a `select_star` one ([`Model::STAR_COLUMNS`]).
    pub star: Option<&'static [ColumnInfo]>,
    /// The column compared on it.
    pub to_col: &'static str,
    /// `(table, type column, stored type)`.
    pub extra: Option<(&'static str, &'static str, &'static str)>,
    /// The relation's own scope on the rows this link reaches.
    pub scope: HopScope,
    /// The further `(from column, to column)` pairs of a composite link: the link
    /// compares `to_col = from_col` and each pair here, in key order. Empty for a link of one
    /// column.
    pub rest: &'static [(&'static str, &'static str)],
    /// Reads this link's key (its `from_col` / `to_col`) from a row as a [`Bind`]; stamped from the
    /// relation's key type, so a hop-by-hop preload decodes keys of tables it has no
    /// model for.
    pub key: Option<KeyFn>,
    /// The association whose last link this is (the outermost: a `through` ends in its source's).
    pub rel: Option<std::any::TypeId>,
}

/// The typed scope of a relation (`scope = |q| q.filter(..).order(..)`): a condition on
/// the rows the link reaches, the order they come in and `distinct`. It applies on preload,
/// join, `related`, `exists`/`any`/`missing` and `dependent`.
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct HopScope {
    /// The condition (`AND`ed into the join's `ON` or the statement's `WHERE`).
    pub filter: Option<Node>,
    /// The ordering of loaded rows; a join ignores it, as Rails does.
    pub order: Vec<OrderAst>,
    /// `SELECT DISTINCT` of loaded rows.
    pub distinct: bool,
    /// The scope calls `reorder`: its order replaces the one the link already had (a default
    /// scope's), as Rails' `-> { reorder(..) }`.
    pub reordering: bool,
    /// A construct a relation scope cannot hold (a join, ..).
    pub pending: Option<&'static str>,
    /// `limit` of the rows the relation reaches from one owner: read through
    /// `related` only.
    pub limit: Option<u64>,
    /// `offset`, as `limit`.
    pub offset: Option<u64>,
    /// Joins the scope adds (`-> { left_joins(:comments).where(..) }`), as `limit`.
    pub joins: Vec<crate::ast::JoinAst>,
    /// Join text the scope adds (`-> { joins("LEFT OUTER JOIN ..") }`): written as given after the link.
    pub raw_joins: Vec<String>,
    /// `unscope(:order)` ran in the scope: the order of the links before this one
    /// goes, as Rails' `-> { unscope(:order) }` on a `through` does.
    pub unorders: bool,
    /// The link is a `has_one`: a `through` chain that runs over it keeps the first row (in
    /// the link's order) per owner before it takes the next step (Rails' `has_one` preloader).
    pub first: bool,
    /// `annotate` notes: written on the statements that read the rows the link
    /// reaches (`related` and a preload), not on a join. Not part of `is_empty`: a join
    /// ignores them.
    pub annotations: Vec<&'static str>,
    /// Those of `annotations` that a joined read of the relation writes: its own scope's and the
    /// target's default scope's, not those of the relations a `through` names (Rails).
    pub own_annotations: Vec<&'static str>,
    /// Those of the target's default scope.
    pub default_annotations: Vec<&'static str>,
    /// The `#[soft_delete]` column of the link's target: its `IS NULL` term is in `filter`
    /// and `with_deleted` / `only_deleted` know which term to lift.
    pub soft: Option<&'static str>,
    /// The terms the target's `default_scope` adds over its own `raw()` conditions: what
    /// [`Deleted::Unscoped`] takes off the link.
    pub unscopable: Vec<Node>,
    /// The joins the target's `default_scope` adds (a scope that joins): what
    /// [`Deleted::Unscoped`] takes off the link with the terms.
    pub unscopable_joins: Vec<crate::ast::JoinAst>,
    /// The terms of `filter` that come from the target's default scope: `related` writes them
    /// before the owner's key, as Rails merges the association's scope over the target's own
    /// (`target_scope.merge!(association_scope)`).
    pub lead: Option<Node>,
    /// `GROUP BY` of a scope that groups (`-> { group(:title) }`, via `Grouped::records`): read
    /// through `related` and a preload only; a join refuses it (see [`GROUPED_SCOPE`]).
    pub group_by: Vec<Node>,
    /// `HAVING` of that grouped scope.
    pub having: Option<Node>,
    /// The scope preloads (`-> { includes(:tagging) }`): planned once the link's rows are in.
    pub loads: Option<ScopeLoads>,
    /// Tables the scope names with `references` (`-> { references(:foo) }`): carried to the
    /// relation the link reads (Rails `firm.association_with_references.references_values`).
    pub references: Vec<String>,
}

/// What a relation scope preloads, erased: given the rows its link read, it plans the
/// statements of the nested loads (Rails reads a scope's `includes` after the rows it scopes).
#[doc(hidden)]
#[derive(Clone)]
pub struct ScopeLoads {
    /// The relations the scope preloads: two scopes with equal statements but other preloads
    /// are other loaders (Rails' `LoaderQuery` compares the preload values).
    pub tag: String,
    plan: std::sync::Arc<dyn Fn(&[&crate::driver::Row], &mut Plan) + Send + Sync>,
    models: std::sync::Arc<dyn Fn(&dyn std::any::Any, &mut Plan) + Send + Sync>,
}

impl std::fmt::Debug for ScopeLoads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ScopeLoads({})", self.tag)
    }
}

impl PartialEq for ScopeLoads {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag
    }
}

impl ScopeLoads {
    fn of<M: Model, L: LoadSet<M>>(loads: L, inverse: Option<&'static str>) -> Option<Self> {
        // A declared `inverse_of` already holds the relation the scope preloads (Rails'
        // automatic scope inversing seeds it from the rows that were read), so there is
        // nothing left to load.
        let names = loads.relation_names();
        if L::SIZE == 0 || inverse.is_some_and(|inverse| names.iter().all(|n| *n == inverse)) {
            return None;
        }
        let tag = names.join(",");
        let for_rows = loads.clone();
        let for_models = loads;
        Some(Self {
            tag,
            plan: std::sync::Arc::new(move |rows, plan| {
                let models: Vec<M> = rows
                    .iter()
                    .filter_map(|row| M::__from_row(row, 0).ok())
                    .collect();
                if !models.is_empty() {
                    for_rows.plan(&models, plan);
                }
            }),
            models: std::sync::Arc::new(move |models, plan| {
                if let Some(models) = models.downcast_ref::<Vec<M>>()
                    && !models.is_empty()
                {
                    for_models.plan(models, plan);
                }
            }),
        })
    }
}

/// Why a join, `exists` or `includes` refuses a relation scope that groups.
pub(crate) const GROUPED_SCOPE: &str =
    "a relation scope that groups (`group` / `having`) is read through `related` and preload only";

/// What `with_deleted` / `only_deleted` ask of a relation's load or join.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deleted {
    /// Soft-deleted rows too: every soft link of the chain loses `deleted_at IS NULL`.
    With,
    /// Soft-deleted rows only: the target link reads `deleted_at IS NOT NULL`.
    Only,
    /// Without the target's `default_scope` (Rails `Target.unscoped { .. }`): the terms
    /// the default scope added leave the target link; the single-table-inheritance `type IN (..)`
    /// and the soft-delete term stay, as `Model::unscoped` keeps them.
    Unscoped,
}

/// Apply `deleted` to the links of a chain.
pub(crate) fn apply_deleted(hops: &mut [Hop], deleted: Option<Deleted>) {
    let Some(deleted) = deleted else { return };
    let last = hops.len().saturating_sub(1);
    if deleted == Deleted::Unscoped {
        if let Some(hop) = hops.last_mut() {
            for term in std::mem::take(&mut hop.scope.unscopable) {
                hop.scope.filter = hop.scope.filter.take().and_then(|f| f.without_term(&term));
            }
            let joined = std::mem::take(&mut hop.scope.unscopable_joins);
            hop.scope.joins.retain(|join| !joined.contains(join));
        }
        return;
    }
    for (at, hop) in hops.iter_mut().enumerate() {
        let Some(column) = hop.scope.soft else {
            continue;
        };
        let live = Node::IsNull(Box::new(Node::column(hop.to_table, column)));
        if deleted == Deleted::Only && at != last {
            continue;
        }
        hop.scope.filter = hop.scope.filter.take().and_then(|f| f.without_term(&live));
        if deleted == Deleted::Only {
            let marked = Node::IsNotNull(Box::new(Node::column(hop.to_table, column)));
            and_in(&mut hop.scope.filter, marked);
        }
    }
}

/// Why a relation whose scope reads one owner (`limit`, `offset`, an instance scope) cannot be joined, preloaded or used in `exists`.
#[doc(hidden)]
pub const OWNER_ONLY: &str =
    "a relation scope with limit, offset or an owner argument reads one owner: use `record.related(..)`";

/// Why a write (`dependent`, a through or habtm writer) refuses a link whose scope joins another
/// table: the write would drop the join and touch rows the read never reaches.
#[doc(hidden)]
pub const WRITE_SCOPE_JOINS: &str =
    "a write along a relation whose scope joins another table would drop the join: read the rows with `record.related(..)` and write them yourself";

/// Why a `dependent` over a `through` refuses a join model's scope with `limit`, `offset` or
/// `having`: the write would drop them and touch rows the read never reaches.
#[doc(hidden)]
pub const WRITE_SCOPE_CUT: &str =
    "a `dependent` over a `through` whose scope has a limit, an offset or a having would drop them: read the rows with `record.related(..)` and write them yourself";

impl HopScope {
    /// Whether the scope changes nothing.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.filter.is_none()
            && self.order.is_empty()
            && !self.reordering
            && !self.distinct
            && self.pending.is_none()
            && self.limit.is_none()
            && self.offset.is_none()
            && self.joins.is_empty()
            && self.group_by.is_empty()
            && self.having.is_none()
    }

    /// What the relation scope's `unscope` took off (Rails `unscope_values`) leaves the default
    /// scope under it: every condition for `Clause::Where` (the owner key is the link's `ON`,
    /// not a scope condition), the conditions on a column for `unscope(column)`.
    fn unscope(
        &mut self,
        clauses: &[crate::ast::Clause],
        columns: &[(&'static str, &'static str)],
    ) {
        if clauses.contains(&crate::ast::Clause::Where) {
            self.filter = None;
        }
        for (table, column) in columns {
            if let Some(filter) = self.filter.take() {
                self.filter = filter.without_conditions_on(table, column);
            }
        }
    }

    /// The relation's own scope over the target's default scope (Rails `scope.merge!`): a
    /// condition on a column the default scope also tests replaces it, so
    /// `-> { where(skimmer: [true, false]) }` reads past `default_scope { where(skimmer: true) }`.
    fn merge_over(&mut self, other: Self) {
        self.merge_filter(other.filter.clone(), true);
        self.merge_rest(other);
    }

    fn merge_filter(&mut self, other: Option<Node>, replace: bool) {
        self.filter = if replace {
            crate::query::merge_terms(self.filter.take(), other)
        } else {
            and_opts(self.filter.take(), other)
        };
    }

    fn merge_rest(&mut self, other: Self) {
        if other.reordering {
            self.order = other.order;
            self.reordering = true;
        } else {
            self.order.extend(other.order);
        }
        self.distinct |= other.distinct;
        self.pending = self.pending.or(other.pending);
        self.loads = other.loads.or_else(|| self.loads.take());
        self.limit = other.limit.or(self.limit);
        self.offset = other.offset.or(self.offset);
        self.joins.extend(other.joins);
        for text in other.raw_joins {
            push_new(&mut self.raw_joins, text);
        }
        self.group_by.extend(other.group_by);
        self.having = and_opts(self.having.take(), other.having);
        self.unorders |= other.unorders;
        for note in other.annotations {
            crate::ast::add_note(&mut self.annotations, note);
        }
        for note in other.own_annotations {
            crate::ast::add_note(&mut self.own_annotations, note);
        }
        for name in other.references {
            push_new(&mut self.references, name);
        }
    }
}

/// The links of a relation a `through` names, as part of the chain that runs over them: their
/// annotations are no longer the relation's own.
#[doc(hidden)]
#[must_use]
pub fn chained_hops(mut hops: Vec<Hop>) -> Vec<Hop> {
    for hop in &mut hops {
        hop.scope
            .own_annotations
            .clone_from(&hop.scope.default_annotations);
    }
    hops
}

/// The scope of the link a `through` relation runs over, when it takes the owner (`has_many
/// :comments, ->(developer) { where(..) }`, `has_many :ratings, through: :comments`): its
/// condition on the middle table joins the read of `owner`'s target rows.
#[doc(hidden)]
#[must_use]
pub fn through_owner_scope<R: Relation, T: Model>(query: Query<T>, owner: &R::Source) -> Query<T> {
    let Some(scope) = R::OWNER_SCOPE else {
        return query;
    };
    match scope(Query::<R::Target>::raw(), owner).into_ast().filter {
        Some(node) => query.filter_node(node),
        None => query,
    }
}

/// [`through_owner_scope`] over the link `R`, when that link takes the owner.
#[doc(hidden)]
#[must_use]
pub const fn link_scope_merge<R: Relation, T: Model>() -> Option<LinkMerge<R, T>> {
    if R::OWNER_SCOPED {
        Some(through_owner_scope::<R, T>)
    } else {
        None
    }
}

type LinkMerge<R, T> = fn(Query<T>, &<R as Relation>::Source) -> Query<T>;

/// The blank and the scoped select of an owner-scoped link (`None`: the link reads no owner).
#[doc(hidden)]
pub type LinkScope = Option<(SelectAst, SelectAst)>;

/// What a `through` relation's owner-scoped link builds for `owner`.
#[doc(hidden)]
pub fn link_scope_ast<L: Relation>(owner: &L::Source) -> LinkScope {
    Some(crate::query::owner_scope_ast::<L>(owner))
}

/// The links of `R` with its own key decoder on each that names none, and its name on the last.
#[doc(hidden)]
#[must_use]
pub fn keyed_hops<R: Relation>(mut hops: Vec<Hop>, key: KeyFn) -> Vec<Hop> {
    let own = std::any::TypeId::of::<R>();
    for hop in &mut hops {
        hop.key.get_or_insert(key);
        hop.rel.get_or_insert(own);
    }
    if let Some(last) = hops.last_mut() {
        last.rel = Some(own);
    }
    hops
}

/// Mark the last link of `hops` as readable from one owner only (an instance scope).
#[doc(hidden)]
pub fn owner_only_last(hops: &mut [Hop]) {
    if let Some(last) = hops.last_mut() {
        last.scope.pending = last.scope.pending.or(Some(OWNER_ONLY));
    }
}

/// Give the last link of `hops` the scope `f` builds on a fresh query of the target.
#[doc(hidden)]
pub fn scope_last<M: Model, S, L: LoadSet<M>>(
    hops: &mut [Hop],
    f: fn(Query<M>) -> Query<M, S, L>,
    inverse: Option<&'static str>,
) {
    // The default scope is already on the link (`default_hop_scope`).
    let (ast, loads) = f(Query::<M>::raw()).into_ast_and_loads();
    let (clauses, columns) = (ast.unscoped.clone(), ast.unscoped_columns.clone());
    let mut scope = hop_scope_of(ast);
    scope.own_annotations.clone_from(&scope.annotations);
    scope.loads = ScopeLoads::of::<M, L>(loads, inverse);
    // `unscope(:order)` drops the order of the links before this one.
    scope.unorders = clauses.contains(&crate::ast::Clause::Order);
    if let Some(last) = hops.last_mut() {
        // An `unscope` inside the scope acts on the default scope under it (Rails'
        // `Merger` applies the scope's `unscope_values` first).
        last.scope.unscope(&clauses, &columns);
        last.scope.merge_over(scope);
    }
}

/// Give the first link of `hops` that reaches `M`'s table the scope `f` builds on a fresh query
/// of `M` (a `scope_on` on a `through` relation: the condition sits on an intermediate link).
#[doc(hidden)]
#[allow(clippy::expect_used, reason = "invariant documented at use")]
pub fn scope_link<M: Model, S>(hops: &mut [Hop], f: fn(Query<M>) -> Query<M, S>) {
    let scope = hop_scope_of(f(Query::<M>::raw()).into_ast());
    let link = hops
        .iter_mut()
        .find(|hop| hop.to_table == M::TABLE)
        // reason: the macro emits `scope_on` only for a model the declared relation reaches.
        .expect("`scope_on` names a model no link of the relation reaches");
    link.scope.merge_over(scope);
}

/// Take the terms `M`'s `default_scope` adds off a select (`Target.unscoped { .. }`).
pub(crate) fn lift_default_scope<M: Model>(ast: &mut SelectAst) {
    let scope = default_hop_scope::<M>();
    for term in scope.unscopable {
        ast.filter = ast.filter.take().and_then(|f| f.without_term(&term));
    }
    ast.joins
        .retain(|join| !scope.unscopable_joins.contains(join));
}

/// The scope of a link to a model with a `default_scope`: `scoped` is its query with the scope,
/// `base` the bare one (its STI and soft-delete terms are the model's, not the scope's).
fn declared_scope(scoped: SelectAst, base: SelectAst) -> HopScope {
    let mut scope = hop_scope_of(scoped);
    let base = base.filter.map(Node::terms).unwrap_or_default();
    let added: Vec<Node> = scope
        .filter
        .clone()
        .map(Node::terms)
        .unwrap_or_default()
        .into_iter()
        .filter(|term| !base.contains(term))
        .collect();
    scope.lead = Node::from_terms(added.clone());
    scope.unscopable = added;
    scope.unscopable_joins.clone_from(&scope.joins);
    scope.own_annotations.clone_from(&scope.annotations);
    scope.default_annotations.clone_from(&scope.annotations);
    scope
}

/// The default scope of `M` as the scope of the link that reaches it: every
/// consumer of a relation (preload, join, `related`, `exists`, `dependent`) reads it.
#[doc(hidden)]
#[must_use]
#[inline(always)]
pub fn default_hop_scope<M: Model>() -> HopScope {
    // A single-table-inheritance subtype's `type IN (..)` is part of `raw()`, so a link to it
    // reads the same condition in a preload, a join and a through hop.
    let mut scope = if M::SCOPED {
        declared_scope(
            M::__default_scope(Query::<M>::raw()).into_ast(),
            Query::<M>::raw().into_ast(),
        )
    } else if const { M::STI || M::SOFT_DELETE.is_some() } {
        hop_scope_of(Query::<M>::raw().into_ast())
    } else {
        HopScope::default()
    };
    scope.soft = M::SOFT_DELETE;
    scope
}

fn hop_scope_of(ast: SelectAst) -> HopScope {
    let owner_shaped = ast.limit.is_some() || ast.offset.is_some();
    let pending = ast.pending.or_else(|| {
        (ast.lock.is_some()
            || !ast.set_ops.is_empty()
            || !ast.ctes.is_empty()
            || ast.from.is_some())
        .then_some("a relation scope may filter, order, use distinct, limit, offset and joins only")
    });
    HopScope {
        filter: ast.filter,
        order: ast.order,
        reordering: ast.reordering,
        distinct: ast.distinct,
        pending: pending.or_else(|| owner_shaped.then_some(OWNER_ONLY)),
        limit: ast.limit,
        offset: ast.offset,
        joins: ast.joins,
        raw_joins: ast.raw_joins,
        unorders: false,
        first: false,
        annotations: ast.annotations,
        own_annotations: Vec::new(),
        default_annotations: Vec::new(),
        soft: None,
        unscopable: Vec::new(),
        unscopable_joins: Vec::new(),
        lead: None,
        group_by: ast.group_by,
        having: ast.having,
        loads: None,
        references: ast.references,
    }
}

/// Marks the last link of `hops` as a `has_one`'s (see [`HopScope::first`]).
#[doc(hidden)]
pub const fn first_last(hops: &mut [Hop]) {
    if let Some(hop) = hops.last_mut() {
        hop.scope.first = true;
    }
}

/// Order, `DISTINCT` and annotations of the scopes along `hops`, target link first.
pub(crate) fn apply_scope_shape(ast: &mut SelectAst, hops: &[Hop]) {
    // One joined statement for all the links: Rails writes the relation's own notes alone.
    if let Some(last) = hops.last() {
        for note in &last.scope.own_annotations {
            ast.annotate(note);
        }
    }
    let mut ordered = true;
    for (at, hop) in hops.iter().enumerate().rev() {
        if ordered {
            ast.order.extend(hop.scope.order.iter().cloned());
        }
        // Rails' `add_constraints` takes `distinct` from the chain's head (the relation's own
        // scope) only; a link before it contributes where, order, joins and includes.
        if at + 1 == hops.len() {
            ast.distinct |= hop.scope.distinct;
            for name in &hop.scope.references {
                push_new(&mut ast.references, name.clone());
            }
        }
        ast.group_by.extend(hop.scope.group_by.iter().cloned());
        if let Some(having) = &hop.scope.having {
            and_in(&mut ast.having, having.clone());
        }
        for text in &hop.scope.raw_joins {
            push_new(&mut ast.raw_joins, text.clone());
        }
        // `unscope(:order)` in this link's scope drops the order of the links before it.
        ordered &= !hop.scope.unorders;
    }
}

impl PartialEq for Hop {
    fn eq(&self, other: &Self) -> bool {
        let same_key = match (self.key, other.key) {
            (Some(a), Some(b)) => std::ptr::fn_addr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.from_table == other.from_table
            && self.from_col == other.from_col
            && self.to_table == other.to_table
            && self.to_col == other.to_col
            && self.extra == other.extra
            && self.scope == other.scope
            && self.rest == other.rest
            && same_key
    }
}

impl Hop {
    /// Whether the link compares more than one column pair.
    pub(crate) const fn is_composite(&self) -> bool {
        !self.rest.is_empty()
    }

    /// The columns read on the `from` side, in key order.
    pub(crate) fn source_cols(&self) -> Vec<&'static str> {
        std::iter::once(self.from_col)
            .chain(self.rest.iter().map(|(f, _)| *f))
            .collect()
    }

    /// The columns compared on the `to` side, in key order.
    pub(crate) fn to_cols(&self) -> Vec<&'static str> {
        std::iter::once(self.to_col)
            .chain(self.rest.iter().map(|(_, t)| *t))
            .collect()
    }

    /// The `from` columns of `table` as one expression: the column, or the row `(a, b)`.
    pub(crate) fn source_node(&self, table: &'static str) -> Node {
        crate::model::key_columns_node(table, &self.source_cols())
    }

    /// The `to` columns of `table` as one expression.
    pub(crate) fn to_node(&self, table: &'static str) -> Node {
        crate::model::key_columns_node(table, &self.to_cols())
    }

    /// `(to column, value)` for each component of `key` (a bound key, a row when composite).
    pub(crate) fn to_sets(&self, key: Bind) -> Vec<(&'static str, Bind)> {
        self.to_cols().into_iter().zip(split_bind(key)).collect()
    }

    /// `(from column, value)` for each component of `key`.
    pub(crate) fn source_sets(&self, key: Bind) -> Vec<(&'static str, Bind)> {
        self.source_cols()
            .into_iter()
            .zip(split_bind(key))
            .collect()
    }

    /// `to_table.to_col = key` (`AND` over the components of a composite key).
    pub(crate) fn to_eq(&self, table: &'static str, key: Bind) -> Node {
        eq_sets(table, self.to_sets(key))
    }

    /// `from_table.from_col = key`.
    pub(crate) fn source_eq(&self, table: &'static str, key: Bind) -> Node {
        eq_sets(table, self.source_sets(key))
    }

    /// The `ON` condition joining `to_table` to `from_table`, target column first as Rails
    /// writes it.
    pub(crate) fn on(&self) -> Node {
        let on = self.on_as(self.from_table, self.to_table);
        match &self.scope.filter {
            Some(filter) => on.and(filter.clone()),
            None => on,
        }
    }
}

impl Hop {
    /// As [`Hop::on`], with the tables read under other names: `from` for the source side,
    /// `to` for the target side (an alias).
    pub(crate) fn on_as(&self, from: &'static str, to: &'static str) -> Node {
        let mut on = link_eq(self, from, to);
        if let Some((table, column, stored)) = self.extra {
            let holder = if table == self.to_table { to } else { from };
            on = if table == self.to_table {
                extra_node((holder, column, stored)).and(on)
            } else {
                on.and(extra_node((holder, column, stored)))
            };
        }
        on
    }
}

/// The components of a bound key: a row's items, or the bind itself.
pub(crate) fn split_bind(key: Bind) -> Vec<Bind> {
    match key {
        Bind::Row(items) => items,
        one => vec![one],
    }
}

/// `table.column = bind` for each pair, `AND`ed (Rails' text for a composite key).
fn eq_sets(table: &'static str, sets: Vec<(&'static str, Bind)>) -> Node {
    sets.into_iter()
        .map(|(c, b)| match b {
            Bind::Null(_) => Node::IsNull(Box::new(Node::column(table, c))),
            b => Node::column(table, c).binary(BinOp::Eq, Node::Bind(b)),
        })
        .reduce(Node::and)
        .unwrap_or(Node::Bind(Bind::Bool(true)))
}

/// `to.to_col = from.from_col` for every column pair of the link, `AND`ed in key order.
fn link_eq(hop: &Hop, from: &'static str, to: &'static str) -> Node {
    std::iter::once((hop.from_col, hop.to_col))
        .chain(hop.rest.iter().copied())
        .map(|(f, t)| Node::column(to, t).binary(BinOp::Eq, Node::column(from, f)))
        .reduce(Node::and)
        .unwrap_or(Node::Bind(Bind::Bool(true)))
}

/// `a OR b OR ..` as a balanced tree: SQLite refuses an expression nested deeper than 1000, and
/// a left-deep chain of thousands of keys is that deep (and recurses that deep in the renderer).
pub(crate) fn balanced_or(mut terms: Vec<Node>) -> Node {
    if terms.is_empty() {
        return Node::Bind(Bind::Bool(false));
    }
    while terms.len() > 1 {
        let mut next = Vec::with_capacity(terms.len().div_ceil(2));
        let mut it = terms.into_iter();
        while let Some(left) = it.next() {
            next.push(match it.next() {
                Some(right) => left.binary(BinOp::Or, right),
                None => left,
            });
        }
        terms = next;
    }
    terms.remove(0)
}

/// `first IN (keys)`; for a composite `first` (a row) `(a = ? AND b = ?) OR (..)`, the text
/// Rails writes for a composite key. A long list of rows is `(a, b) IN (VALUES ..)`, which the
/// database plans quickly; a key with a NULL part needs its `IS NULL`.
pub(crate) fn in_keys(first: Node, keys: impl Iterator<Item = Bind>) -> Node {
    let keys: Vec<Bind> = keys.collect();
    let null_part = |key: &Bind| matches!(key, Bind::Row(parts) if parts.iter().any(|p| matches!(p, Bind::Null(_))));
    match first {
        Node::Row(_)
            if keys.len() > crate::render::LONG_ROW_LIST && !keys.iter().any(null_part) =>
        {
            Node::In {
                expr: Box::new(first),
                list: keys
                    .into_iter()
                    .map(|key| Node::Row(split_bind(key).into_iter().map(Node::Bind).collect()))
                    .collect(),
                negated: false,
            }
        }
        Node::Row(columns) => balanced_or(
            keys.into_iter()
                .map(|key| {
                    columns
                        .iter()
                        .cloned()
                        .zip(split_bind(key))
                        .map(|(c, b)| match b {
                            // A nullable key component holding NULL is `IS NULL`.
                            Bind::Null(_) => Node::IsNull(Box::new(c)),
                            b => c.binary(BinOp::Eq, Node::Bind(b)),
                        })
                        .reduce(Node::and)
                        .unwrap_or(Node::Bind(Bind::Bool(true)))
                })
                .collect(),
        ),
        one => Node::In {
            expr: Box::new(one),
            list: keys.into_iter().map(Node::Bind).collect(),
            negated: false,
        },
    }
}

/// `first = key`; for a composite `first` (a row) `a = ? AND b = ?`.
pub(crate) fn eq_key(first: Node, key: Bind) -> Node {
    match first {
        Node::Row(_) => in_keys(first, std::iter::once(key)),
        one => one.binary(BinOp::Eq, Node::Bind(key)),
    }
}

/// `left = right`; for two rows `a = x AND b = y` (the text Rails writes).
pub(crate) fn eq_nodes(left: Node, right: Node) -> Node {
    match (left, right) {
        (Node::Row(l), Node::Row(r)) => l
            .into_iter()
            .zip(r)
            .map(|(l, r)| l.binary(BinOp::Eq, r))
            .reduce(Node::and)
            .unwrap_or(Node::Bind(Bind::Bool(true))),
        (l, r) => l.binary(BinOp::Eq, r),
    }
}

/// The select columns an expression stands for: a row's columns, or the column.
pub(crate) fn flat_columns(node: Node) -> Vec<Node> {
    match node {
        Node::Row(items) => items,
        one => vec![one],
    }
}

fn extra_node((table, column, stored): (&'static str, &'static str, &'static str)) -> Node {
    Node::column(table, column).binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned())))
}

/// The `JOIN`s that reach the target of a relation from its source, in order.
/// The deprecated associations using `relation` reaches: itself, when declared
/// `deprecated`, with `context`, and the ones its `through` chain passes over.
#[doc(hidden)]
#[must_use]
pub fn uses_of<R: Relation>(
    _relation: R,
    context: crate::ast::UseContext,
) -> Vec<crate::ast::AssociationUse> {
    uses_of_type::<R>(context)
}

/// [`uses_of`] with the relation named by its type.
#[doc(hidden)]
#[must_use]
pub fn uses_of_type<R: Relation>(
    context: crate::ast::UseContext,
) -> Vec<crate::ast::AssociationUse> {
    const { RelationFacts::of::<R>() }.uses(context)
}

/// [`uses_of`] for a hop of a `through` chain: what it reports carries the context of
/// the outermost `through` association.
#[doc(hidden)]
#[must_use]
pub fn uses_inside<R: Relation>(
    _relation: R,
    outer: crate::ast::UseContext,
) -> Vec<crate::ast::AssociationUse> {
    const { RelationFacts::of::<R>() }.uses_within(outer, Some(outer))
}

pub(crate) fn push_forward_joins<R: Relation>(
    ast: &mut SelectAst,
    left: bool,
    alias_target: bool,
    deleted: Option<Deleted>,
    from: Option<&'static str>,
    target_alias: Option<&'static str>,
) -> &'static str {
    ast.reports
        .extend(uses_of_type::<R>(crate::ast::UseContext::Join));
    let mut hops = R::hops();
    apply_deleted(&mut hops, deleted);
    push_hops(
        ast,
        &hops,
        plural_name::<R>,
        left,
        alias_target,
        from,
        target_alias,
    )
}

/// [`push_forward_joins`] of a relation's links; `plural` is its `plural_name`.
#[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
fn push_hops(
    ast: &mut SelectAst,
    hops: &[Hop],
    plural: fn() -> &'static str,
    left: bool,
    alias_target: bool,
    from: Option<&'static str>,
    target_alias: Option<&'static str>,
) -> &'static str {
    // A table the chain reaches again (the source table, or one a join already brought in)
    // is read under an alias, one per extra visit. The target is the
    // table typed columns name, so it keeps its own name.
    // Rails' `JoinDependency`: the same association from the same table is one join, and an outer join
    // shares the links it passes with those of an earlier outer one; anything else reads its tables
    // again, under an alias.
    let start = from.unwrap_or_else(|| hops.first().map_or(ast.table, |hop| hop.from_table));
    let path: Vec<std::any::TypeId> = hops.iter().filter_map(|hop| hop.rel).collect();
    // An `eager_load` that has no name to give reads the target's columns by its table's own name.
    let named = alias_target || target_alias.is_some();
    let mut skip = 0;
    let mut resume = start;
    if let Some((at, joins)) = joined_links(ast, hops, start, &path, left, named) {
        for &join in &joins {
            let join = &mut ast.joins[join];
            join.left &= left;
            // Only `joins` and `left_joins` alias their target.
            join.asked |= alias_target;
            join.eager |= !alias_target;
        }
        let last = &mut ast.joins[joins[at]];
        resume = last.alias.unwrap_or(last.table);
        if at + 1 == hops.len() {
            if let Some(link) = &mut last.link {
                link.target = true;
            }
            return resume;
        }
        skip = at + 1;
    }
    let mut used = ast.names_read();
    // The target keeps its own name; going back from it, a link's table that is taken by the
    // source, an earlier join or a later link is read under an alias, as Rails aliases the
    // `through` tables (`member_details_members_join`).
    let mut tables: Vec<&'static str> = hops.iter().map(|hop| hop.to_table).collect();
    let mut target_taken = tables.last().is_some_and(|last| used.contains(last));
    // A join (not the source table) already reads the target's table: `joins` and `left_joins`
    // read this one under an alias, as Rails does (`follower_favorite_reference_jobs_friendships`).
    // The source table cannot be aliased (typed columns name it), nor can an eager load's.
    // A nested `eager_load` names its alias the way Rails' `alias_tracker` does
    // (`author_addresses_authors`), the caller passes it in `target_alias`.
    // A plain `joins` back to the query's own table (`Post.joins(comments: :post)`) is aliased too
    // (`posts_comments`): its columns are the root's, which is how Rails reads the name, and
    // `join_alias` is the typed way to filter on the aliased read.
    if target_taken
        && (alias_target || target_alias.is_some())
        && (alias_target
            || target_alias.is_some()
            || tables.last().is_some_and(|last| *last != ast.table))
    {
        if let Some(at) = tables.len().checked_sub(1) {
            // Rails' `alias_candidate`: `<relation plural>_<table the chain starts from>`
            // (`children_categories`), counted `_2`, `_3` when taken (`relation.rb` JoinDependency).
            tables[at] = target_alias.unwrap_or_else(|| {
                rails_alias(&format!("{}_{}", plural(), hops[0].from_table), &used)
            });
        }
        target_taken = false;
    }
    if let Some(last) = tables.last() {
        used.push(last);
    }
    for at in (skip..hops.len().saturating_sub(1)).rev() {
        if used.contains(&hops[at].to_table) {
            // An eager load names a chain link as Rails does, `<table>_<parent>_join`
            // (`developers_projects_projects_join`); the other joins keep `table_n`.
            tables[at] = if target_alias.is_some() || ast.alias == Some(hops[at].to_table) {
                chain_link_alias(hops[at].to_table, hops[0].from_table, &used)
            } else {
                fresh_alias(hops[at].to_table, &used)
            };
        }
        used.push(tables[at]);
    }
    let added = ast.joins.len();
    let mut from_name = resume;
    if target_taken {
        // The target is the table the query reads (or one it already joined) and cannot be
        // aliased: typed columns name it by its own name.
        ast.pending = Some("a join to a table the query already reads needs an alias: `eager_load_as` or `join_alias`");
    }
    for (hop_at, (hop, name)) in hops.iter().zip(tables).enumerate().skip(skip) {
        if !hop.scope.group_by.is_empty() || hop.scope.having.is_some() {
            ast.pending = Some(GROUPED_SCOPE);
        }
        if let Some(why) = hop.scope.pending {
            ast.pending = Some(why);
        }
        // A scope that joins: Rails keeps the conditions on the link's own table in its
        // `ON`, then reads the scope's joins, and the conditions on their tables go to the `ON`
        // of the last of them.
        let (on, tail) = if hop.scope.joins.is_empty() && hop.scope.raw_joins.is_empty() {
            (on_named(hop, from_name, name), None)
        } else {
            scope_join_on(hop, from_name, name).map_or((None, None), |(on, tail)| (Some(on), tail))
        };
        // Join text the scope adds follows the link; the conditions that are not on the
        // link's own table go to the statement's `WHERE`, where Rails reads them.
        let tail = if hop.scope.raw_joins.is_empty() {
            tail
        } else {
            for text in &hop.scope.raw_joins {
                push_new(&mut ast.raw_joins, text.clone());
            }
            if let Some(extra) = tail {
                and_in(&mut ast.filter, extra);
            }
            None
        };
        let on = on.unwrap_or_else(|| {
            ast.pending = Some(ALIASED_SCOPE);
            hop.on_as(from_name, name)
        });
        ast.joins.push(JoinAst {
            left,
            assoc: (hop_at + 1 == hops.len()).then(plural),
            alias: (name != hop.to_table).then_some(name),
            link: path.get(..=hop_at).map(|path| crate::ast::JoinLink {
                start,
                path: path.to_vec(),
                target: hop_at + 1 == hops.len(),
                shared: left,
            }),
            ..plain_join(hop.to_table, on)
        });
        if !hop.scope.joins.is_empty() {
            let from = ast.joins.len();
            let mut taken = ast.names_read();
            if let Some(why) = scope_mixed_term(hop) {
                ast.pending = Some(why);
            }
            match scope_joins_of(hop, name, &mut taken, hop_at + 1 < hops.len()) {
                Ok(joins) => ast.joins.extend(joins),
                Err(why) => ast.pending = Some(why),
            }
            if let (Some(tail), Some(last)) = (tail, ast.joins[from..].last_mut()) {
                last.on = std::mem::replace(&mut last.on, Node::Const(true)).and(tail);
            }
        }
        from_name = name;
    }
    if !alias_target {
        for join in &mut ast.joins[added..] {
            (join.asked, join.eager) = (false, true);
        }
    }
    from_name
}

/// The joins `ast` has for the first links of `hops`, a relation read from `start` whose links belong to the
/// associations of `path`: how far they go, and where each is. The whole relation is there when it was
/// joined before; an outer join finds the longest part an outer one made, short of another
/// association's target.
fn joined_links(
    ast: &SelectAst,
    hops: &[Hop],
    start: &'static str,
    path: &[std::any::TypeId],
    left: bool,
    named: bool,
) -> Option<(usize, Vec<usize>)> {
    if path.len() != hops.len() || ast.joins.is_empty() {
        return None;
    }
    let last = hops.len().checked_sub(1)?;
    (0..hops.len()).rev().find_map(|at| {
        ast.joins.iter().enumerate().find_map(|(index, join)| {
            let link = join.link.as_ref()?;
            let whole = at == last && link.target;
            let usable = whole || (left && join.left && link.shared);
            if !usable
                || link.start != start
                || link.path != path[..=at]
                || (at == last && !named && join.alias.is_some())
            {
                return None;
            }
            links_to(ast, hops, start, path, at, index).map(|joins| (at, joins))
        })
    })
}

/// The joins that lead from `start` to `ast.joins[index]`, which is link `at` of `hops`.
fn links_to(
    ast: &SelectAst,
    hops: &[Hop],
    start: &'static str,
    path: &[std::any::TypeId],
    at: usize,
    index: usize,
) -> Option<Vec<usize>> {
    let join = &ast.joins[index];
    let reads = |from| {
        hop_join_on(&hops[at], from, join.alias.unwrap_or(join.table))
            .is_some_and(|on| on == join.on)
    };
    if at == 0 {
        return reads(start).then(|| vec![index]);
    }
    ast.joins[..index]
        .iter()
        .enumerate()
        .find_map(|(before, from)| {
            let link = from.link.as_ref()?;
            if link.start != start
                || link.path != path[..at]
                || !reads(from.alias.unwrap_or(from.table))
            {
                return None;
            }
            let mut joins = links_to(ast, hops, start, path, at - 1, before)?;
            joins.push(index);
            Some(joins)
        })
}

/// The `ON` of `hop` with its source read as `from` and its target as `name`; a scope on a
/// target under an alias names the alias. `None` when the scope is not one `retable` rewrites.
fn hop_join_on(hop: &Hop, from: &'static str, name: &'static str) -> Option<Node> {
    if hop.scope.joins.is_empty() {
        on_named(hop, from, name)
    } else {
        scope_join_on(hop, from, name).map(|(on, _)| on)
    }
}

/// The `ON` of a link read under `name`: its key and its whole scope condition (no scope joins).
fn on_named(hop: &Hop, from: &'static str, name: &'static str) -> Option<Node> {
    if name == hop.to_table && from == hop.from_table {
        return Some(hop.on());
    }
    let mut on = hop.on_as(from, name);
    if let Some(filter) = &hop.scope.filter {
        on = on.and(filter.retable(hop.to_table, name)?);
    }
    Some(on)
}

/// The `ON` of a link whose scope joins, and the conditions of the scope that name other
/// tables than the link's target: the first is `key AND <own conditions>`, the second goes to the
/// `ON` of the scope's last join. Both name the target as `name`, and `None` is a condition that
/// cannot be written so.
fn scope_join_on(
    hop: &Hop,
    from: &'static str,
    name: &'static str,
) -> Option<(Node, Option<Node>)> {
    let mut on = hop.on_as(from, name);
    let mut others: Option<Node> = None;
    if let Some(filter) = &hop.scope.filter {
        for term in filter.clone().terms() {
            // Rails' `JoinAssociation` asks the term's first attribute: a term on the link's
            // table stays in its `ON`; one on another table, a mix that starts there, and a
            // term with no attribute at all (a constant, raw SQL) go to the scope's last join.
            let own = matches!(
                term.columns_of().first(),
                Some(Node::Column { table, .. }) if *table == hop.to_table
            );
            let term = if name == hop.to_table {
                term
            } else {
                term.retable(hop.to_table, name)?
            };
            if own {
                on = on.and(term);
            } else {
                and_in(&mut others, term);
            }
        }
    }
    Some((on, others))
}

/// The joins `hop`'s scope adds to its table, read as `link`, each under a name `taken` does not hold. A table the
/// statement already reads is joined under Rails' alias (`alias_tracker.rb`): the second read is
/// `<plural association name>_<link table>` (`posts_comments`), the third `..._2`, the fourth
/// `..._3`, cut to 63 bytes; a link in the middle of a `through` chain adds `_join` to the base. The scope's conditions keep naming the table, as Rails leaves them,
/// and the join's own `ON` follows the alias. `Err` when the join cannot be rewritten.
fn scope_joins_of(
    hop: &Hop,
    link: &'static str,
    taken: &mut Vec<&'static str>,
    intermediate: bool,
) -> std::result::Result<Vec<JoinAst>, &'static str> {
    let mut out = Vec::new();
    for join in &hop.scope.joins {
        let mut join = join.clone();
        let name = join.alias.unwrap_or(join.table);
        if taken.contains(&name) {
            let mut base = format!("{}_{}", join.assoc.unwrap_or(join.table), hop.to_table);
            if intermediate {
                // A link in the middle of a `through` chain is a join (`join_dependency.rb`).
                base.push_str("_join");
            }
            let alias = rails_alias(&base, taken);
            join.on = join.on.retable(name, alias).ok_or(SCOPE_JOIN_TAKEN)?;
            join.alias = Some(alias);
        }
        if link != hop.to_table {
            // The scope's own joins reach from the link's table.
            join.on = join.on.retable(hop.to_table, link).ok_or(ALIASED_SCOPE)?;
        }
        taken.push(join.alias.unwrap_or(join.table));
        out.push(join);
    }
    Ok(out)
}

/// The `ON` of `hop` read from `from` into `to`, an alias the caller chose, and the joins its scope
/// adds after it. Conditions on the link's own table stay in its `ON` under the alias; the
/// others go to the `ON` of the scope's last join, as in an unaliased link. `Err` names what the
/// statement cannot spell.
pub(crate) fn aliased_link(
    hop: &Hop,
    from: &'static str,
    to: &'static str,
    taken: &mut Vec<&'static str>,
) -> std::result::Result<(Node, Vec<JoinAst>), &'static str> {
    const UNREWRITTEN: &str = "an aliased join along a relation whose scope this does not rewrite";
    let mut on = hop.on_as(from, to);
    let mut tail: Option<Node> = None;
    if let Some(filter) = &hop.scope.filter {
        for term in filter.clone().terms() {
            let own = hop.scope.joins.is_empty()
                || matches!(
                    term.columns_of().first(),
                    Some(Node::Column { table, .. }) if *table == hop.to_table
                );
            let term = term.retable(hop.to_table, to).ok_or(UNREWRITTEN)?;
            if own {
                on = on.and(term);
            } else {
                and_in(&mut tail, term);
            }
        }
    }
    taken.push(to);
    if let Some(why) = scope_mixed_term(hop) {
        return Err(why);
    }
    let mut joins = scope_joins_of(hop, to, taken, false)?;
    if let (Some(tail), Some(last)) = (tail, joins.last_mut()) {
        last.on = std::mem::replace(&mut last.on, Node::Const(true)).and(tail);
    }
    Ok((on, joins))
}

/// Why a scope whose condition on the link's own table also names a table the scope joins cannot
/// be placed: Rails keeps it in the link's `ON`, which comes before that join.
const MIXED_SCOPE_TERM: &str =
    "a relation scope condition that names both the link's table and a table the scope joins";

/// A scope term whose first column is on the link's own table (so it stays in the link's `ON`)
/// but that also names a table the scope joins, which the link's `ON` cannot see yet.
fn scope_mixed_term(hop: &Hop) -> Option<&'static str> {
    let filter = hop.scope.filter.as_ref()?;
    let joined: Vec<&str> = hop
        .scope
        .joins
        .iter()
        .map(|j| j.alias.unwrap_or(j.table))
        .collect();
    filter
        .clone()
        .terms()
        .into_iter()
        .any(|term| {
            let columns = term.columns_of();
            matches!(columns.first(), Some(Node::Column { table, .. }) if *table == hop.to_table)
                && columns
                    .iter()
                    .any(|c| matches!(c, Node::Column { table, .. } if joined.contains(table)))
        })
        .then_some(MIXED_SCOPE_TERM)
}

/// The longest alias Postgres accepts (`table_alias_length`, 63). SQLite takes 64 (Rails'
/// `max_identifier_length`), but an eager load's joins are named when the query is built, before
/// any database is known, so one spelling serves both: the two differ only for an alias of
/// exactly 64 bytes or more.
const ALIAS_LENGTH: usize = 63;

/// Rails' `AliasTracker#aliased_table_for` name for a table read again: `base` cut to the alias
/// length the first time, then `<base cut to length - 2>_<count>` from the second.
fn rails_alias(base: &str, taken: &[&'static str]) -> &'static str {
    // Cut at a byte count, back to a character boundary, as Postgres does with an identifier.
    let cut = |text: &str, len: usize| {
        let mut end = len.min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text[..end].replace('.', "_")
    };
    let first = cut(base, ALIAS_LENGTH);
    if !taken.contains(&first.as_str()) {
        return intern(first);
    }
    let mut count = 2;
    loop {
        let candidate = format!("{}_{count}", cut(base, ALIAS_LENGTH - 2));
        if !taken.contains(&candidate.as_str()) {
            return intern(candidate);
        }
        count += 1;
    }
}

/// The name Rails gives a `through` / habtm chain link whose table is taken
/// (`join_dependency.rb`'s `table_alias_for(reflection, parent, true)`): `<table>_<parent>_join`,
/// the parent being the table the whole link starts from.
fn chain_link_alias(table: &str, parent: &str, taken: &[&'static str]) -> &'static str {
    rails_alias(&format!("{table}_{parent}_join"), taken)
}

/// Rails' `reflection.plural_name` of `R`: a collection's name is plural already, a singular
/// relation's is pluralized.
pub(crate) fn plural_name<R: Relation>() -> &'static str {
    // `name.to_s.pluralize` for every kind (`reflection.rb`): a name that is plural already
    // stays, `following` becomes `followings`.
    intern(crate::error::pluralize(R::NAME))
}

/// A table a relation scope joins that the statement already reads (Rails aliases it; a typed
/// scope names its tables, so it is refused).
const SCOPE_JOIN_TAKEN: &str = "a relation scope joins a table the statement already reads";

/// A link whose condition names a table the chain reads under an alias cannot be spelled.
const ALIASED_SCOPE: &str =
    "a relation scope on a table that a `through` chain reads twice needs an alias";

/// `table` under a name `used` does not hold: `table_1`, `table_2`, ...
fn fresh_alias(table: &'static str, used: &[&'static str]) -> &'static str {
    let mut n = 1;
    let name = loop {
        let candidate = format!("{table}_{n}");
        if !used.contains(&candidate.as_str()) {
            break candidate;
        }
        n += 1;
    };
    intern(name)
}

/// A name that lives as long as the program, one copy per spelling.
pub(crate) fn intern(name: String) -> &'static str {
    static NAMES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<&'static str>>> =
        std::sync::OnceLock::new();
    let mut names = NAMES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(existing) = names.get(name.as_str()) {
        return existing;
    }
    let leaked: &'static str = Box::leak(name.into_boxed_str());
    names.insert(leaked);
    leaked
}

/// The links of `hops` as a `disable_joins` read: each link's table, the columns it is
/// found by and the columns the next link reads, with the type tests and the scope of its own.
pub(crate) fn disabled_joins(hops: &[Hop], owner: Bind) -> crate::ast::DisabledJoins {
    let last = hops.len().saturating_sub(1);
    let mut links = Vec::with_capacity(hops.len());
    for (at, hop) in hops.iter().enumerate() {
        let mut filter: Option<Node> = None;
        let mut and = |node: Node| and_in(&mut filter, node);
        // A polymorphic link tests the type column of the table it holds: the reached table
        // here, the table it starts from in the statement of the link before.
        if let Some(extra) = hop.extra
            && extra.0 == hop.to_table
        {
            and(extra_node(extra));
        }
        if let Some(next) = hops.get(at + 1)
            && let Some(extra) = next.extra
            && extra.0 != next.to_table
        {
            and(extra_node(extra));
        }
        if let Some(scope) = &hop.scope.filter {
            and(scope.clone());
        }
        links.push(crate::ast::DisabledLink {
            table: hop.to_table,
            key_cols: hop.to_cols(),
            next_cols: hops.get(at + 1).map(Hop::source_cols).unwrap_or_default(),
            filter,
            order: hop.scope.order.clone(),
            distinct: hop.scope.distinct,
            notes: hop.scope.annotations.clone(),
        });
    }
    let memory_order =
        last >= 1 && !hops[last - 1].scope.order.is_empty() && hops[last].scope.order.is_empty();
    crate::ast::DisabledJoins {
        links,
        owner,
        memory_order,
        tail: None,
    }
}

/// `SELECT <columns> FROM <target> JOIN <the links back to the first table>`, where
/// the filter holds the polymorphic type tests. The second value is the first link's
/// column, which the caller correlates with the source.
pub(crate) fn chain_select<R: Relation>(columns: Vec<Node>) -> (SelectAst, Node) {
    chain_select_hops(&R::hops(), <R::Target as Model>::TABLE, columns)
}

/// [`chain_select`] over a list of links.
pub(crate) fn chain_select_hops(
    hops: &[Hop],
    target: &'static str,
    columns: Vec<Node>,
) -> (SelectAst, Node) {
    chain_select_in(hops, target, columns, None)
}

/// [`chain_select_hops`] inside a correlated subquery of a row of `outer`: no table of the
/// chain is read under that name, so the outer reference stays the outer row's.
pub(crate) fn chain_select_in(
    hops: &[Hop],
    target: &'static str,
    columns: Vec<Node>,
    outer: Option<&'static str>,
) -> (SelectAst, Node) {
    let table = hops.last().map_or(target, |hop| hop.to_table);
    let mut used: Vec<&'static str> = vec![table];
    used.extend(outer);
    // A chain that ends in the outer row's own table (`Member.where.missing(:apprentices)`,
    // Rails `members apprentices_members`) reads its target under an alias, so the outer
    // reference keeps the table's own name.
    let target_name = if outer == Some(table) {
        let alias = fresh_alias(table, &used);
        used.push(alias);
        alias
    } else {
        table
    };
    let mut ast = SelectAst::new(target_name, columns);
    ast.model = hops.last().and_then(|hop| hop.model);
    if target_name != table {
        ast.from_table = Some(table);
    }
    // `names[j]` is the name the table link `j - 1` reaches goes by (link `j` starts from
    // it): the target keeps its own name, an earlier visit of one table is read under an alias.
    let mut names: Vec<&'static str> = vec![target_name; hops.len() + 1];
    for j in (1..hops.len()).rev() {
        let t = hops[j].from_table;
        names[j] = if used.contains(&t) {
            fresh_alias(t, &used)
        } else {
            t
        };
        used.push(names[j]);
    }
    if let Some(first) = hops.first() {
        names[0] = first.from_table;
    }
    for j in (1..hops.len()).rev() {
        let hop = &hops[j];
        ast.joins.push(JoinAst {
            alias: (names[j] != hop.from_table).then_some(names[j]),
            ..plain_join(hop.from_table, link_eq(hop, names[j], names[j + 1]))
        });
    }
    for (j, hop) in hops.iter().enumerate() {
        if let Some(extra) = hop.extra {
            let holder = if extra.0 == hop.to_table {
                names[j + 1]
            } else {
                names[j]
            };
            ast.and_filter(extra_node((holder, extra.1, extra.2)));
        }
        if let Some(filter) = &hop.scope.filter {
            if names[j + 1] == hop.to_table {
                ast.and_filter(filter.clone());
            } else if let Some(filter) = filter.retable(hop.to_table, names[j + 1]) {
                // A link read under an alias names the alias in its scope.
                ast.and_filter(filter);
            } else {
                ast.pending = Some(ALIASED_SCOPE);
            }
        }
        if let Some(why) = hop.scope.pending {
            ast.pending = Some(why);
        }
    }
    // The joins a scope adds (`-> { left_joins(:tag).where(..) }`): read by `related`, a
    // preload and `exists`, after the links back to the owner.
    // `names[0]` is the owner's table: read only when the caller joins it or correlates with it.
    let mut taken: Vec<&'static str> = names[1..].to_vec();
    taken.extend(outer);
    for (at, hop) in hops.iter().enumerate().rev() {
        if let Some(why) = scope_mixed_term(hop) {
            ast.pending = Some(why);
        }
        match scope_joins_of(hop, names[at + 1], &mut taken, at + 1 < hops.len()) {
            Ok(joins) => ast.joins.extend(joins),
            Err(why) => ast.pending = Some(why),
        }
        for text in &hop.scope.raw_joins {
            push_new(&mut ast.raw_joins, text.clone());
        }
    }
    let first = hops
        .first()
        .map_or_else(|| Node::column(table, "id"), |hop| hop.to_node(names[1]));
    (ast, first)
}

/// The `EXISTS` of the rows the links `hops` reach from one row of the table the first
/// link starts from (the source side stays an outer reference).
pub(crate) fn reaches(hops: &[Hop], target: &'static str) -> Node {
    let (mut ast, first) = chain_select_in(
        hops,
        target,
        Vec::new(),
        hops.first().map(|hop| hop.from_table),
    );
    if let Some(hop) = hops.first() {
        ast.and_filter(eq_nodes(first, hop.source_node(hop.from_table)));
    }
    Node::Exists {
        query: Box::new(ast),
        negated: false,
    }
}

/// A `has_and_belongs_to_many` relation: two links over a join table that has no model.
/// `attach` and `detach` write its rows.
#[doc(hidden)]
/// Reads a row's key at a column.
pub type KeyFn = fn(&crate::driver::Row, usize) -> Result<Option<Bind>>;

/// Where a collection runs a callback with a database.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum CollectionPoint {
    BeforeAdd = 1,
    AfterAdd = 2,
    BeforeRemove = 4,
    AfterRemove = 8,
}

/// A `before_add`-style collection callback.
pub type CollectionHook<S, T> =
    fn(crate::write::Owner<'_, S>, crate::write::Member<'_, T>) -> Result<()>;

/// A relation's target rows, each with the key of its owner.
/// A target row of `R` with the inverse seeded from `parent` and its nested loads `nested`.
fn reached<R: Relation, N: LoadSet<R::Target>>(
    target: R::Target,
    parent: &R::Source,
    nested: N::Values,
) -> Reached<R, N> {
    <R::Inv as Inverse<R>>::found(&target, parent);
    <<R::Inv as Inverse<R>>::Set<N> as LoadSet<R::Target>>::wrap(
        target,
        <R::Inv as Inverse<R>>::values::<N>(parent, nested),
    )
}

/// [`reached`] for a row another parent still needs: the inverse is seeded on `target`, a clone
/// is wrapped.
fn reached_ref<R: Relation, N: LoadSet<R::Target>>(
    target: &R::Target,
    parent: &R::Source,
    nested: N::Values,
) -> Reached<R, N> {
    <R::Inv as Inverse<R>>::found(target, parent);
    <<R::Inv as Inverse<R>>::Set<N> as LoadSet<R::Target>>::wrap(
        target.clone(),
        <R::Inv as Inverse<R>>::values::<N>(parent, nested),
    )
}

/// Keeps the first row read for each owner (a relation that reaches one row).
fn first_per_owner<T, K: Clone + Eq + std::hash::Hash>(rows: &mut Vec<(T, Option<K>)>) {
    let mut seen = FxHashSet::default();
    rows.retain(|(_, owner)| owner.as_ref().is_none_or(|key| seen.insert(key.clone())));
}

/// The pooled rows as owned targets, each under the key it stands in for.
fn pooled_rows<R: Relation>(pooled: FxHashMap<R::Key, R::Target>) -> OwnedTargets<R> {
    pooled
        .into_iter()
        .map(|(key, target)| (target, Some(key)))
        .collect()
}

/// Each parent's key as a bind (`None` for a parent without one).
fn bind_keys<R: Relation>(parents: &[R::Source]) -> Vec<Option<Bind>> {
    parents
        .iter()
        .map(|parent| R::source_key(parent).map(|key| key.to_bind()))
        .collect()
}

/// The distinct keys of `parents` as binds, in order.
fn distinct_binds<R: Relation>(parents: &[R::Source]) -> Vec<Bind> {
    let binds = parents
        .iter()
        .filter_map(R::source_key)
        .map(|key| key.to_bind());
    distinct_by(binds, bkey)
}

type OwnedTargets<R> = Vec<(<R as Relation>::Target, Option<<R as Relation>::Key>)>;

/// Targets by key, and the distinct keys in order.
type Pooled<R> = (
    FxHashMap<<R as Relation>::Key, <R as Relation>::Target>,
    Vec<<R as Relation>::Key>,
);

/// A `has_and_belongs_to_many` relation (Rails `has_and_belongs_to_many`): a many-to-many link read
/// through a join table that has no model of its own.
pub trait Habtm: Relation {}

/// The scope of a query over a `through` relation's target: the target and the middle table the
/// read joins. A relation read without joins (`disable_joins`) has none.
#[doc(hidden)]
pub trait ThroughScope: Relation {
    /// `(Target, Middle)`.
    type Scope;
}

/// A relation constant such as `Post::comments`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a relation",
    label = "not a relation constant",
    note = "name a relation by its constant, not by text: `Post::comments` (Rails `includes(:comments)`, `joins(:comments)`)",
    note = "relations are declared on the model with `#[has_many(comments: Comment)]` / `#[belongs_to(user: User)]`"
)]
pub trait Relation: Copy + Send + Sync + 'static {
    /// The model the relation is declared on.
    type Source: Model;
    /// The model it reaches.
    type Target: Model;
    /// How many rows it reaches.
    type Card: Cardinality;
    /// The type of the key that links the two tables.
    type Key: SqlType + Eq + Hash;
    /// The relation's name.
    const NAME: &'static str;
    /// `belongs_to`, `has_one`, `has_many` or `has_and_belongs_to_many`.
    #[doc(hidden)]
    const KIND: &'static str;
    /// `deprecated` on the declaration: every use of the relation is reported.
    #[doc(hidden)]
    const DEPRECATED: bool = false;
    /// `strict_loading` on the declaration (Rails `has_many :x, strict_loading: true`): a lazy
    /// `related(..)` of this relation is `Error::StrictLoading`, whatever the owner's mark; a
    /// `includes(..)` preload reads as usual and its rows are not marked.
    #[doc(hidden)]
    const STRICT_LAZY: bool = false;
    /// Declared `strict_loading = false` (Rails `belongs_to :x, strict_loading: false`): the relation reads lazily
    /// whatever the record says, on a strict-by-default model too (`Association#violates_strict_loading?`:
    /// `return reflection.strict_loading? if reflection.options.key?(:strict_loading)`).
    const STRICT_LAZY_OFF: bool = false;
    /// Declared with `through = ..`.
    #[doc(hidden)]
    const THROUGH: bool = false;
    /// Links a row created through `record.related(..)` by a join row: a many-to-many whose writers
    /// exist.
    #[doc(hidden)]
    const LINKS: Option<crate::write::LinkFn> = None;
    /// Whether another relation may take this one as its inverse without naming it: no `through`,
    /// no `foreign_key` of one column, no scope and no `inverse_of = false` (Rails
    /// `can_find_inverse_of_automatically?(reflection, true)`).
    #[doc(hidden)]
    const INVERTIBLE: bool = false;
    /// Declared with `disable_joins`: read one statement per link, no join.
    #[doc(hidden)]
    const DISABLE_JOINS: bool = false;
    /// The column of the target the link finds it by (Rails `association_primary_key`): the
    /// target's key, a `belongs_to`'s `primary_key = ..`, or, for a `through`, its source link's.
    #[doc(hidden)]
    const ASSOCIATION_PRIMARY_KEY: Option<RelColumn>;
    /// The key column of the model the relation is declared on, when it has one.
    #[doc(hidden)]
    const SOURCE_PRIMARY_KEY: Option<RelColumn> = None;
    /// The owner's count column of a `has_many` declared with `counter_cache`.
    #[doc(hidden)]
    const COUNTER_CACHE: Option<RelColumn> = None;
    /// `false` for `counter_cache(active = false)`: the column is named but the association
    /// neither reads nor keeps it (Rails `has_active_cached_counter?`).
    #[doc(hidden)]
    const COUNTER_ACTIVE: bool = true;
    /// The key a record serializes the relation's count under; `None` when a column of that name
    /// already writes it.
    #[doc(hidden)]
    const COUNT_KEY: Option<&'static str> = None;
    /// A `belongs_to` with `counter_cache` and `touch`: given the parent record, the write also
    /// runs the parent's touch callbacks (Rails `target.increment!(touch:)` on a loaded target).
    #[doc(hidden)]
    const COUNTER_TOUCH: bool = false;
    /// The links Rails' `reflection.chain` lists: the relation itself, then (for a `through`)
    /// its source link's chain without the source link, then the `through` link's chain.
    #[doc(hidden)]
    #[must_use]
    fn chain() -> Vec<RelationInfo> {
        vec![RelationInfo::of::<Self>()]
    }
    /// The deprecated relations a `through` chain passes over.
    #[doc(hidden)]
    const NESTED_USES: Option<NestedUses> = None;
    /// Whether the declaration has a `scope`, `scope_with` or `scope_on`.
    #[doc(hidden)]
    const HAS_SCOPE: bool = false;
    /// `autosave` / `autosave = false` on the declaration; `None` when not written.
    #[doc(hidden)]
    const AUTOSAVE: Option<bool> = None;
    /// `validate` / `validate = false` on the declaration; `None` when not written.
    #[doc(hidden)]
    const VALIDATE: Option<bool> = None;
    /// `size(min = n, max = m)` on the declaration: `validates_size_of` bounds.
    #[doc(hidden)]
    const SIZE_MIN: Option<usize> = None;
    /// The upper bound of `size(..)`.
    #[doc(hidden)]
    const SIZE_MAX: Option<usize> = None;
    /// `presence` on the declaration (Rails `validates :players, presence: true`): an empty association is
    /// `blank`. It also sets `SIZE_MIN` to 1.
    #[doc(hidden)]
    const PRESENCE: bool = false;
    /// `before_add = f` on a collection: runs before a record is added, `Err` aborts.
    #[doc(hidden)]
    const BEFORE_ADD: &'static [CollectionHook<Self::Source, Self::Target>] = &[];
    /// `after_add = f`: runs after a record was added.
    #[doc(hidden)]
    const AFTER_ADD: &'static [CollectionHook<Self::Source, Self::Target>] = &[];
    /// `before_remove = f`: runs before a record is removed, `Err` aborts.
    #[doc(hidden)]
    const BEFORE_REMOVE: &'static [CollectionHook<Self::Source, Self::Target>] = &[];
    /// `after_remove = f`: runs after a record was removed.
    #[doc(hidden)]
    const AFTER_REMOVE: &'static [CollectionHook<Self::Source, Self::Target>] = &[];
    /// The points that have a callback with a database (`before_add_in = f`): the sum of their
    /// [`CollectionPoint`]s.
    #[doc(hidden)]
    const POINTS_IN: u8 = 0;
    /// Run the callbacks with a database of `point`, in the order they were written.
    #[doc(hidden)]
    fn __collection_in<E: crate::exec::Primary>(
        _point: CollectionPoint,
        _owner: crate::write::Owner<'_, Self::Source>,
        _member: crate::write::Member<'_, Self::Target>,
        _db: &E,
    ) -> impl Future<Output = Result<()>> + Send {
        std::future::ready(Ok(()))
    }
    /// What `inverse_of = ..` declared: [`NoInverse`] or [`InverseOf`].
    #[doc(hidden)]
    type Inv: Inverse<Self>;
    /// The links from the source table to the target table: one for a plain relation,
    /// one per join of a `through` chain, in order.
    #[doc(hidden)]
    fn hops() -> Vec<Hop>;
    /// The source's value of the first link's column.
    #[doc(hidden)]
    fn source_key(source: &Self::Source) -> Option<Self::Key>;
    /// Declared with `scope_with = |q, owner| ..`: a preload reads it once per owner.
    #[doc(hidden)]
    const OWNER_SCOPED: bool = false;
    /// A `through` whose link declares `scope_with`: the first link reads one statement per
    /// distinct owner scope.
    #[doc(hidden)]
    const LINK_OWNER_SCOPED: bool = false;
    /// The link's scope built on a blank query, and on the one `owner` scopes (see [`link_scope_ast`]).
    #[doc(hidden)]
    fn link_owner_scope_ast(_owner: &Self::Source) -> LinkScope {
        None
    }
    /// The owner-taking scope of a `through` relation's link, merged into the read of `related`
    /// only (the preloaders carry the link scope by [`Relation::link_owner_scope_ast`]).
    #[doc(hidden)]
    const LINK_SCOPE_MERGE: Option<OwnerScope<Self>> = None;
    /// A scope that takes the owner (`->(author) { .. }`): applied by `related`.
    #[doc(hidden)]
    const OWNER_SCOPE: Option<OwnerScope<Self>> = None;
}

/// A scope of a relation's rows that takes the owner.
#[doc(hidden)]
pub type OwnerScope<R> =
    fn(Query<<R as Relation>::Target>, &<R as Relation>::Source) -> Query<<R as Relation>::Target>;

/// The deprecated relations a `through` chain passes over, given the context of the outer use.
#[doc(hidden)]
pub type NestedUses = fn(Option<crate::ast::UseContext>) -> Vec<crate::ast::AssociationUse>;

/// The other side of a relation, as `inverse_of = other` declared it. The loaders
/// use it to fill the `other` slot of each loaded row with the row it was loaded through,
/// without a statement.
#[doc(hidden)]
pub trait Inverse<R: Relation>: Send + Sync + 'static {
    /// `N` with the inverse slot added in front when the inverse reaches one row.
    type Set<N: LoadSet<R::Target>>: LoadSet<R::Target>;
    /// The values of [`Inverse::Set`] for a row loaded through `owner`.
    fn values<N: LoadSet<R::Target>>(
        owner: &R::Source,
        nested: N::Values,
    ) -> <Self::Set<N> as LoadSet<R::Target>>::Values;
    /// The load list of `record.related(rel)`: the target's default loads `L`, plus the mark a
    /// relation declared `strict_loading` puts on the rows it reaches.
    type Lazy<L: LoadSet<R::Target>>: LoadSet<R::Target>;
    /// [`Inverse::Lazy`] as a value: `owner` is the record the rows are read through, handed to each
    /// of them as its inverse when one is declared and reaches one row (Rails `inverse_of`).
    fn lazy<L: LoadSet<R::Target>>(owner: Option<&R::Source>, loads: L) -> Self::Lazy<L>;
    /// The nested loads an `eager_load` of the relation carries: the mark a relation declared
    /// `strict_loading` puts on the rows its join reads (Rails `join_dependency.rb`:
    /// `model.strict_loading! if node.strict_loading?`). A preload leaves the rows alone.
    type Eager: LoadSet<R::Target>;
    /// [`Inverse::Eager`] as a value.
    fn eager() -> Self::Eager;
    /// The inverse relation, when one was declared.
    fn info() -> Option<RelationInfo>;
    /// Run the `after_find_with` / `after_initialize_with` callbacks of `target`, loaded through
    /// `owner` (its inverse slot was just filled).
    fn found(_target: &R::Target, _owner: &R::Source) {}
    /// Whether an inverse exists (Rails `has_inverse?`); a polymorphic one has no single
    /// relation to name, so it answers `true` with no [`info`](Self::info).
    #[must_use]
    fn declared() -> bool {
        Self::info().is_some()
    }
    /// Whether a lazy read of this relation (`record.related(rel)`) is refused whatever the record
    /// says: the relation was written `strict_loading` (Rails `has_many :x, strict_loading: true`,
    /// `Association#violates_strict_loading?`: `reflection.strict_loading?` decides when the
    /// option is given).
    #[must_use]
    fn strict_lazy() -> bool {
        false
    }
}

/// The items of an inverse that seeds nothing: the loads pass through untouched.
macro_rules! unseeded_inverse {
    ($info:expr) => {
        type Set<N: LoadSet<R::Target>> = N;
        fn values<N: LoadSet<R::Target>>(_owner: &R::Source, nested: N::Values) -> N::Values {
            nested
        }
        type Lazy<L: LoadSet<R::Target>> = L;
        fn lazy<L: LoadSet<R::Target>>(_owner: Option<&R::Source>, loads: L) -> L {
            loads
        }
        type Eager = ();
        fn eager() -> Self::Eager {}
        fn info() -> Option<RelationInfo> {
            $info
        }
    };
}

/// The inverse of an `as =` relation (Rails finds it automatically: the target's
/// `belongs_to ..., polymorphic: true` field). It has no single relation to hand back, so it
/// seeds nothing and only answers `has_inverse`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct PolymorphicInverse;

impl<R: Relation> Inverse<R> for PolymorphicInverse {
    unseeded_inverse!(None);
    fn declared() -> bool {
        true
    }
}

/// A polymorphic `belongs_to` field that a target model `S` can be read back through: the record a
/// row of `Self::Target` (the model holding the `#[polymorphic]` field) gets as its reference when it is
/// read through its owner `S` (`has_many :notes, as: :subject`). `#[model]` writes one per
/// `#[polymorphic(..)]` target.
#[doc(hidden)]
pub trait MorphSeed<S: Model>: Load<Self::Target, Value = Self::Record> + Copy {
    /// The model that holds the reference.
    type Target: Model;
    /// What the reference reads as (the record enum, or its `Option` for a nullable field).
    type Record: Clone + Debug + Send + Sync + 'static;
    /// The field, which loads the reference of a row.
    const FIELD: Self;
    /// The reference to `owner`.
    fn seed(owner: &S) -> Self::Record;
    /// Whether the reference of `row` names `owner`.
    fn names(row: &Self::Target, owner: &S) -> bool;
}

/// The slot of a loaded row that holds its polymorphic reference, filled from the owner the row was
/// read through (the inverse of an `as =` relation, Rails `inverse_of: :subject`). A row that names another
/// record gets that one.
#[doc(hidden)]
pub struct SeededMorph<P: MorphSeed<S>, S: Model>(Option<S>, PhantomData<fn() -> P>);

impl<P: MorphSeed<S>, S: Model> Clone for SeededMorph<P, S> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<P: MorphSeed<S>, S: Model> Load<P::Target> for SeededMorph<P, S> {
    type Value = P::Record;
    type Mode<T: StrictMode> = T;
    fn load<E: Executor>(
        &self,
        parents: &[P::Target],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        async move {
            let Some(owner) = &self.0 else {
                return Err(no_owner(db.dialect()));
            };
            let others: Vec<P::Target> = parents
                .iter()
                .filter(|row| !P::names(row, owner))
                .cloned()
                .collect();
            let mut theirs = if others.is_empty() {
                Vec::new()
            } else {
                Box::pin(P::FIELD.load(&others, db)).await?
            }
            .into_iter();
            Ok(parents
                .iter()
                .filter_map(|row| {
                    if P::names(row, owner) {
                        Some(P::seed(owner))
                    } else {
                        theirs.next()
                    }
                })
                .collect())
        }
    }
}

/// The inverse of an `as =` relation whose target's `#[polymorphic]` field is `P`: the rows read through
/// an owner carry that owner as their polymorphic reference.
#[doc(hidden)]
pub struct PolymorphicSeeded<P>(PhantomData<fn() -> P>);

impl<R, P> Inverse<R> for PolymorphicSeeded<P>
where
    R: Relation,
    P: MorphSeed<R::Source, Target = R::Target>,
{
    type Set<N: LoadSet<R::Target>> = (SeededMorph<P, R::Source>, N);
    fn values<N: LoadSet<R::Target>>(
        owner: &R::Source,
        nested: N::Values,
    ) -> <Self::Set<N> as LoadSet<R::Target>>::Values {
        (P::seed(owner), nested)
    }
    type Lazy<L: LoadSet<R::Target>> = (SeededMorph<P, R::Source>, L);
    fn lazy<L: LoadSet<R::Target>>(owner: Option<&R::Source>, loads: L) -> Self::Lazy<L> {
        (SeededMorph(owner.cloned(), PhantomData), loads)
    }
    type Eager = ();
    fn eager() -> Self::Eager {}
    fn info() -> Option<RelationInfo> {
        None
    }
    fn declared() -> bool {
        true
    }
}

/// No `inverse_of`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct NoInverse;

impl<R: Relation> Inverse<R> for NoInverse {
    unseeded_inverse!(None);
}

/// No `inverse_of` on a relation Rails looks one up for (`automatic_inverse_of`): the target's
/// relation named after the source model, over the same foreign key. It is found by name at run
/// time, so it describes the pair and fills no slot: a slot is part of the row's type.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct AutoInverse;

impl<R: Relation> Inverse<R> for AutoInverse {
    unseeded_inverse!(automatic_inverse::<R>());
}

/// Rails `automatic_inverse_of` and `valid_inverse_reflection?`, without
/// `automatically_invert_plural_associations` (off in Rails too).
fn automatic_inverse<R: Relation>() -> Option<RelationInfo> {
    let source = <R::Source as Model>::NAME;
    let source = source.rsplit("::").next().unwrap_or(source);
    let name = crate::model::naming::underscore(source);
    let same_model = std::any::type_name::<R::Source>() == std::any::type_name::<R::Target>();
    let this = RelationInfo::of::<R>();
    <R::Target as Model>::__relation_infos()
        .into_iter()
        .find(|other| other.name == name)
        .filter(|other| {
            other.invertible
                && !(same_model && other.name == R::NAME)
                && other.target_path == std::any::type_name::<R::Source>()
                && other.foreign_key == this.foreign_key
                && other.foreign_key_rest().eq(this.foreign_key_rest())
        })
}

/// `inverse_of = I`: `I` is a relation from the target back to the source.
#[doc(hidden)]
pub struct InverseOf<I>(PhantomData<fn() -> I>);

impl<R, I> Inverse<R> for InverseOf<I>
where
    R: Relation,
    I: Relation<Source = R::Target, Target = R::Source>,
{
    type Set<N: LoadSet<R::Target>> = <I::Card as Cardinality>::Seed<I, N>;
    fn values<N: LoadSet<R::Target>>(
        owner: &R::Source,
        nested: N::Values,
    ) -> <Self::Set<N> as LoadSet<R::Target>>::Values {
        <I::Card as Cardinality>::seed::<I, N>(owner, nested)
    }
    type Lazy<L: LoadSet<R::Target>> = <I::Card as Cardinality>::LazySeed<I, L>;
    fn lazy<L: LoadSet<R::Target>>(owner: Option<&R::Source>, loads: L) -> Self::Lazy<L> {
        <I::Card as Cardinality>::lazy_seed::<I, L>(owner, loads)
    }
    type Eager = ();
    fn eager() -> Self::Eager {}
    fn info() -> Option<RelationInfo> {
        Some(RelationInfo::of::<I>())
    }
    fn found(target: &R::Target, owner: &R::Source) {
        found_through::<I>(target, owner);
    }
}

/// `inverse_of = I` on a `through` relation: a declaration only. A through relation
/// has no single row to hand back, so nothing is seeded; `has_inverse` and `inverse_of` answer.
#[doc(hidden)]
pub struct InfoInverseOf<I>(PhantomData<fn() -> I>);

impl<R, I> Inverse<R> for InfoInverseOf<I>
where
    R: Relation,
    I: Relation<Source = R::Target, Target = R::Source>,
{
    unseeded_inverse!(Some(RelationInfo::of::<I>()));
}

/// An inverse as `#[model]` writes it for every relation: what the target model marks its rows
/// with by default (`#[model(strict_loading_by_default)]`) goes in front of the loads of
/// the rows the relation reaches.
#[doc(hidden)]
pub struct Declared<I>(PhantomData<fn() -> I>);

macro_rules! declared_inverse {
    ($name:ident, $eager:ty, $mk:expr, $strict:expr) => {
        impl<R, I> Inverse<R> for $name<I>
        where
            R: Relation,
            I: Inverse<R>,
        {
            type Set<N: LoadSet<R::Target>> = <R::Target as Model>::ByDefault<I::Set<N>>;
            fn values<N: LoadSet<R::Target>>(
                owner: &R::Source,
                nested: N::Values,
            ) -> <Self::Set<N> as LoadSet<R::Target>>::Values {
                <R::Target as Model>::__by_default::<I::Set<N>>(I::values::<N>(owner, nested))
            }
            type Lazy<L: LoadSet<R::Target>> = I::Lazy<L>;
            fn lazy<L: LoadSet<R::Target>>(owner: Option<&R::Source>, loads: L) -> Self::Lazy<L> {
                I::lazy(owner, loads)
            }
            type Eager = $eager;
            fn eager() -> Self::Eager {
                $mk
            }
            fn found(target: &R::Target, owner: &R::Source) {
                I::found(target, owner);
            }
            fn info() -> Option<RelationInfo> {
                I::info()
            }
            fn declared() -> bool {
                I::declared()
            }
            fn strict_lazy() -> bool {
                $strict
            }
        }
    };
}
declared_inverse!(Declared, I::Eager, I::eager(), I::strict_lazy());

/// [`Declared`] for a relation written `strict_loading` (Rails `has_many :x, strict_loading:
/// true`): a lazy read of the relation, `record.related(rel)`, is refused with
/// `Error::StrictLoading` whatever the record says. The rows a preload reads are not marked
/// (Rails `Association#violates_strict_loading?` answers `reflection.strict_loading?` for the
/// association itself and leaves the loaded records alone); the rows an `eager_load` joins are
/// (`join_dependency.rb`: `model.strict_loading! if node.strict_loading?`).
#[doc(hidden)]
pub struct DeclaredStrict<I>(PhantomData<fn() -> I>);

declared_inverse!(
    DeclaredStrict,
    (StrictMark, I::Eager),
    (StrictMark, I::eager()),
    true
);

/// The load list of `record.related(rel)`.
#[doc(hidden)]
pub type LazyLoads<R> =
    <<R as Relation>::Inv as Inverse<R>>::Lazy<<<R as Relation>::Target as Model>::DefaultLoads>;

/// The slot of a loaded row that holds the row it was loaded through (the inverse of the
/// relation it was loaded by). A loader fills it; a query of `related` fills it from the record
/// in hand with `Query::with_owner`, for the rows whose key names that record (Rails
/// `BelongsToAssociation#inversable?`). The other rows of the read get their own, in one more read.
#[doc(hidden)]
pub struct Seeded<I: Relation>(Option<I::Target>);

impl<I: Relation> Clone for Seeded<I> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<I: Relation> Seeded<I> {
    /// The slot of a read: `None` when no owner is in hand.
    pub(crate) fn lazy(owner: Option<&I::Target>) -> Self {
        Self(owner.cloned())
    }
}

/// The value `row` holds in the columns that `I` finds it by.
fn linked_value<I: Relation>(row: &I::Target) -> Option<Bind> {
    let hop = I::hops().into_iter().next()?;
    let mut binds = hop
        .to_cols()
        .into_iter()
        .map(|column| crate::model::bind_of(row, column))
        .collect::<Option<Vec<_>>>()?;
    if binds.len() == 1 {
        binds.pop()
    } else {
        Some(Bind::Row(binds))
    }
}

/// Run the callbacks of `row`, a row loaded through `owner` (the inverse of `I` was set first).
fn found_through<I: Relation>(row: &I::Source, owner: &I::Target) {
    if <I::Source as Model>::HOOKED
        && let Some(chain) = <I::Source as Model>::__chain()
    {
        chain.found_through(std::any::TypeId::of::<I>(), row, owner);
    }
}

impl<I: Relation> Load<I::Source> for Seeded<I> {
    type Value = <I::Card as Cardinality>::Wrap<I::Target>;
    type Mode<T: StrictMode> = T;
    fn load<E: Executor>(
        &self,
        parents: &[I::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        async move {
            let Some(owner) = &self.0 else {
                return Err(no_owner(db.dialect()));
            };
            let key = linked_value::<I>(owner);
            let of_owner = |row: &I::Source| {
                key.is_some() && I::source_key(row).map(|key| key.to_bind()) == key
            };
            let others: Vec<I::Source> = parents
                .iter()
                .filter(|row| !of_owner(row))
                .cloned()
                .collect();
            let mut theirs = if others.is_empty() {
                Vec::new()
            } else {
                Box::pin(Include::<I, ()>::new().load(&others, db)).await?
            }
            .into_iter();
            let mut out = Vec::with_capacity(parents.len());
            for row in parents {
                if of_owner(row) {
                    found_through::<I>(row, owner);
                    out.push(<I::Card as Cardinality>::single(owner.clone()));
                } else if let Some(theirs) = theirs.next() {
                    out.push(<I::Card as Cardinality>::map(theirs, |reached| {
                        let (target, _) =
                            <<I::Inv as Inverse<I>>::Set<()> as LoadSet<I::Target>>::unwrap(
                                reached,
                            );
                        found_through::<I>(row, &target);
                        target
                    }));
                }
            }
            Ok(out)
        }
    }
}

/// The error of an inverse slot in a read that no owner started.
const fn no_owner(dialect: crate::error::Dialect) -> Error {
    Error::Unsupported {
        feature: "an inverse slot is filled by the relation that loads it",
        dialect,
    }
}

/// The number of rows a `has_many` relation reaches from each parent, loaded next to the parents
/// by [`Query::with_count`]: one statement per chunk of parents, whatever the
/// number of parents, and a parent with no related row counts `0`.
///
/// The statement reads the parents' key and a correlated `(SELECT COUNT(*) ..)` over the
/// relation's own links, so a scoped, `through`, polymorphic or composite-key relation is
/// counted by the same rules as [`RelationOps::related_count`].
///
/// It names the count in the type of a row: `post::With<(WithCount<post::comments>,)>`, and
/// `WithCount<post::comments, Approved>` for a `count_alias!`.
pub struct WithCount<R: Relation, A = ()> {
    /// Count only the related rows matching this condition (`with_count(rel.filter(..))`).
    filter: Option<Node>,
    _relation: PhantomData<fn() -> (R, A)>,
}

/// The name a counted relation is answered under. `()` is the relation's own
/// `<relation>_count()`; a marker type that implements [`CountAlias`] gives a second count of
/// the same relation its own accessor, `count_as::<Marker>()`.
#[doc(hidden)]
pub trait CountName: 'static {
    /// Whether an alias names the count (the default accessor is the relation's own).
    const ALIASED: bool;
    /// The key the count serializes under: the alias, or the relation's own key.
    fn key(default: Option<&'static str>) -> Option<&'static str>;
}

impl CountName for () {
    const ALIASED: bool = false;
    fn key(default: Option<&'static str>) -> Option<&'static str> {
        default
    }
}

/// A marker type naming one `with_count_as` count. Declare it with [`count_alias!`](crate::count_alias).
pub trait CountAlias: 'static {
    /// The accessor and serialized key of the count.
    const NAME: &'static str;
}

impl<A: CountAlias> CountName for A {
    const ALIASED: bool = true;
    fn key(_default: Option<&'static str>) -> Option<&'static str> {
        Some(A::NAME)
    }
}

/// Declare the marker of a named count: `count_alias!(pub OpenComments = "open_comments");`, then
/// `Post::query().with_count_as::<OpenComments, _, _>(Post::comments.filter(..))` and
/// `post.count_as::<OpenComments, _, _>()`.
#[macro_export]
macro_rules! count_alias {
    ($vis:vis $name:ident = $text:literal) => {
        $vis struct $name;
        impl $crate::load::CountAlias for $name {
            const NAME: &'static str = $text;
        }
    };
}

/// A load list that holds the count named `A`: what `count_as::<A>()` reads.
#[doc(hidden)]
pub trait CountedAs<M: Model, A, I>: LoadSet<M> {
    #[doc(hidden)]
    fn __counted(values: &<Self as LoadSet<M>>::Values) -> i64;
}

impl<M: Model, R: Relation<Source = M>, A, T: LoadSet<M>> CountedAs<M, A, Here>
    for (WithCount<R, A>, T)
where
    A: CountAlias,
{
    fn __counted(values: &<Self as LoadSet<M>>::Values) -> i64 {
        values.0
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, I, A, H: Load<M>, T: CountedAs<M, A, I>> CountedAs<M, A, There<I>> for (H, T) {
    fn __counted(values: &<Self as LoadSet<M>>::Values) -> i64 {
        T::__counted(&values.1)
    }
}

impl<R: Relation, A> WithCount<R, A> {
    #[doc(hidden)]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            filter: None,
            _relation: PhantomData,
        }
    }

    /// The same count under another name.
    pub(crate) fn named<B>(self) -> WithCount<R, B> {
        WithCount {
            filter: self.filter,
            _relation: PhantomData,
        }
    }
}

/// What [`Query::with_count`], [`Model::count_for`] and `Include::with_count` take: a has_many
/// relation, or an [`Include`] of it whose `filter(..)` restricts what is counted.
#[doc(hidden)]
pub trait CountArg<M: Model, I> {
    /// The counted relation.
    type Rel: Relation<Source = M, Card = Many>;
    #[doc(hidden)]
    fn into_count(self) -> WithCount<Self::Rel>;
}

/// Witness: a bare relation.
#[doc(hidden)]
pub struct CountBare;
/// Witness: an include of the relation.
#[doc(hidden)]
pub struct CountInclude;

impl<R: Relation<Card = Many>> CountArg<R::Source, CountBare> for R {
    type Rel = R;
    fn into_count(self) -> WithCount<R> {
        WithCount::new()
    }
}

impl<R: Relation<Card = Many>, N> CountArg<R::Source, CountInclude> for Include<R, N> {
    type Rel = R;
    fn into_count(self) -> WithCount<R> {
        WithCount {
            filter: self.filter,
            _relation: PhantomData,
        }
    }
}

impl<R: Relation, A> Default for WithCount<R, A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Relation, A> Clone for WithCount<R, A> {
    fn clone(&self) -> Self {
        Self {
            filter: self.filter.clone(),
            _relation: PhantomData,
        }
    }
}

impl<R: Relation, A: 'static> WithCount<R, A> {
    /// The counts keyed by the parents' key, one entry per distinct key (a parent without a
    /// key has none). The aligned list of [`Load::load`] read the other way.
    pub(crate) async fn load_keyed<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> Result<std::collections::HashMap<R::Key, i64>> {
        let counts = self.load(parents, db).await?;
        Ok(parents
            .iter()
            .zip(counts)
            .filter_map(|(parent, n)| R::source_key(parent).map(|key| (key, n)))
            .collect())
    }
}

impl<R: Relation, A: 'static> Load<R::Source> for WithCount<R, A> {
    type Value = i64;
    type Mode<T: StrictMode> = T;
    fn load<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<i64>>> + Send {
        async move {
            let hops = R::hops();
            let first = hops.first().ok_or_else(no_decoder)?;
            let decode = first.key.ok_or_else(no_decoder)?;

            let unique = distinct_binds::<R>(parents);
            let width = first.source_cols().len();
            let mut counts: FxHashMap<BindKey, i64> = FxHashMap::default();
            for chunk in unique.chunks(chunk_of(width)) {
                let from = first.source_node(first.from_table);
                let mut columns = flat_columns(from.clone());
                let mut count = subquery::<R>(self.filter.clone());
                count.columns = vec![Node::CountStar];
                columns.push(Node::Scalar(Box::new(count)));
                let mut ast = SelectAst::new(first.from_table, columns);
                ast.and_filter(in_keys(from, chunk.iter().cloned()));
                let statement = crate::render::select(&ast, db.dialect())?;
                for row in &db.__fetch(statement).await? {
                    let Some(key) = decode(row, 0)? else {
                        continue;
                    };
                    let n = row.get_i64(width)?.unwrap_or(0);
                    counts.insert(bkey(&key), n);
                }
            }
            Ok(bind_keys::<R>(parents)
                .iter()
                .map(|key| key.as_ref().map(bkey))
                .map(|key| key.and_then(|key| counts.get(&key).copied()).unwrap_or(0))
                .collect())
        }
    }
}

static STRICT_BY_DEFAULT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `ActiveRecord::Base.strict_loading_by_default = value`, for every model in the process: a lazy
/// `related(..)` on a record is `Error::StrictLoading` unless the record says
/// `strict_loading_off()`, its model says `#[model(strict_loading_by_default = false)]` or the relation is
/// declared `strict_loading = false`. Off by default.
pub fn set_strict_loading_by_default(value: bool) {
    STRICT_BY_DEFAULT.store(value, std::sync::atomic::Ordering::Relaxed);
}

/// The process-wide default [`set_strict_loading_by_default`] set.
#[must_use]
pub fn strict_loading_by_default() -> bool {
    STRICT_BY_DEFAULT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether a plain record of `M` is strict: what the model declares, else the process-wide default.
pub(crate) fn strict_by_default<M: Model>() -> bool {
    M::STRICT_BY_DEFAULT.unwrap_or_else(strict_loading_by_default)
}

/// The mark `strict_loading` puts in a load list (Rails `strict_loading!`): it loads nothing,
/// and a row whose set holds it refuses `related(..)` with [`Error::StrictLoading`].
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StrictMark;

/// A strict row's record, and how the model's module wraps it when it is read again. The body of
/// the generated `reload` of a strict row, written once.
#[doc(hidden)]
#[derive(Debug)]
pub struct Strict<'a, M, R>(pub &'a M, pub fn(M) -> R);

#[loco_orm_macros::terminals]
impl<M: crate::model::Record, R> Strict<'_, M, R> {
    /// Rails `reload`.
    pub async fn reload<E: Executor>(self, db: &E) -> Result<R> {
        self.0.__in_reload(db).await.map(self.1)
    }
}

impl<M: Model> Load<M> for StrictMark {
    type Value = ();
    type Mode<T: StrictMode> = ModeAll;
    const STRICT: bool = true;
    fn load<E: Executor>(
        &self,
        parents: &[M],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let count = parents.len();
        async move { Ok(vec![(); count]) }
    }
}

/// The strict mark of a collection a record in `n_plus_one_only` mode read (Rails `Association#set_strict_loading`):
/// every row read through the collection is strict, one row (`first`, `find`) like a whole list.
/// What the same query includes is not marked.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CollectionMark;

impl<M: Model> Load<M> for CollectionMark {
    type Value = ();
    type Mode<T: StrictMode> = ModeAll;
    const STRICT: bool = true;
    fn load<E: Executor>(
        &self,
        parents: &[M],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let count = parents.len();
        async move { Ok(vec![(); count]) }
    }
}

/// The mark of a single row a record in `n_plus_one_only` mode read (Rails
/// `strict_loading!(false, mode: owner.strict_loading_mode)`): the row is not strict, and what it
/// reads lazily is marked as the owner's reads are.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NPlusOneMark;

impl<M: Model> Load<M> for NPlusOneMark {
    type Value = ();
    type Mode<T: StrictMode> = ModeNPlusOne;
    const LOOSE: bool = true;
    fn load<E: Executor>(
        &self,
        parents: &[M],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let count = parents.len();
        async move { Ok(vec![(); count]) }
    }
}

/// A mark that a row read again keeps (Rails `reload` leaves `strict_loading?` and its mode alone).
#[doc(hidden)]
pub trait KeptMark<M: Model>: Load<M, Value = ()> {}
impl<M: Model> KeptMark<M> for StrictMark {}
impl<M: Model> KeptMark<M> for CollectionMark {}
impl<M: Model> KeptMark<M> for NPlusOneMark {}
impl<M: Model> KeptMark<M> for LooseMark {}

/// The strict-loading mode of a row (Rails `strict_loading_mode`): what its lazy reads answer.
#[doc(hidden)]
pub trait StrictMode: 'static {
    /// Rails `strict_loading_n_plus_one_only?`.
    const N_PLUS_ONE: bool;
    /// The row is `strict_loading?` though its own reads are allowed.
    const MARKED: bool;
    /// What `record.related(rel)` answers.
    type Rows<R: Relation>;
    #[doc(hidden)]
    fn rows<R: Relation>(query: Query<R::Target>, owner: &R::Source) -> Self::Rows<R>;
    /// What `record.related_through(rel)` answers.
    type Through<R: ThroughScope<Card = Many>>;
    #[doc(hidden)]
    fn through<R: ThroughScope<Card = Many>>(rows: Self::Rows<R>) -> Self::Through<R>;
}

/// `strict_loading!(mode: :all)`, the default: the mode ends with the row.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ModeAll;
/// The mode of a single row that a record in `n_plus_one_only` mode read.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ModeNPlusOne;
/// The mode of a row whose model declares `strict_loading_mode = "n_plus_one_only"`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct ModeNPlusOneDeclared;

impl StrictMode for ModeAll {
    const N_PLUS_ONE: bool = false;
    const MARKED: bool = false;
    type Rows<R: Relation> = <R::Card as Cardinality>::RowsIn<R>;
    fn rows<R: Relation>(query: Query<R::Target>, owner: &R::Source) -> Self::Rows<R> {
        <R::Card as Cardinality>::rows_in::<R>(query, Some(owner))
    }
    type Through<R: ThroughScope<Card = Many>> = Query<R::Target, R::Scope, LazyLoads<R>>;
    fn through<R: ThroughScope<Card = Many>>(rows: Self::Rows<R>) -> Self::Through<R> {
        rows.rescope()
    }
}

/// The two forms of the mode read alike: they differ in what the row says of itself.
macro_rules! n_plus_one_mode {
    ($($mode:ty, $marked:literal;)+) => {$(
        impl StrictMode for $mode {
            const N_PLUS_ONE: bool = true;
            const MARKED: bool = $marked;
            type Rows<R: Relation> = <R::Card as Cardinality>::RowsInN<R>;
            fn rows<R: Relation>(query: Query<R::Target>, owner: &R::Source) -> Self::Rows<R> {
                <R::Card as Cardinality>::rows_in_n::<R>(query, Some(owner))
            }
            type Through<R: ThroughScope<Card = Many>> =
                Query<R::Target, R::Scope, (CollectionMark, LazyLoads<R>)>;
            fn through<R: ThroughScope<Card = Many>>(rows: Self::Rows<R>) -> Self::Through<R> {
                rows.rescope()
            }
        }
    )+};
}

n_plus_one_mode! {
    ModeNPlusOne, false;
    ModeNPlusOneDeclared, true;
}

/// The off switch of strict loading (Rails `strict_loading!(false)` on a record, `strict_loading(false)`
/// on a relation): a set with it at its head is not strict-loading, whatever else it carries
/// (a strict-by-default model's rows included). Added by `Record::strict_loading_off()` and
/// `Query::strict_loading_off()`; what the set preloaded is untouched.
#[derive(Clone, Copy, Debug, Default)]
pub struct LooseMark;

impl<M: Model> Load<M> for LooseMark {
    type Value = ();
    type Mode<T: StrictMode> = ModeAll;
    const LOOSE: bool = true;
    fn load<E: Executor>(
        &self,
        parents: &[M],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let count = parents.len();
        async move { Ok(vec![(); count]) }
    }
}

/// `MarkHead` for heads with nothing nested: the mark passes them by.
macro_rules! mark_unchanged {
    ($([$($g:tt)*] $m:ty, $t:ty;)+) => {$(
        impl<$($g)*, Mk> MarkHead<$m, Mk> for $t {
            type Out = Self;
            fn mark_head(self, _mark: &Mk) -> Self {
                self
            }
        }
    )+};
}

/// `AdoptHead` for heads an added head passes through unchanged.
macro_rules! adopt_unchanged {
    ($([$($g:tt)*] $m:ty, $t:ty $(, where [$($w:tt)*])?;)+) => {$(
        impl<$($g)*, X: Load<$m>> AdoptHead<$m, X> for $t $(where $($w)*)? {
            type Out = X;
            fn adopt(&self, added: X) -> X {
                added
            }
        }
    )+};
}

mark_unchanged! {
    [M: Model] M, LooseMark;
    [M: Model] M, CollectionMark;
    [M: Model] M, NPlusOneMark;
    [M: Model] M, StrictMark;
    [R: Relation, A: 'static] R::Source, WithCount<R, A>;
    [I: Relation] I::Source, Seeded<I>;
}

adopt_unchanged! {
    [M: Model] M, LooseMark;
    [M: Model] M, CollectionMark;
    [M: Model] M, NPlusOneMark;
    [R: Relation, N] R::Source, Include<R, N>, where [Include<R, N>: Load<R::Source>];
    [R: Relation, N] R::Source, JoinedNested<Include<R, N>>,
        where [JoinedNested<Include<R, N>>: Load<R::Source>];
    [R: Relation, A: 'static] R::Source, WithCount<R, A>;
    [P: MorphSeed<S>, S: Model] P::Target, SeededMorph<P, S>;
    [I: Relation] I::Source, Seeded<I>;
    [M: Model, B: Load<M>, N: UnderSet<B::Value>] M, MorphWith<B, N>, where [B::Value: Sync];
}

/// One head of a load list, rewritten so the rows it loads carry `Mk` too (the propagation of a
/// query's strict mark into its nested includes). A head with no nested loads is itself.
#[doc(hidden)]
pub trait MarkHead<M: Model, Mk>: Load<M> {
    /// The head with the mark added to what it loads.
    type Out: Load<M>;
    #[doc(hidden)]
    fn mark_head(self, mark: &Mk) -> Self::Out;
}

/// A load list whose includes (and theirs, recursively) carry `Mk` in what they load.
#[doc(hidden)]
pub trait MarkSet<M: Model, Mk>: LoadSet<M> {
    /// The list after the rewrite.
    type Out: LoadSet<M>;
    #[doc(hidden)]
    fn mark_set(self, mark: &Mk) -> Self::Out;
}

impl<M: Model, Mk> MarkSet<M, Mk> for () {
    type Out = ();
    fn mark_set(self, _mark: &Mk) {}
}

impl<M, Mk, H, T> MarkSet<M, Mk> for (H, T)
where
    M: Model,
    H: MarkHead<M, Mk>,
    T: MarkSet<M, Mk>,
{
    type Out = (H::Out, T::Out);
    fn mark_set(self, mark: &Mk) -> Self::Out {
        (self.0.mark_head(mark), self.1.mark_set(mark))
    }
}

impl<R, N, Mk> MarkHead<R::Source, Mk> for Include<R, N>
where
    R: Relation,
    N: MarkSet<R::Target, Mk>,
    Mk: Load<R::Target> + Clone,
{
    type Out = Include<R, (Mk, N::Out)>;
    fn mark_head(self, mark: &Mk) -> Self::Out {
        let nested = self.nested.clone().mark_set(mark);
        self.with_loads((mark.clone(), nested))
    }
}

impl<R, N, Mk> MarkHead<R::Source, Mk> for JoinedNested<Include<R, N>>
where
    R: Relation,
    N: MarkSet<R::Target, Mk>,
    Mk: Load<R::Target> + Clone,
{
    type Out = JoinedNested<Include<R, (Mk, N::Out)>>;
    fn mark_head(self, mark: &Mk) -> Self::Out {
        JoinedNested(self.0.mark_head(mark))
    }
}

/// A polymorphic reference loads rows of several models: the mark reaches what is loaded under
/// each of them (`under`). The reference's own rows are `T` records without a load list,
/// so they carry no mark.
impl<M, B, N, Mk> MarkHead<M, Mk> for MorphWith<B, N>
where
    M: Model,
    B: Load<M>,
    B::Value: Sync,
    N: UnderSet<B::Value> + MarkUnders<Mk>,
    N::Out: UnderSet<B::Value>,
{
    type Out = MorphWith<B, N::Out>;
    fn mark_head(self, mark: &Mk) -> Self::Out {
        MorphWith {
            base: self.base,
            nested: self.nested.mark_unders(mark),
        }
    }
}

/// The `under` list of a polymorphic preload with the mark added below each target model.
#[doc(hidden)]
pub trait MarkUnders<Mk> {
    /// The list after the rewrite.
    type Out;
    #[doc(hidden)]
    fn mark_unders(self, mark: &Mk) -> Self::Out;
}

impl<Mk> MarkUnders<Mk> for () {
    type Out = ();
    fn mark_unders(self, _mark: &Mk) {}
}

impl<Mk, T, L, Rest> MarkUnders<Mk> for (Under<T, L>, Rest)
where
    T: Model,
    L: MarkHead<T, Mk>,
    Rest: MarkUnders<Mk>,
{
    type Out = (Under<T, L::Out>, Rest::Out);
    fn mark_unders(self, mark: &Mk) -> Self::Out {
        (
            Under {
                load: self.0.load.mark_head(mark),
                _target: PhantomData,
            },
            self.1.mark_unders(mark),
        )
    }
}

/// What a head of a load list does to an include added after it: a strict mark marks
/// it, so a mark called before `includes(..)` reaches the include too; any other head leaves it.
#[doc(hidden)]
pub trait AdoptHead<M: Model, X: Load<M>>: Load<M> {
    /// The added head after this one has been through it.
    type Out: Load<M>;
    #[doc(hidden)]
    fn adopt(&self, added: X) -> Self::Out;
}

impl<M: Model, X: MarkHead<M, Self>> AdoptHead<M, X> for StrictMark {
    type Out = X::Out;
    fn adopt(&self, added: X) -> X::Out {
        added.mark_head(&Self)
    }
}

/// The head `X` after the load list `L` of `M` has marked it.
#[doc(hidden)]
pub type Adopted<M, L, X> = <L as Adopt<M, X>>::Out;

/// A load list that a head added later goes through: each strict mark in it marks the head.
#[doc(hidden)]
pub trait Adopt<M: Model, X: Load<M>>: LoadSet<M> {
    /// The added head after the list's marks.
    type Out: Load<M>;
    #[doc(hidden)]
    fn adopt(&self, added: X) -> Self::Out;
}

impl<M: Model, X: Load<M>> Adopt<M, X> for () {
    type Out = X;
    fn adopt(&self, added: X) -> X {
        added
    }
}

impl<M, X, H, T> Adopt<M, X> for (H, T)
where
    M: Model,
    X: Load<M>,
    H: AdoptHead<M, X>,
    T: Adopt<M, H::Out>,
{
    type Out = T::Out;
    fn adopt(&self, added: X) -> T::Out {
        self.1.adopt(self.0.adopt(added))
    }
}

/// What `R::Target` rows reached through `R` carry: their own loads `N`, and the row they
/// came from when `R` declares an `inverse_of` that reaches one row.
#[doc(hidden)]
pub type Reached<R, N> =
    <<<R as Relation>::Inv as Inverse<R>>::Set<N> as LoadSet<<R as Relation>::Target>>::Output;

/// The columns that make up a relation's foreign key, in key order (Rails `reflection.foreign_key`
/// of a link over a composite key answers the array `["blog_id", "blog_post_id"]`): the
/// owner's columns for a `belongs_to`, the target's for a `has_many` / `has_one`. One column
/// for an ordinary link.
#[must_use]
pub fn foreign_key_columns<R: Relation>(_relation: R) -> Vec<&'static str> {
    let Some(hop) = R::hops().into_iter().next() else {
        return Vec::new();
    };
    if R::KIND == "belongs_to" {
        hop.source_cols()
    } else {
        hop.to_cols()
    }
}

/// A relation as the introspection functions describe it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent on/off switches")]
pub struct RelationInfo {
    /// `belongs_to`, `has_one`, `has_many` or `has_and_belongs_to_many`.
    pub kind: &'static str,
    /// The relation's name.
    pub name: &'static str,
    /// The model the relation is declared on.
    pub model: &'static str,
    /// The table of that model.
    pub model_table: &'static str,
    /// The key column of that model, when it has one.
    pub source_primary_key: Option<RelColumn>,
    /// Declared `deprecated` (Rails `reflection.deprecated?`).
    pub deprecated: bool,
    /// The model the relation reaches (Rails `reflection.klass`, by name).
    pub target: &'static str,
    /// The table of the target (Rails `reflection.table_name`).
    pub target_table: &'static str,
    /// The path of the target type, module included (`my_app::business::Firm`): what tells two models of
    /// the same name in different modules apart (Rails `reflection.klass` resolved through `Module::Name`).
    pub target_path: &'static str,
    /// Declared with `through = ..` (Rails `ThroughReflection`).
    pub through: bool,
    /// Reaches many rows (Rails `reflection.collection?`).
    pub collection: bool,
    /// How many links the relation walks (Rails `reflection.chain.length`).
    pub chain: usize,
    /// A `through` over more than one link: its source or its through is itself a `through`,
    /// or a `has_and_belongs_to_many` (Rails `reflection.nested?`).
    pub nested: bool,
    /// The foreign-key column of a direct link (Rails `reflection.foreign_key`); `None` for a
    /// `through`, which has one per link.
    pub foreign_key: Option<RelColumn>,
    /// Rails `reflection.association_primary_key`.
    pub association_primary_key: Option<RelColumn>,
    /// The owner's column the link starts from (Rails `reflection.active_record_primary_key`);
    /// `None` for a `belongs_to`, whose own column is `foreign_key`.
    pub active_record_primary_key: Option<RelColumn>,
    /// The type column of a polymorphic `as = ..` link (Rails `reflection.type`).
    pub type_column: Option<RelColumn>,
    /// The join table of a `has_and_belongs_to_many` (Rails `reflection.join_table`).
    pub join_table: Option<&'static str>,
    /// The owner's count column of a `counter_cache` declaration (Rails `reflection.counter_cache_column`).
    pub counter_cache: Option<RelColumn>,
    /// Whether the counter column is in use (`false` for `counter_cache(active = false)`).
    pub counter_cache_active: bool,
    /// `autosave` / `autosave = false` as written on the declaration; `None` when not written
    /// (Rails `options[:autosave]`).
    pub autosave: Option<bool>,
    /// Whether a save checks the associated records first (Rails `reflection.validate?`): the
    /// declaration's `validate`, else on for `autosave` and for a collection.
    pub validates: bool,
    /// Declared with a scope, whatever it does (Rails `reflection.scope.present?`). A default scope
    /// of the target, or the scope of an association a `through` goes by, is not this one's.
    pub scoped: bool,
    /// [`Relation::INVERTIBLE`].
    #[doc(hidden)]
    pub invertible: bool,
    /// The further `(from column, to column)` pairs of a composite link.
    #[doc(hidden)]
    pub rest: &'static [(&'static str, &'static str)],
}

/// What the code shared by every relation reads of one, as plain data.
#[doc(hidden)]
#[allow(
    missing_debug_implementations,
    clippy::struct_excessive_bools,
    reason = "function pointers and constants"
)]
pub struct RelationFacts {
    kind: &'static str,
    name: &'static str,
    deprecated: bool,
    through: bool,
    source: &'static crate::facts::Facts,
    pub(crate) target: &'static crate::facts::Facts,
    target_path: fn() -> &'static str,
    counter_active: bool,
    autosave: Option<bool>,
    invertible: bool,
    pub(crate) disable_joins: bool,
    pub(crate) hops: fn() -> Vec<Hop>,
    nested_uses: Option<NestedUses>,
    source_primary_key: Option<RelColumn>,
    association_primary_key: Option<RelColumn>,
    counter_cache: Option<RelColumn>,
    validates: bool,
    scoped: bool,
}

impl RelationFacts {
    /// The facts of `R`, built by the compiler.
    pub(crate) const fn of<R: Relation>() -> &'static Self {
        const {
            &Self {
                kind: R::KIND,
                name: R::NAME,
                deprecated: R::DEPRECATED,
                through: R::THROUGH,
                source: crate::facts::facts::<R::Source>(),
                target: crate::facts::facts::<R::Target>(),
                target_path: std::any::type_name::<R::Target>,
                counter_active: R::COUNTER_ACTIVE,
                autosave: R::AUTOSAVE,
                invertible: R::INVERTIBLE,
                disable_joins: R::DISABLE_JOINS,
                hops: R::hops,
                nested_uses: R::NESTED_USES,
                source_primary_key: R::SOURCE_PRIMARY_KEY,
                association_primary_key: R::ASSOCIATION_PRIMARY_KEY,
                counter_cache: R::COUNTER_CACHE,
                validates: crate::write::graph::validates::<R>(),
                scoped: R::HAS_SCOPE,
            }
        }
    }

    /// See [`uses_of`].
    pub(crate) fn uses(&self, context: crate::ast::UseContext) -> Vec<crate::ast::AssociationUse> {
        self.uses_within(context, None)
    }

    fn uses_within(
        &self,
        context: crate::ast::UseContext,
        outer: Option<crate::ast::UseContext>,
    ) -> Vec<crate::ast::AssociationUse> {
        let mut uses = Vec::new();
        if self.deprecated {
            crate::exec::track_sources();
            uses.push(crate::ast::AssociationUse {
                model: self.source.name,
                association: self.name,
                context,
                location: None,
            });
        }
        if let Some(nested) = self.nested_uses {
            uses.extend(nested(outer));
        }
        uses
    }

    fn info(&self) -> RelationInfo {
        let hops = (self.hops)();
        let first = hops.first();
        let habtm = self.kind == "has_and_belongs_to_many";
        let direct = !self.through;
        RelationInfo {
            kind: self.kind,
            name: self.name,
            model: self.source.name,
            model_table: self.source.table,
            source_primary_key: self.source_primary_key,
            deprecated: self.deprecated,
            target: self.target.name,
            target_table: self.target.table,
            target_path: (self.target_path)(),
            through: self.through,
            collection: self.kind == "has_many" || habtm,
            chain: hops.len(),
            nested: self.through && hops.len() > 2,
            foreign_key: first.filter(|_| direct).map(|h| {
                if self.kind == "belongs_to" {
                    RelColumn::new(h.from_table, h.from_col)
                } else {
                    RelColumn::new(h.to_table, h.to_col)
                }
            }),
            association_primary_key: self.association_primary_key,
            active_record_primary_key: first
                .filter(|_| self.kind != "belongs_to")
                .map(|h| RelColumn::new(h.from_table, h.from_col)),
            type_column: first
                .and_then(|h| h.extra.map(|(table, col, _)| RelColumn::new(table, col)))
                .filter(|_| direct),
            join_table: first.filter(|_| habtm).map(|h| h.to_table),
            counter_cache: self.counter_cache,
            counter_cache_active: self.counter_active,
            autosave: self.autosave,
            validates: self.validates,
            scoped: self.scoped,
            invertible: self.invertible,
            rest: first.filter(|_| direct).map_or(&[], |h| h.rest),
        }
    }
}

impl RelationInfo {
    /// The columns of a composite foreign key after the first.
    fn foreign_key_rest(&self) -> impl Iterator<Item = &'static str> + use<> {
        let own = self.kind == "belongs_to";
        self.rest
            .iter()
            .map(move |(from, to)| if own { *from } else { *to })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn of<R: Relation>() -> Self {
        const { RelationFacts::of::<R>() }.info()
    }

    /// What the relation is, without describing it.
    #[doc(hidden)]
    #[must_use]
    pub const fn __facts<R: Relation>(_relation: R) -> &'static RelationFacts {
        const { RelationFacts::of::<R>() }
    }

    /// Every relation of `relations`, described.
    #[doc(hidden)]
    #[must_use]
    pub fn __all(relations: &[&RelationFacts]) -> Vec<Self> {
        relations.iter().map(|relation| relation.info()).collect()
    }

    /// Rails `reflection.association_primary_key`, which raises when the target has no
    /// primary key: `Error::UnknownPrimaryKey` naming the target.
    ///
    /// # Errors
    /// `Error::UnknownPrimaryKey` when the target (a `through`'s source target) is keyless.
    pub fn try_association_primary_key(&self) -> Result<RelColumn> {
        self.association_primary_key
            .ok_or(Error::UnknownPrimaryKey {
                model: self.target,
                table: self.target_table,
            })
    }

    /// Rails `reflection.active_record_primary_key`, which raises when the model the relation
    /// is declared on has no primary key: the owner's column the link starts from, or, for a
    /// `belongs_to`, the owner's key.
    ///
    /// # Errors
    /// `Error::UnknownPrimaryKey` when the owner is keyless.
    pub fn try_active_record_primary_key(&self) -> Result<RelColumn> {
        self.active_record_primary_key
            .or(self.source_primary_key)
            .ok_or(Error::UnknownPrimaryKey {
                model: self.model,
                table: self.model_table,
            })
    }

    /// The description of `relation` itself.
    #[must_use]
    pub fn describe<R: Relation>(_relation: R) -> Self {
        Self::of::<R>()
    }

    /// Every foreign-key column of a direct link, in key order (Rails `reflection.foreign_key`
    /// for a relation over several columns, `foreign_key: [:blog_id, :blog_post_id]`):
    /// one for an ordinary link, the components of a composite one. Empty for a `through`,
    /// which has one link per hop.
    #[must_use]
    pub fn foreign_key_columns<R: Relation>(_relation: R) -> Vec<RelColumn> {
        if R::THROUGH {
            return Vec::new();
        }
        let Some(hop) = R::hops().into_iter().next() else {
            return Vec::new();
        };
        if R::KIND == "belongs_to" {
            hop.source_cols()
                .into_iter()
                .map(|column| RelColumn::new(hop.from_table, column))
                .collect()
        } else {
            hop.to_cols()
                .into_iter()
                .map(|column| RelColumn::new(hop.to_table, column))
                .collect()
        }
    }
}

/// The join table Rails derives for a `has_and_belongs_to_many` between two tables: their
/// names in lexical order joined by `_`, where a prefix both share (ending in `_`) is written
/// once (`catalog_categories` + `catalog_products` = `catalog_categories_products`).
/// `has_and_belongs_to_many(.., join_table = "..")` names the table; this is the name Rails
/// would have picked.
#[must_use]
pub fn habtm_join_table(left: &str, right: &str) -> String {
    let (a, b) = if left <= right {
        (left, right)
    } else {
        (right, left)
    };
    // `^(.*_)(.+)\0\1(.+)`: the longest shared prefix that ends in `_` and leaves both a rest.
    let shared = a
        .match_indices('_')
        .map(|(i, _)| i + 1)
        .filter(|&n| n < a.len() && n < b.len() && b.starts_with(&a[..n]))
        .max();
    match shared {
        Some(n) => format!("{}{}_{}", &a[..n], &a[n..], &b[n..]),
        None => format!("{a}_{b}"),
    }
}

/// A column a relation names: its table and its name. `name()` is the text for display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RelColumn {
    table: &'static str,
    column: &'static str,
}

impl RelColumn {
    #[doc(hidden)]
    #[must_use]
    pub const fn new(table: &'static str, column: &'static str) -> Self {
        Self { table, column }
    }

    /// The table the column is on.
    #[must_use]
    pub const fn table(self) -> &'static str {
        self.table
    }

    /// The column's name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.column
    }
}

/// The key column of a target that has one, read without requiring it: `KeyProbe::<T>::KEY_COLUMN`
/// names the constant below when `T: Keyed` (an inherent item comes before a trait's), and
/// [`ViaNone`]'s otherwise.
#[doc(hidden)]
#[allow(missing_debug_implementations, reason = "never a value")]
pub struct KeyProbe<T>(std::marker::PhantomData<T>);

impl<T: Keyed> KeyProbe<T> {
    /// The target's key column.
    // Read through `KEY_COLUMNS`: a composite key has no single column, and its
    // `KEY_COLUMN` is a compile-time error.
    pub const KEY_COLUMN: Option<RelColumn> = match T::KEY_COLUMNS {
        [column] => Some(RelColumn::new(T::TABLE, column)),
        _ => None,
    };
}

/// The fallback probe: `T` has no key.
#[doc(hidden)]
pub trait ViaNone {
    /// No key column.
    const KEY_COLUMN: Option<RelColumn> = None;
}

impl<T> ViaNone for KeyProbe<T> {}

/// Rails' `reflection.chain` of `relation`.
#[must_use]
pub fn chain_of<R: Relation>(_relation: R) -> Vec<RelationInfo> {
    R::chain()
}

/// The column a link of `relation` finds its target by (the `through` source's).
#[doc(hidden)]
#[must_use]
pub const fn association_primary_key_of<R: Relation>(_relation: R) -> Option<RelColumn> {
    R::ASSOCIATION_PRIMARY_KEY
}

/// How many `before_add` callbacks the relation declares (Rails `Model.before_add_for_<name>.length`):
/// a relation with the same name on another model has its own list, inherited from nothing.
#[must_use]
pub fn before_add_count<R: Relation>(_relation: R) -> usize {
    R::BEFORE_ADD.len()
}

/// Whether the relation has an inverse (Rails `reflection.has_inverse?`): declared with `inverse_of`,
/// or found as Rails does, by the source model's name over the same foreign key.
// The relation is a zero-sized witness that names the type: it is passed, never read.
#[allow(clippy::needless_pass_by_value)]
pub fn has_inverse<R: Reflected>(relation: R) -> bool {
    relation.__has_inverse()
}

/// What `has_inverse` reflects on: every [`Relation`], and the marker of a `#[polymorphic]` field
/// (a polymorphic `belongs_to`, which declares no inverse).
#[doc(hidden)]
pub trait Reflected {
    /// Whether there is an inverse.
    fn __has_inverse(&self) -> bool;
    /// The inverse (`None` for a polymorphic `belongs_to`).
    fn __inverse_of(&self) -> Option<RelationInfo>;
    /// The target model's name; an error for a polymorphic `belongs_to`.
    fn __klass(&self) -> Result<&'static str>;
}

impl<R: Relation> Reflected for R {
    fn __has_inverse(&self) -> bool {
        <R::Inv as Inverse<R>>::declared()
    }
    fn __inverse_of(&self) -> Option<RelationInfo> {
        <R::Inv as Inverse<R>>::info()
    }
    fn __klass(&self) -> Result<&'static str> {
        Ok(<R::Target as Model>::NAME)
    }
}

/// The class a relation targets (Rails `reflection.klass`): an error for a polymorphic `belongs_to`,
/// whose class is only known per row.
///
/// # Errors
/// [`Error::Configuration`] with Rails' sentence for a polymorphic relation.
// The relation is a zero-sized witness that names the type: it is passed, never read.
#[allow(clippy::needless_pass_by_value)]
pub fn klass_of<R: Reflected>(relation: R) -> Result<&'static str> {
    relation.__klass()
}

/// The inverse of a relation (Rails `reflection.inverse_of`), declared or found by name, or `None`.
// The relation is a zero-sized witness that names the type: it is passed, never read.
#[allow(clippy::needless_pass_by_value)]
pub fn inverse_of<R: Reflected>(relation: R) -> Option<RelationInfo> {
    relation.__inverse_of()
}

/// Compile-time check behind `inverse_of = other`: `I` goes from the target back to the source.
#[doc(hidden)]
#[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
pub fn check_inverse<R, I>()
where
    R: Relation,
    I: Relation<Source = R::Target, Target = R::Source>,
{
}

/// One thing loaded next to a list of `M` rows.
#[doc(hidden)]
pub trait Load<M: Model>: Clone + Send + Sync + 'static {
    /// What is attached to each row.
    type Value: Clone + Debug + Send + Sync + 'static;
    /// The strict-loading mode of a row whose set holds this load in front of loads of mode `T`: `T`
    /// itself, unless this load is a mark.
    #[doc(hidden)]
    type Mode<T: StrictMode>: StrictMode;
    /// Whether this load marks the rows strict (`strict_loading`): only [`StrictMark`].
    #[doc(hidden)]
    const STRICT: bool = false;
    /// Whether this load switches strict loading off for the row (`strict_loading!(false)`):
    /// only [`LooseMark`]. It wins over every strict mark behind it in the set.
    #[doc(hidden)]
    const LOOSE: bool = false;
    /// Load the values for `parents`, one per parent and in the same order.
    #[doc(hidden)]
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send;
    /// Name the statement this load needs for `parents` so a batch can merge it with the
    /// statements of other preloaders. The default asks for nothing: the load sends
    /// its own statements.
    #[doc(hidden)]
    fn plan(&self, _parents: &[M], _plan: &mut Plan) {}
    /// Note the statements a later round of this load will ask for (see [`Plan::expect`]).
    #[doc(hidden)]
    fn anticipate(&self, _plan: &mut Plan) {}
    /// The relation this load reads, when it reads one.
    #[doc(hidden)]
    fn relation_name(&self) -> Option<&'static str> {
        None
    }
    /// Whether `Query::includes` may read this load through a plan shared with its siblings.
    /// False keeps it on its own path: a hop-by-hop through chain.
    #[doc(hidden)]
    fn groups(&self) -> bool {
        true
    }
    /// As [`Load::load`], reading the rows a batch's [`Plan`] already fetched.
    #[doc(hidden)]
    fn load_planned<E: Executor>(
        &self,
        parents: &[M],
        _fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.load(parents, db)
    }
    /// The columns this load adds to the parent statement (`eager_load`): none for a
    /// preload.
    #[doc(hidden)]
    fn eager_columns(&self) -> Vec<Node> {
        Vec::new()
    }
    /// Whether this load reads several target rows per parent from the parent statement.
    #[doc(hidden)]
    fn eager_many(&self) -> bool {
        false
    }
    /// Turn a preload into an `eager_load` of the same relation, because the query refers to its table (Rails
    /// `eager_loading?`): the statement's join is pushed, and those of what is nested in it. Only a plain include can.
    /// `from` is the name the table it starts from is read under.
    #[doc(hidden)]
    fn promote(&mut self, _ast: &mut SelectAst, _from: Option<&'static str>) {}
    /// Whether the query's own `joins` names the association this load came with `includes` for (Rails
    /// `joined_includes_values`).
    #[doc(hidden)]
    fn joined_too(&self, _ast: &SelectAst) -> bool {
        false
    }
    /// Whether this load came with `includes`, which a query may read through a join.
    #[doc(hidden)]
    fn may_join(&self) -> bool {
        false
    }
    /// The name of the polymorphic reference this loads: no one table can be joined for it.
    #[doc(hidden)]
    const POLYMORPHIC: Option<&'static str> = None;
    /// Keep this load a statement of its own (Rails `preload`): no query turns it into a join.
    #[doc(hidden)]
    fn separate(&mut self, ast: &mut SelectAst) {
        ast.separate.extend(Self::POLYMORPHIC);
    }
    /// Join the include for a `pluck` (Rails `has_include?`), what is nested in it too. `from` is the name the
    /// table it starts from is read under.
    #[doc(hidden)]
    fn join_values(&mut self, ast: &mut SelectAst, _from: Option<&'static str>) {
        if Self::POLYMORPHIC.is_some_and(|name| !ast.separate.contains(&name)) {
            self.mark_joined(ast);
        }
    }
    /// Mark the include and what is nested in it as joined. What a join cannot do makes the query invalid.
    #[doc(hidden)]
    fn mark_joined(&mut self, ast: &mut SelectAst) {
        if let Some(name) = Self::POLYMORPHIC {
            ast.invalid = Some(format!(
                "Cannot eagerly load the polymorphic association :{name}: `pluck` reads `includes({name})` through a join, use `preload` or leave it out"
            ));
        }
    }
    /// Join the tables of an `eager_load` this load reads from the parent statement.
    #[doc(hidden)]
    fn eager_joins(&self, _ast: &mut SelectAst, _from: Option<&'static str>) {}
    /// As [`Load::load`], when the parent statement carried [`Load::eager_columns`]: `rows`
    /// are the statement's rows, `groups[i]` the rows of parent `i`, and this load's columns
    /// start at `offset`.
    #[doc(hidden)]
    fn load_rows<E: Executor>(
        &self,
        parents: &[M],
        _groups: &[Vec<usize>],
        _rows: &[crate::driver::Row],
        _offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.load(parents, db)
    }
}

/// Everything loaded next to a list of `M` rows: `()` or `(first, rest)`.
#[doc(hidden)]
pub trait LoadSet<M: Model>: Clone + Send + Sync + Sized + 'static {
    /// The loaded values attached to one row.
    type Values: Clone + Debug + Send + Sync + 'static;
    /// What the query returns per row: `M` when nothing is loaded.
    type Output: Clone + Debug + Send + Sync + 'static;
    /// The strict-loading mode of the rows: the first mark's, or the model's own.
    #[doc(hidden)]
    type Mode: StrictMode;
    /// Whether the set carries a [`StrictMark`]: the rows are strict-loading.
    #[doc(hidden)]
    const STRICT: bool;
    /// Whether the row carrying `values` refuses a lazy association read: a [`StrictMark`] in the
    /// set.
    #[doc(hidden)]
    fn strict_in(values: &Self::Values) -> bool;
    #[doc(hidden)]
    fn wrap(model: M, values: Self::Values) -> Self::Output;
    /// The rows of `ast`, each with the values this set loads.
    #[doc(hidden)]
    fn read_all<E: Executor>(
        self,
        ast: SelectAst,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Output>>> + Send {
        crate::query::fetch_loaded::<M, Self, E>(ast, self, db)
    }
    /// `wrap` undone: the record and what is loaded next to it.
    #[doc(hidden)]
    fn unwrap(output: Self::Output) -> (M, Self::Values);
    #[doc(hidden)]
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
    #[doc(hidden)]
    fn plan(&self, parents: &[M], plan: &mut Plan);
    /// Note the statements a later round of these loads will ask for.
    #[doc(hidden)]
    fn anticipate(&self, _plan: &mut Plan) {}
    /// The relations this set loads, newest first.
    #[doc(hidden)]
    fn relation_names(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// How many relations this set loads.
    #[doc(hidden)]
    const SIZE: usize;
    /// [`Load::promote`] for every load of the set.
    #[doc(hidden)]
    fn promote(&mut self, _ast: &mut SelectAst, _from: Option<&'static str>) {}
    /// [`Load::joined_too`] of any load of the set.
    #[doc(hidden)]
    fn joined_too(&self, _ast: &SelectAst) -> bool {
        false
    }
    /// [`Load::may_join`] of any load of the set.
    #[doc(hidden)]
    fn may_join(&self) -> bool {
        false
    }
    /// [`Load::join_values`] for every load of the set, the oldest first.
    #[doc(hidden)]
    fn join_values(&mut self, _ast: &mut SelectAst, _from: Option<&'static str>) {}
    /// [`Load::mark_joined`] for every load of the set.
    #[doc(hidden)]
    fn mark_joined(&mut self, _ast: &mut SelectAst) {}
    /// Plan the members that group (see [`Load::groups`]).
    #[doc(hidden)]
    fn plan_grouped(&self, parents: &[M], plan: &mut Plan);
    /// Read the members: a grouped one from `fetched`, any other by its own statements.
    #[doc(hidden)]
    fn load_grouped<E: Executor>(
        &self,
        parents: &[M],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
    /// Load a set of two or more through one [`Plan`], so that members whose statements (and
    /// filter binds) are equal send one (Rails' `Preloader` groups by shape). A set of one,
    /// and a member that does not group, keeps its own path.
    #[doc(hidden)]
    fn load_together<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            if const { Self::SIZE >= 2 } {
                // Boxed, so that a set of one relation does not compile it.
                return crate::facts::rare(async move {
                    let mut plan = Plan::default();
                    self.plan_grouped(parents, &mut plan);
                    let fetched = plan.run(db).await?;
                    self.load_grouped(parents, &fetched, db).await
                })
                .await;
            }
            self.load(parents, db).await
        }
    }
    fn load_planned<E: Executor>(
        &self,
        parents: &[M],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
    #[doc(hidden)]
    fn eager_columns(&self) -> Vec<Node>;
    #[doc(hidden)]
    fn eager_many(&self) -> bool;
    #[doc(hidden)]
    fn eager_joins(&self, ast: &mut SelectAst, from: Option<&'static str>);
    #[doc(hidden)]
    fn load_rows<E: Executor>(
        &self,
        parents: &[M],
        groups: &[Vec<usize>],
        rows: &[crate::driver::Row],
        offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
}

impl<M: Model> LoadSet<M> for () {
    const SIZE: usize = 0;
    type Values = ();
    type Output = M;
    type Mode = M::StrictMode;
    const STRICT: bool = false;
    fn strict_in(_values: &()) -> bool {
        strict_by_default::<M>()
    }
    fn wrap(model: M, _values: ()) -> M {
        model
    }
    /// Nothing to load, so none of the code that loads is compiled for the model.
    fn read_all<E: Executor>(
        self,
        ast: SelectAst,
        db: &E,
    ) -> impl Future<Output = Result<Vec<M>>> + Send {
        crate::query::fetch_models::<M, E>(ast, db)
    }
    fn unwrap(output: M) -> (M, ()) {
        (output, ())
    }
    fn load<E: Executor>(
        &self,
        parents: &[M],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let n = parents.len();
        async move { Ok(vec![(); n]) }
    }
    fn plan(&self, _parents: &[M], _plan: &mut Plan) {}
    fn plan_grouped(&self, _parents: &[M], _plan: &mut Plan) {}
    fn load_grouped<E: Executor>(
        &self,
        parents: &[M],
        _fetched: &Fetched,
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let n = parents.len();
        async move { Ok(vec![(); n]) }
    }
    fn load_planned<E: Executor>(
        &self,
        parents: &[M],
        _fetched: &Fetched,
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let n = parents.len();
        async move { Ok(vec![(); n]) }
    }
    fn eager_columns(&self) -> Vec<Node> {
        Vec::new()
    }
    fn eager_many(&self) -> bool {
        false
    }
    #[inline(always)]
    fn eager_joins(&self, _ast: &mut SelectAst, _from: Option<&'static str>) {}
    fn load_rows<E: Executor>(
        &self,
        parents: &[M],
        _groups: &[Vec<usize>],
        _rows: &[crate::driver::Row],
        _offset: usize,
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let n = parents.len();
        async move { Ok(vec![(); n]) }
    }
}

impl<M, H, T> LoadSet<M> for (H, T)
where
    M: Model,
    H: Load<M>,
    T: LoadSet<M>,
{
    const SIZE: usize = 1 + T::SIZE;
    type Values = (H::Value, T::Values);
    type Output = M::Loaded<(H, T)>;
    type Mode = H::Mode<T::Mode>;
    const STRICT: bool = <H as Load<M>>::STRICT || <T as LoadSet<M>>::STRICT;
    fn strict_in(values: &Self::Values) -> bool {
        if <H as Load<M>>::LOOSE {
            return false;
        }
        <H as Load<M>>::STRICT || <T as LoadSet<M>>::strict_in(&values.1)
    }
    fn wrap(model: M, values: Self::Values) -> Self::Output {
        M::__loaded::<(H, T)>(model, values)
    }
    fn unwrap(output: Self::Output) -> (M, Self::Values) {
        M::__unloaded::<(H, T)>(output)
    }
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            let heads = erased(self.0.load(parents, db)).await?;
            let tails = self.1.load(parents, db).await?;
            Ok(heads.into_iter().zip(tails).collect())
        }
    }
    fn plan(&self, parents: &[M], plan: &mut Plan) {
        self.0.plan(parents, plan);
        self.1.plan(parents, plan);
    }
    fn anticipate(&self, plan: &mut Plan) {
        self.0.anticipate(plan);
        self.1.anticipate(plan);
    }
    fn relation_names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.0.relation_name().into_iter().collect();
        names.extend(self.1.relation_names());
        names
    }
    fn promote(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.1.promote(ast, from);
        Load::promote(&mut self.0, ast, from);
    }
    fn joined_too(&self, ast: &SelectAst) -> bool {
        self.0.joined_too(ast) || self.1.joined_too(ast)
    }
    fn may_join(&self) -> bool {
        self.0.may_join() || self.1.may_join()
    }
    fn join_values(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.1.join_values(ast, from);
        self.0.join_values(ast, from);
    }
    fn mark_joined(&mut self, ast: &mut SelectAst) {
        self.1.mark_joined(ast);
        self.0.mark_joined(ast);
    }
    fn plan_grouped(&self, parents: &[M], plan: &mut Plan) {
        // Oldest include first: the set nests the newest `includes` at the head, and Rails reads in
        // the order the includes were written.
        self.1.plan_grouped(parents, plan);
        if self.0.groups() {
            self.0.plan(parents, plan);
        }
    }
    fn load_grouped<E: Executor>(
        &self,
        parents: &[M],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            let heads = if self.0.groups() {
                erased(self.0.load_planned(parents, fetched, db)).await?
            } else {
                erased(self.0.load(parents, db)).await?
            };
            let tails = self.1.load_grouped(parents, fetched, db).await?;
            Ok(heads.into_iter().zip(tails).collect())
        }
    }
    fn load_planned<E: Executor>(
        &self,
        parents: &[M],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            let heads = erased(self.0.load_planned(parents, fetched, db)).await?;
            let tails = self.1.load_planned(parents, fetched, db).await?;
            Ok(heads.into_iter().zip(tails).collect())
        }
    }
    fn eager_columns(&self) -> Vec<Node> {
        let mut columns = self.0.eager_columns();
        let rest = self.1.eager_columns();
        if shared_columns(&columns, &rest).is_some() {
            return rest;
        }
        columns.extend(rest);
        columns
    }
    fn eager_many(&self) -> bool {
        self.0.eager_many() || self.1.eager_many()
    }
    fn eager_joins(&self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.0.eager_joins(ast, from);
        self.1.eager_joins(ast, from);
    }
    fn load_rows<E: Executor>(
        &self,
        parents: &[M],
        groups: &[Vec<usize>],
        rows: &[crate::driver::Row],
        offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            let columns = self.0.eager_columns();
            let (at, skip) = match shared_columns(&columns, &self.1.eager_columns()) {
                Some(at) => (at, 0),
                None => (0, columns.len()),
            };
            let heads = erased(self.0.load_rows(parents, groups, rows, offset + at, db)).await?;
            let tails = self
                .1
                .load_rows(parents, groups, rows, offset + skip, db)
                .await?;
            Ok(heads.into_iter().zip(tails).collect())
        }
    }
}

/// Where in `rest` the columns of an `eager_load` are already: the relation is in the list twice (a query merged
/// with itself), and both read the same ones.
fn shared_columns(columns: &[Node], rest: &[Node]) -> Option<usize> {
    if columns.is_empty() {
        return None;
    }
    rest.windows(columns.len()).position(|run| run == columns)
}

/// What one load of a nested list adds to the scope of an `eager_load`: nothing for a
/// preload, the joined target for a [`JoinedNested`].
#[doc(hidden)]
pub trait EagerStep {
    /// The scope after this load.
    type Step<S: crate::scope::Scope>: crate::scope::Scope;
}

impl<I: Relation> EagerStep for Seeded<I> {
    type Step<S: crate::scope::Scope> = S;
}

impl<R: Relation, N> EagerStep for Include<R, N> {
    type Step<S: crate::scope::Scope> = S;
}

impl EagerStep for StrictMark {
    type Step<S: crate::scope::Scope> = S;
}

/// [`EagerStep`] over a whole list of nested loads.
#[doc(hidden)]
pub trait EagerScope {
    /// The scope after every load of the list.
    type Out<S: crate::scope::Scope>: crate::scope::Scope;
}

impl EagerScope for () {
    type Out<S: crate::scope::Scope> = S;
}

impl<H: EagerStep, T: EagerScope> EagerScope for (H, T) {
    type Out<S: crate::scope::Scope> = T::Out<H::Step<S>>;
}

/// A relation of an eager-loaded target that is joined into the same statement
/// (`Shop::items.eager_load(Item::tags)`, Rails' nested `eager_load` / `JoinDependency`).
#[doc(hidden)]
#[derive(Clone)]
pub struct JoinedNested<I>(I);

impl<R, N> EagerStep for JoinedNested<Include<R, N>>
where
    R: Relation,
    N: EagerScope,
{
    type Step<S: crate::scope::Scope> =
        N::Out<<S as crate::scope::Scope>::Plus<crate::scope::Opt<R::Target>>>;
}

impl<R, N> Load<R::Source> for JoinedNested<Include<R, N>>
where
    R: Relation,
    N: LoadSet<R::Target>,
{
    type Value = <Include<R, N> as Load<R::Source>>::Value;
    type Mode<T: StrictMode> = T;

    fn load<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.0.load(parents, db)
    }
    fn plan(&self, parents: &[R::Source], plan: &mut Plan) {
        self.0.plan(parents, plan);
    }
    fn anticipate(&self, plan: &mut Plan) {
        self.0.anticipate(plan);
    }
    fn relation_name(&self) -> Option<&'static str> {
        self.0.relation_name()
    }
    fn groups(&self) -> bool {
        self.0.groups()
    }
    fn load_planned<E: Executor>(
        &self,
        parents: &[R::Source],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.0.load_planned(parents, fetched, db)
    }
    fn eager_columns(&self) -> Vec<Node> {
        self.0.eager_columns()
    }
    fn eager_many(&self) -> bool {
        self.0.eager_many()
    }
    fn eager_joins(&self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.0.eager_joins(ast, from);
    }
    fn join_values(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.0.join_values(ast, from);
    }
    fn promote(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        self.0.promote(ast, from);
    }
    fn joined_too(&self, ast: &SelectAst) -> bool {
        self.0.joined_too(ast)
    }
    fn load_rows<E: Executor>(
        &self,
        parents: &[R::Source],
        groups: &[Vec<usize>],
        rows: &[crate::driver::Row],
        offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.0.load_rows(parents, groups, rows, offset, db)
    }
}

/// What `Query::eager_load` takes: a relation, one asked for soft-deleted rows
/// (`Author::posts.with_deleted()`), or one with relations of its own.
#[doc(hidden)]
pub trait EagerSpec: Sized {
    /// The relation joined.
    type Rel: Relation;
    /// The load the query carries for it: the relation read from the join.
    type Include;
    /// The scope the query has after the join (and the joins of nested `eager_load`s).
    type Scope<S: crate::scope::Scope>: crate::scope::Scope;
    /// The soft-delete ask, and whether the spec has a filter or order a join cannot hold.
    fn __spec(&self) -> (Option<Deleted>, bool);
    /// The include, read from the parent statement's join.
    fn __into_include(self) -> Self::Include;
}

impl<R: Relation> EagerSpec for R {
    type Rel = R;
    type Include = Include<R, <R::Inv as Inverse<R>>::Eager>;
    type Scope<S: crate::scope::Scope> =
        <S as crate::scope::Scope>::Plus<crate::scope::Opt<R::Target>>;
    fn __spec(&self) -> (Option<Deleted>, bool) {
        (None, false)
    }
    fn __into_include(self) -> Self::Include {
        Include::<R, ()>::joined(None).with_loads(<R::Inv as Inverse<R>>::eager())
    }
}

impl<R: Relation, N: EagerScope> EagerSpec for Include<R, N> {
    type Rel = R;
    type Include = Self;
    type Scope<S: crate::scope::Scope> =
        N::Out<<S as crate::scope::Scope>::Plus<crate::scope::Opt<R::Target>>>;
    fn __spec(&self) -> (Option<Deleted>, bool) {
        self.join_spec()
    }
    fn __into_include(mut self) -> Self {
        self.joined = true;
        self
    }
}

/// A relation prepared for loading: optionally filtered, ordered and with relations
/// of its own (`Post::comments.includes(Comment::author)`).
pub struct Include<R: Relation, N = ()> {
    nested: N,
    /// Read soft-deleted target rows too (`with_deleted`).
    deleted: Option<Deleted>,
    filter: Option<Node>,
    order: Vec<OrderAst>,
    /// Read from the parent statement's own JOIN (`Query::eager_load`).
    joined: bool,
    /// Always a statement of its own (`Query::preload`).
    separate: bool,
    /// The alias the joined target is read under (`Query::eager_load_as`).
    alias: Option<&'static str>,
    /// The alias a nested `eager_load` chose for a table the statement already read (Rails'
    /// `alias_tracker`); set once, when the joins are pushed.
    auto_alias: std::sync::OnceLock<&'static str>,
    /// Target rows already in hand, reused instead of read ([`Include::available`]).
    pool: Vec<R::Target>,
    /// A loaded middle record of a `through` chain per owner (`Include::via_loaded`): the
    /// stage it stands for and each owner's (key, next stage's key).
    middle: Option<(usize, Vec<(Bind, Bind)>)>,
    /// At most this many target rows per parent (`limit_per_parent`).
    per_parent: Option<u64>,
    /// The relation's links, built on first use: a default scope is a function, and one preload
    /// applies it once, however many steps look at the links.
    hops: std::sync::OnceLock<Vec<Hop>>,
    _relation: PhantomData<fn() -> R>,
}

impl<R: Relation, N: Clone> Clone for Include<R, N> {
    fn clone(&self) -> Self {
        Self {
            nested: self.nested.clone(),
            deleted: self.deleted,
            filter: self.filter.clone(),
            order: self.order.clone(),
            joined: self.joined,
            separate: self.separate,
            alias: self.alias,
            auto_alias: self.auto_alias.clone(),
            pool: self.pool.clone(),
            middle: self.middle.clone(),
            per_parent: self.per_parent,
            hops: self.hops.clone(),
            _relation: PhantomData,
        }
    }
}

impl<R: Relation> Include<R, ()> {
    #[doc(hidden)]
    #[must_use]
    pub fn new() -> Self {
        if R::DEPRECATED {
            // Its use is reported while the statement runs, with the line that ran it.
            crate::exec::track_sources();
        }
        Self {
            nested: (),
            deleted: None,
            filter: None,
            order: Vec::new(),
            joined: false,
            separate: false,
            alias: None,
            auto_alias: std::sync::OnceLock::new(),
            pool: Vec::new(),
            middle: None,
            per_parent: None,
            hops: std::sync::OnceLock::new(),
            _relation: PhantomData,
        }
    }

    /// An include read from the parent statement's JOIN of the target under an alias.
    pub(crate) fn joined_as(alias: &'static str) -> Self {
        Self {
            joined: true,
            separate: false,
            alias: Some(alias),
            ..Self::new()
        }
    }

    /// A default include read from the statement's own JOIN (`default_eager_load`).
    #[doc(hidden)]
    #[must_use]
    pub fn __eager() -> Self {
        Self::joined(None)
    }

    /// An include read from the parent statement's JOIN.
    pub(crate) fn joined(deleted: Option<Deleted>) -> Self {
        Self {
            joined: true,
            separate: false,
            deleted,
            ..Self::new()
        }
    }
}

impl<R: Relation, N> Include<R, N> {
    /// The alias the joined target is read under: the one asked for, or the one a repeated table
    /// was given.
    fn read_alias(&self) -> Option<&'static str> {
        self.alias.or_else(|| self.auto_alias.get().copied())
    }

    /// Also join a relation of the target rows into the same statement (`eager_load` of an
    /// `eager_load`: Rails' `JoinDependency` over `includes(a: :b)` with `references`). The
    /// query's scope gains the nested target.
    #[must_use]
    pub fn eager_load<E>(self, spec: E) -> Include<R, (JoinedNested<E::Include>, N)>
    where
        E: EagerSpec,
        E::Rel: Relation<Source = R::Target>,
    {
        self.map_loads(|n| (JoinedNested(spec.__into_include()), n))
    }

    /// The same include with its `nested` loads replaced by `f` of the old ones.
    fn map_loads<L2>(self, f: impl FnOnce(N) -> L2) -> Include<R, L2> {
        Include {
            nested: f(self.nested),
            deleted: self.deleted,
            filter: self.filter,
            order: self.order,
            joined: self.joined,
            separate: self.separate,
            alias: self.alias,
            auto_alias: self.auto_alias,
            pool: self.pool,
            middle: self.middle,
            per_parent: self.per_parent,
            hops: self.hops,
            _relation: PhantomData,
        }
    }

    /// The soft-delete ask and whether the include carries anything a join cannot honour.
    pub(crate) const fn join_spec(&self) -> (Option<Deleted>, bool) {
        (
            self.deleted,
            self.filter.is_some()
                || !self.order.is_empty()
                || !self.pool.is_empty()
                || self.per_parent.is_some(),
        )
    }

    /// The relation's links, built once per include (see the field).
    fn hops(&self) -> Vec<Hop> {
        self.hops.get_or_init(R::hops).clone()
    }

    /// The target's loads are `loads`, a merged query's whole list (`merge_joined_loading`).
    #[doc(hidden)]
    pub fn with_loads<L2>(self, loads: L2) -> Include<R, L2> {
        self.map_loads(|_| loads)
    }

    /// Also load a relation of the target rows.
    #[allow(clippy::type_complexity)]
    pub fn includes<P: Preload<R::Target>>(
        self,
        preload: P,
    ) -> Include<R, (Adopted<R::Target, N, P::Spec>, N)>
    where
        N: Adopt<R::Target, P::Spec>,
    {
        self.map_loads(|n| (n.adopt(preload.into_load()), n))
    }

    /// Load the soft-deleted target rows too: the load without `deleted_at IS NULL`.
    #[must_use]
    pub const fn with_deleted(mut self) -> Self
    where
        R::Target: crate::model::SoftDelete,
    {
        self.deleted = Some(Deleted::With);
        self
    }

    /// Load only the soft-deleted target rows: `deleted_at IS NOT NULL`.
    #[must_use]
    pub const fn only_deleted(mut self) -> Self
    where
        R::Target: crate::model::SoftDelete,
    {
        self.deleted = Some(Deleted::Only);
        self
    }

    /// Load the target rows without the target's default scope (Rails `Target.unscoped { .. }`
    /// around a preload or an eager load): the single-table-inheritance `type IN (..)` stays.
    #[must_use]
    pub const fn unscoped(mut self) -> Self {
        self.deleted = Some(Deleted::Unscoped);
        self
    }

    /// Load only the target rows matching a condition.
    pub fn filter<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<R::Target, I>,
    {
        and_in(&mut self.filter, condition.into_cond_node());
        self
    }

    /// At most `n` target rows for each parent, the first `n` in the include's `order`
    /// (Active Record has no counterpart): one statement numbers the rows
    /// `ROW_NUMBER() OVER (PARTITION BY <owner key> ORDER BY ..)` and keeps the numbers `<= n`.
    #[must_use]
    pub const fn limit_per_parent(mut self, n: u64) -> Self {
        self.per_parent = Some(n);
        self
    }

    /// Also count a `has_many` of the target rows, next to them (nested `with_count`):
    /// `includes(Post::comments.with_count(Comment::replies))` loads each comment's `replies_count()`
    /// in one more statement. `Comment::replies.filter(..)` counts a subset.
    pub fn with_count<A, I>(self, relation: A) -> Include<R, (WithCount<A::Rel>, N)>
    where
        A: CountArg<R::Target, I>,
    {
        self.map_loads(|n| (relation.into_count(), n))
    }

    /// [`with_count`](Self::with_count) under a name of its own.
    pub fn with_count_as<B, A, I>(self, relation: A) -> Include<R, (WithCount<A::Rel, B>, N)>
    where
        B: CountAlias,
        A: CountArg<R::Target, I>,
    {
        self.map_loads(|n| (relation.into_count().named::<B>(), n))
    }

    /// Mark the rows this include loads `strict_loading` (Rails `strict_loading!` on the
    /// children): their own lazy `related(..)` reads fail, and so do those of the rows
    /// the includes already added under it load.
    pub fn strict_loading(self) -> Include<R, (StrictMark, N::Out)>
    where
        N: MarkSet<R::Target, StrictMark>,
    {
        let nested = self.nested.clone().mark_set(&StrictMark);
        self.with_loads((StrictMark, nested))
    }

    /// Order the loaded rows of each parent.
    pub fn order<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<R::Target, I>,
    {
        order.into_orders(&mut self.order);
        self
    }

    /// A middle record of a `through` chain already in hand for `owner` (Rails reuses a loaded
    /// through association): a `Preloader` that reads this include skips the stages up to it and
    /// starts at the one after. It applies when every owner of the batch carries one; a
    /// chain with no link into `middle`'s table is left as it was.
    #[must_use]
    pub fn via_loaded<T: Model>(mut self, owner: &R::Source, middle: &T) -> Self {
        let hops = self.hops();
        let Some(at) = hops
            .iter()
            .take(hops.len().saturating_sub(1))
            .rposition(|h| h.to_table == T::TABLE)
        else {
            return self;
        };
        let (Some(owner_key), Some(next)) = (
            R::source_key(owner),
            T::COLUMNS
                .iter()
                .position(|c| c.name == hops[at + 1].from_col),
        ) else {
            return self;
        };
        let Some(next) = middle.__bind_at(next) else {
            return self;
        };
        let pairs = &mut self.middle.get_or_insert_with(|| (at, Vec::new())).1;
        pairs.push((owner_key.to_bind(), next));
        self
    }

    /// Target rows already in hand (Rails `Preloader.new(.., available_records: pool)`): a
    /// parent whose key matches one of them is given that row and its key is not read; when
    /// every key is covered no statement is sent.
    ///
    /// Only a `belongs_to` or `has_one` reaches one row, so only they take a pool. The pool is
    /// used when the link is a single plain hop: a relation scope, a `filter` on the include,
    /// a polymorphic type test or a `through` chain sends the statement as usual (Rails'
    /// "queries when scoped"). The last row of a key wins.
    #[must_use]
    pub fn available<P>(mut self, pool: P) -> Self
    where
        R::Card: SingleCard,
        P: IntoIterator<Item = R::Target>,
    {
        self.pool.extend(pool);
        self
    }
}

impl<R, N> Load<R::Source> for Include<R, N>
where
    R: Relation,
    N: LoadSet<R::Target>,
{
    type Value = <R::Card as Cardinality>::Wrap<Reached<R, N>>;
    type Mode<T: StrictMode> = T;

    fn load<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.load_with(parents, None, db)
    }

    fn groups(&self) -> bool {
        // A hop-by-hop through joins the batch's plan too: Rails' `Preloader` reads the rows two
        // includes share (`post` under `author` through `post`) once.
        true
    }

    fn relation_name(&self) -> Option<&'static str> {
        Some(R::NAME)
    }

    fn anticipate(&self, plan: &mut Plan) {
        if self.joined || R::DISABLE_JOINS || R::OWNER_SCOPED || R::LINK_OWNER_SCOPED {
            return;
        }
        if self.hop_mode() {
            // Every stage of a through chain a later round asks for: a sibling branch that reads
            // the same stage now waits for it (Rails' `future_tables`, `Preloader::Batch`).
            let mut hops = self.hops();
            apply_deleted(&mut hops, self.deleted);
            for k in 0..hops.len() {
                plan.expect(stage_select(TargetMeta::of::<R::Target>(), &hops, k, None));
            }
            return;
        }
        plan.expect(self.shape());
        if self.nests_planned() {
            self.nested.anticipate(plan);
        }
    }

    fn plan(&self, parents: &[R::Source], plan: &mut Plan) {
        if self.joined || R::DISABLE_JOINS || R::OWNER_SCOPED || R::LINK_OWNER_SCOPED {
            // An owner-dependent scope reads its own statements in `load_with`.
            return;
        }
        if const { many_links::<R>() } && self.hop_mode() {
            self.plan_hops(parents, plan, self.nests_planned());
            return;
        }
        let (_, to_read) = self.split_pool(parents);
        if !to_read.is_empty() {
            let filter = self.filter.clone();
            let order = self.order.clone();
            let deleted = self.deleted;
            let per_parent = self.per_parent;
            let hops = self.hops();
            let tag = self
                .hops()
                .last()
                .and_then(|hop| hop.scope.loads.as_ref())
                .map(|loads| loads.tag.clone())
                .unwrap_or_default();
            plan.add_tagged(
                self.shape(),
                to_read.iter().map(SqlType::to_bind).collect(),
                Box::new(move |chunk| {
                    select_of(
                        TargetMeta::of::<R::Target>(),
                        &hops,
                        filter.as_ref(),
                        &order,
                        deleted,
                        per_parent,
                        chunk,
                    )
                }),
                &tag,
            );
            // A scope that preloads (`-> { includes(:author_address) }`) plans its loads on the
            // rows this statement reads.
            if let Some(loads) = self.hops().last().and_then(|hop| hop.scope.loads.clone()) {
                let this = self.clone();
                let owners = parents.to_vec();
                let done = std::sync::atomic::AtomicBool::new(false);
                plan.follow(Box::new(move |fetched, plan| {
                    use std::sync::atomic::Ordering;
                    if done.load(Ordering::SeqCst) || !fetched.has(&this.shape()) {
                        return;
                    }
                    done.store(true, Ordering::SeqCst);
                    if let Ok(rows) = this.planned_rows(&owners, fetched) {
                        let targets: Vec<R::Target> =
                            rows.into_iter().map(|(target, _)| target).collect();
                        (loads.models)(&targets, plan);
                    }
                }));
            }
        }
        if self.nests_planned() {
            // The relations nested under this one are asked for once its rows are in, so that
            // the nested loads of sibling includes that read the same shape are one statement
            // (Rails' `Preloader` groups by table across levels).
            let this = self.clone();
            let owners = parents.to_vec();
            let done = std::sync::atomic::AtomicBool::new(false);
            plan.follow(Box::new(move |fetched, plan| {
                use std::sync::atomic::Ordering;
                if done.load(Ordering::SeqCst) {
                    return;
                }
                done.store(true, Ordering::SeqCst);
                if let Ok(rows) = this.planned_rows(&owners, fetched) {
                    let targets: Vec<R::Target> =
                        rows.into_iter().map(|(target, _)| target).collect();
                    this.nested.plan(&targets, plan);
                }
            }));
        }
    }

    fn load_planned<E: Executor>(
        &self,
        parents: &[R::Source],
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.load_with(parents, Some(fetched), db)
    }

    fn eager_columns(&self) -> Vec<Node> {
        if !self.joined {
            return Vec::new();
        }
        let mut columns = if let Some(alias) = self.read_alias() {
            <R::Target as Model>::COLUMNS
                .iter()
                .map(|c| crate::pg_func::read_node(Node::column(alias, c.name), c.logical))
                .collect()
        } else {
            crate::query::named_columns(crate::facts::facts::<R::Target>())
        };
        columns.extend(self.nested.eager_columns());
        columns
    }

    fn eager_many(&self) -> bool {
        self.joined && (!<R::Card as Cardinality>::SINGLE || self.nested.eager_many())
    }

    fn may_join(&self) -> bool {
        !self.joined && !self.separate
    }

    fn separate(&mut self, _ast: &mut SelectAst) {
        self.separate = true;
    }

    fn mark_joined(&mut self, ast: &mut SelectAst) {
        if self.separate {
            return;
        }
        if self.filter.is_some()
            || !self.order.is_empty()
            || !self.pool.is_empty()
            || self.per_parent.is_some()
        {
            ast.invalid = Some(format!(
                "`pluck` reads `includes({})` through a join, which has no `filter`, `order`, `available` or limit of its own: use `preload`, or leave it out",
                R::NAME
            ));
        }
        self.joined = true;
        self.nested.mark_joined(ast);
    }

    fn join_values(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        if self.joined {
            let name = self.read_alias().unwrap_or(<R::Target as Model>::TABLE);
            self.nested.join_values(ast, Some(name));
        } else if !self.separate {
            self.mark_joined(ast);
            if ast.invalid.is_none() {
                self.eager_joins(ast, from);
            }
        }
    }

    fn joined_too(&self, ast: &SelectAst) -> bool {
        let own = std::any::TypeId::of::<R>();
        !self.separate
            && ast.joins.iter().any(|join| {
                join.asked
                    && !join.left
                    && join.link.as_ref().is_some_and(|link| {
                        link.target && link.start == ast.table && link.path.last() == Some(&own)
                    })
            })
    }

    fn promote(&mut self, ast: &mut SelectAst, from: Option<&'static str>) {
        let plain = !self.separate
            && self.filter.is_none()
            && self.order.is_empty()
            && self.pool.is_empty()
            && self.per_parent.is_none()
            && self.alias.is_none()
            && !R::DISABLE_JOINS
            && !R::OWNER_SCOPED
            && !R::LINK_OWNER_SCOPED;
        if !self.joined && plain {
            self.joined = true;
            // What is nested is not joined yet: this pushes the link of this relation alone.
            self.eager_joins(ast, from);
        }
        if self.joined {
            let name = self.read_alias().unwrap_or(<R::Target as Model>::TABLE);
            self.nested.promote(ast, Some(name));
        }
    }

    fn eager_joins(&self, ast: &mut SelectAst, from: Option<&'static str>) {
        if self.joined && self.alias.is_none() {
            // Every level of the tree is a join: a filter, order or pool on it is not one, and a
            // scope that reads the owner cannot be joined.
            if self.filter.is_some() || !self.order.is_empty() || !self.pool.is_empty() {
                ast.invalid = Some(
                    "`eager_load` reads the join: a `filter`, `order` or `available` on the relation needs `includes`"
                        .to_owned(),
                );
            }
            if R::OWNER_SCOPED || R::LINK_OWNER_SCOPED {
                ast.invalid = Some(format!(
                    "The association scope '{}' is instance dependent (the scope block takes an argument). Eager loading instance dependent scopes is not supported.",
                    R::NAME
                ));
            }
            // The target's table is one the statement already reads (a tree that reaches it by
            // two paths): it is joined under Rails' alias, and what hangs off it follows.
            let hops = R::hops();
            // The alias candidate is `<plural_name>_<parent table>`, the parent being the table the
            // link starts from (`reflection.alias_candidate(parent.table_name)`), not a join
            // table a `through` or habtm chain passes on the way. The root keeps its own name
            // (typed columns name it); a nested load that reaches the root's table again reads
            // it under the candidate (`Developer.includes(projects: :developers)`:
            // `developers_projects_2`). A first-level load back to the root is a self-join and is
            // named the same way (`Person.eager_load(:primary_contact)`: `primary_contacts_people`),
            // as Rails' alias tracker does; `eager_load_as` names it by a typed alias instead.
            let target_alias = hops.last().zip(hops.first()).and_then(|(last, first)| {
                let taken = ast.names_read();
                taken.contains(&last.to_table).then(|| {
                    rails_alias(
                        &format!("{}_{}", plural_name::<R>(), first.from_table),
                        &taken,
                    )
                })
            });
            let name = push_forward_joins::<R>(ast, true, false, self.deleted, from, target_alias);
            // Set once: the joins of a query are built once, when `eager_load` adds the include,
            // against that query's own tables, so the name cannot go stale for another statement.
            if hops.last().is_some_and(|last| last.to_table != name) {
                let _ = self.auto_alias.set(name);
            }
            self.nested.eager_joins(ast, Some(name));
        }
    }

    fn load_rows<E: Executor>(
        &self,
        parents: &[R::Source],
        groups: &[Vec<usize>],
        rows: &[crate::driver::Row],
        offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        self.load_rows_of(parents, groups, rows, offset, db)
    }
}

// ---- hop-by-hop through preload ------------------------------------------------------

/// Whether a link is read by a plain statement of its own table: no
/// composite key, no scope part a single-table statement cannot hold, a key decoder stamped.
fn hop_walkable(hop: &Hop) -> bool {
    hop.rest.is_empty()
        && hop.key.is_some()
        && hop.scope.pending.is_none()
        && hop.scope.limit.is_none()
        && hop.scope.offset.is_none()
        && hop.scope.joins.is_empty()
}

/// The statement of stage `k` of a through chain for `keys` (empty: the shape): a middle link
/// reads its match key and the next link's key, the last reads the target and its match key.
fn stage_select(t: TargetMeta, hops: &[Hop], k: usize, keys: Option<&[Bind]>) -> SelectAst {
    let hop = &hops[k];
    let table = hop.to_table;
    let matched = Node::column(table, hop.to_col);
    let columns = if k + 1 == hops.len() {
        // The key is read from the model's own column when the target has it (Rails: `t.*`).
        if target_slot(t, table, hop.to_col).is_some() {
            t.columns_nodes()
        } else {
            let mut columns = t.named_nodes();
            columns.push(matched.clone());
            columns
        }
    } else {
        // A middle table has no model here: `t.*`, and the keys are found by name.
        vec![Node::TableStar(table, hop.star)]
    };
    let mut ast = SelectAst::new(table, columns);
    ast.model = hop.model;
    // A polymorphic link tests the type column of the table it holds: the reached table here,
    // the table this stage reads when the next link starts from it.
    if let Some(extra) = hop.extra.filter(|extra| extra.0 == hop.to_table) {
        ast.and_filter(extra_node(extra));
    }
    if let Some(next) = hops.get(k + 1)
        && let Some(extra) = next.extra.filter(|extra| extra.0 != next.to_table)
    {
        ast.and_filter(extra_node(extra));
    }
    // The shape (no keys) carries no key term: an empty `IN ()` would hide the scope's own terms.
    if let Some(keys) = keys {
        ast.and_filter(match keys {
            // One owner reads `= ?` (Rails: `where(key => [id])`).
            [key] => eq_key(matched, key.clone()),
            _ => in_keys(matched, keys.iter().cloned()),
        });
    }
    if let Some(filter) = &hop.scope.filter {
        ast.and_filter(filter.clone());
    }
    ast.order.extend(hop.scope.order.iter().cloned());
    if k + 1 == hops.len() && hop.scope.distinct {
        ast.distinct = true;
    }
    // The link's own `annotate` comment, then the relation's, which rides every stage it reads.
    for hop in [Some(hop), hops.last()].into_iter().flatten() {
        for note in &hop.scope.annotations {
            ast.annotate(note);
        }
    }
    ast
}

/// Where the target's own column `column` of `table` sits in a statement that reads the target's
/// columns first: the owner key of a preload needs no column of its own when the target has it.
fn target_slot(t: TargetMeta, table: &str, column: &str) -> Option<usize> {
    if table != t.table {
        return None;
    }
    t.columns.iter().position(|c| c.name == column)
}

/// The position of a preload statement's owner key in its row.
fn owner_slot(t: TargetMeta, hops: &[Hop]) -> usize {
    match hops {
        [hop] if hop.rest.is_empty() => target_slot(t, hop.to_table, hop.to_col),
        _ => None,
    }
    .unwrap_or(t.columns.len())
}

/// The stamp of one owner's link scope: the blank statement when the scope added only a filter
/// and an order, those two carried on it; `None` when it changed anything else.
fn owner_stamp((blank, mut scoped): (SelectAst, SelectAst)) -> Option<SelectAst> {
    let (filter, order) = (scoped.filter.take(), std::mem::take(&mut scoped.order));
    if scoped != blank {
        return None;
    }
    let mut stamp = blank;
    stamp.filter = filter;
    stamp.order = order;
    Some(stamp)
}

/// A `through` whose first link reads the owner: one statement of the link per distinct
/// stamp and chunk of owner keys; the `(match key -> next keys)` map and the next keys, in order.
#[allow(clippy::type_complexity)]
async fn read_links<E: Executor>(
    t: TargetMeta,
    hops: &[Hop],
    stamps: &[SelectAst],
    keys: &[Option<Bind>],
    db: &E,
) -> Result<(FxHashMap<BindKey, Vec<Bind>>, Vec<Bind>)> {
    let decode_match = hops[0].key.ok_or_else(no_decoder)?;
    let decode_next = hops[1].key.ok_or_else(no_decoder)?;
    let mut first = hops.to_vec();
    if first[0].scope.pending == Some(OWNER_ONLY) {
        first[0].scope.pending = None;
    }
    let mut groups: Vec<(usize, Vec<Bind>)> = Vec::new();
    for (at, key) in keys.iter().enumerate() {
        let Some(bind) = key else {
            continue;
        };
        let group = if let Some(group) = groups
            .iter()
            .position(|(head, _)| stamps[*head] == stamps[at])
        {
            group
        } else {
            groups.push((at, Vec::new()));
            groups.len() - 1
        };
        if !groups[group].1.contains(bind) {
            groups[group].1.push(bind.clone());
        }
    }
    let key_width = hops[0].to_cols().len();
    let mut links: FxHashMap<BindKey, Vec<Bind>> = FxHashMap::default();
    let mut next: Vec<Bind> = Vec::new();
    for (head, binds) in &groups {
        let stamp = &stamps[*head];
        for chunk in binds.chunks(chunk_of(key_width)) {
            let mut ast = stage_select(t, &first, 0, Some(chunk));
            if let Some(scope) = &stamp.filter {
                ast.filter = Some(match ast.filter.take() {
                    Some(rest) => scope.clone().and(rest),
                    None => scope.clone(),
                });
            }
            let mut order = stamp.order.clone();
            order.append(&mut ast.order);
            ast.order = order;
            let statement = crate::render::select(&ast, db.dialect())?;
            let mut taken = FxHashSet::default();
            for row in &db.__fetch(statement).await? {
                // The link table is read as `t.*`: its keys are found by name.
                let at_match = row.index_of(hops[0].to_col).ok_or_else(no_decoder)?;
                let at_next = row.index_of(hops[1].from_col).ok_or_else(no_decoder)?;
                let (Some(m), Some(n)) = (decode_match(row, at_match)?, decode_next(row, at_next)?)
                else {
                    continue;
                };
                if hops[0].scope.first && !taken.insert(bkey(&m)) {
                    continue;
                }
                if !next.contains(&n) {
                    next.push(n.clone());
                }
                links.entry(bkey(&m)).or_default().push(n);
            }
        }
    }
    Ok((links, next))
}

/// The target rows `next` keys reach over the rest of a `through` chain, each with its owner key.
async fn read_reached<E: Executor>(
    t: TargetMeta,
    rest: &[Hop],
    filter: Option<&Node>,
    order: &[OrderAst],
    next: &[Bind],
    db: &E,
) -> Result<Vec<(Bind, crate::driver::Row)>> {
    let decode_next = rest[0].key.ok_or_else(no_decoder)?;
    // The key sits where the target's own column is when it has one.
    let width = owner_slot(t, rest);
    let mut out = Vec::new();
    for chunk in next.chunks(chunk_of(rest[0].to_cols().len())) {
        let ast = select_of(t, rest, filter, order, None, None, chunk);
        if ast.is_empty_set() {
            continue;
        }
        let statement = crate::render::select(&ast, db.dialect())?;
        for row in Names::of_list(&ast.columns).rows(db.__fetch(statement).await?)? {
            if let Some(key) = decode_next(&row, width)? {
                out.push((key, row));
            }
        }
    }
    Ok(out)
}

/// Owners whose scope stamps are equal, with the distinct keys of each group, for each group of
/// two or more: `(first owner, keys)`. An owner with no stamp or no key is in none.
fn share_groups(scopes: &[Option<SelectAst>], keys: &[Option<Bind>]) -> Vec<(usize, Vec<Bind>)> {
    let mut shared: Vec<(usize, Vec<Bind>)> = Vec::new();
    for at in 0..scopes.len() {
        let (Some(stamp), Some(_)) = (&scopes[at], &keys[at]) else {
            continue;
        };
        let group = scopes
            .iter()
            .filter(|other| other.as_ref() == Some(stamp))
            .count();
        if group < 2
            || scopes[..at]
                .iter()
                .any(|earlier| earlier.as_ref() == Some(stamp))
        {
            continue;
        }
        let mut binds: Vec<Bind> = Vec::new();
        for (other, key) in scopes.iter().zip(keys) {
            if other.as_ref() != Some(stamp) {
                continue;
            }
            if let Some(bind) = key
                && !binds.contains(bind)
            {
                binds.push(bind.clone());
            }
        }
        shared.push((at, binds));
    }
    shared
}

/// The rows of an include's statements for `binds`, one statement per chunk of keys. With a
/// `stamp`, an owner group's own filter and order join each statement.
#[allow(clippy::too_many_arguments)]
async fn read_target_chunks<E: Executor>(
    t: TargetMeta,
    hops: Vec<Hop>,
    filter: Option<&Node>,
    order: &[OrderAst],
    deleted: Option<Deleted>,
    per_parent: Option<u64>,
    binds: &[Bind],
    stamp: Option<&SelectAst>,
    db: &E,
) -> Result<Vec<crate::driver::Row>> {
    let key_width = hops.first().map_or(1, |hop| hop.to_cols().len());
    let mut rows = Vec::new();
    for chunk in binds.chunks(chunk_of(key_width)) {
        let mut ast = select_of(t, &hops, filter, order, deleted, per_parent, chunk);
        if let Some(stamp) = stamp {
            if ast.pending == Some(OWNER_ONLY) && ast.limit.is_none() && ast.offset.is_none() {
                // The marker says "one owner"; this statement is the group's, built from an
                // owner scope that adds only a filter and an order.
                ast.pending = None;
            }
            if let Some(scope) = &stamp.filter {
                ast.filter = Some(match ast.filter.take() {
                    Some(rest) => scope.clone().and(rest),
                    None => scope.clone(),
                });
            }
            let mut order = stamp.order.clone();
            order.append(&mut ast.order);
            ast.order = order;
        }
        if ast.is_empty_set() {
            continue;
        }
        let statement = crate::render::select(&ast, db.dialect())?;
        let read = Names::of_list(&ast.columns).rows(db.__fetch(statement).await?)?;
        // The usual one chunk hands its rows on as read.
        if rows.is_empty() {
            rows = read;
        } else {
            rows.extend(read);
        }
    }
    Ok(rows)
}

fn no_decoder() -> Error {
    Error::Configuration("a link with no key decoder".into())
}

/// The distinct `items` by `key`, first seen first.
fn distinct_by<T, K: Hash + Eq>(
    items: impl IntoIterator<Item = T>,
    key: impl Fn(&T) -> K,
) -> Vec<T> {
    let items = items.into_iter();
    let mut seen =
        FxHashSet::with_capacity_and_hasher(items.size_hint().1.unwrap_or(0), <_>::default());
    let mut out = Vec::with_capacity(items.size_hint().1.unwrap_or(0));
    out.extend(items.filter(|item| seen.insert(key(item))));
    out
}

/// The `(match key, next key)` pairs of each middle stage `fetched` holds for `owners`, stopping
/// after `stage` stages, and the keys the next stage reads.
#[allow(clippy::significant_drop_tightening, reason = "guard scope kept")]
fn walk_stages(
    t: TargetMeta,
    relation: std::any::TypeId,
    hops: &[Hop],
    owners: &[Bind],
    fetched: &Fetched,
    from: usize,
    stage: usize,
) -> Result<Arc<Walked>> {
    let at = (relation, from, stage);
    let shapes: Vec<SelectAst> = (from..stage.min(hops.len() - 1))
        .map(|k| stage_select(t, hops, k, None))
        .collect();
    let mut walks = fetched.walks.lock().unwrap_or_else(PoisonError::into_inner);
    // Rows read after a walk count only when no later entry is (a twin of) a walked shape.
    let fresh = |upto: usize| {
        !fetched.entries[upto..]
            .iter()
            .any(|(known, _)| shapes.iter().any(|s| known == s || star_twin(known, s)))
    };
    if let Some(walk) = walks
        .iter()
        .find(|w| w.0 == at && w.1 == owners && w.2 == shapes && fresh(w.3))
    {
        return Ok(walk.4.clone());
    }
    let mut index: FxHashMap<BindKey, usize> = owners.iter().map(bkey).zip(0..).collect();
    let (mut keys, mut levels) = (None, Vec::new());
    for (k, shape) in (from..).zip(&shapes) {
        let decode_match = hops[k].key.ok_or_else(no_decoder)?;
        let decode_next = hops[k + 1].key.ok_or_else(no_decoder)?;
        let (mut pairs, mut next) = (Vec::new(), Vec::new());
        let mut found = FxHashMap::with_capacity_and_hasher(index.len(), <_>::default());
        let mut taken = FxHashSet::default();
        // The middle table is read as `t.*`: its keys are found by name, once per stage.
        let mut slots: Option<(usize, usize)> = None;
        for row in fetched.rows(shape) {
            let (at_match, at_next) = if let Some(slots) = slots {
                slots
            } else {
                let found = (
                    row.index_of(hops[k].to_col).ok_or_else(no_decoder)?,
                    row.index_of(hops[k + 1].from_col).ok_or_else(no_decoder)?,
                );
                *slots.insert(found)
            };
            let (Some(m), Some(n)) = (decode_match(row, at_match)?, decode_next(row, at_next)?)
            else {
                continue;
            };
            let Some(&m) = index.get(&bkey(&m)) else {
                continue;
            };
            // A `has_one` link hands one row per owner on (the first of its order).
            if hops[k].scope.first && !taken.insert(m) {
                continue;
            }
            let n = *found.entry(bkey(&n)).or_insert_with(|| {
                next.push(n);
                next.len() - 1
            });
            pairs.push((m, n));
        }
        pairs.sort_by_key(|pair| pair.0);
        levels.push(pairs);
        (keys, index) = (Some(next), found);
    }
    let walked = Arc::new((levels, keys.unwrap_or_else(|| owners.to_vec())));
    walks.push((
        at,
        owners.to_vec(),
        shapes,
        fetched.entries.len(),
        walked.clone(),
    ));
    Ok(walked)
}

/// The last stage of a hop-by-hop read: the rows to build targets of, and for each owner in turn the
/// targets it reaches, as `(owner, target)`. A target is a place among those rows, or past them among
/// `pooled`, the keys of the targets already in hand.
#[allow(
    clippy::too_many_arguments,
    reason = "one relation's facts, apart from its types"
)]
fn walk_hops<'f>(
    t: TargetMeta,
    relation: std::any::TypeId,
    hops: &[Hop],
    owners: &[Bind],
    skipped: Option<&(usize, Vec<Bind>)>,
    middle: &[(Bind, Bind)],
    pooled: &[BindKey],
    fetched: &'f Fetched,
) -> Result<(Vec<&'f crate::driver::Row>, Vec<(usize, usize)>)> {
    let last = hops.len() - 1;
    let (start, first_keys) = skipped.map_or((0, owners), |(at, keys)| (*at, &keys[..]));
    let walked = walk_stages(t, relation, hops, first_keys, fetched, start, last)?;
    let place: FxHashMap<BindKey, usize> = walked.1.iter().map(bkey).zip(0..).collect();
    let decode_last = hops[last].key.ok_or_else(no_decoder)?;
    let width = target_slot(t, hops[last].to_table, hops[last].to_col).unwrap_or(t.columns.len());
    // Every target the last stage read (a pooled key's row stands in for them): the place of its
    // key, its place in the statement and its place in the answer.
    let shape = stage_select(t, hops, last, None);
    let in_hand: FxHashSet<&BindKey> = pooled.iter().collect();
    let mut read = Vec::with_capacity(fetched.rows(&shape).count());
    let mut items: Vec<(usize, usize, usize)> = Vec::with_capacity(read.capacity() + pooled.len());
    for (index, row) in fetched.rows(&shape).enumerate() {
        if let Some(key) = decode_last(row, width)?.map(|key| bkey(&key))
            && !in_hand.contains(&key)
            && let Some(&at) = place.get(&key)
        {
            items.push((at, index, read.len()));
            read.push(row);
        }
    }
    for (at, key) in pooled.iter().enumerate() {
        if let Some(&place) = place.get(key) {
            items.push((place, 0, read.len() + at));
        }
    }
    items.sort_by_key(|item| item.0);
    // Rails' `ThroughAssociation` sorts an owner's records by the order the target statement
    // returned them when the scope has an order (`through_association.rb:33`).
    let scope = &hops[last].scope;
    let mut out = Vec::with_capacity(owners.len());
    let (mut mine, mut seen) = (Vec::new(), FxHashSet::default());
    for (owner, bind) in owners.iter().enumerate() {
        let mut reached = |start: usize| {
            reach(&walked.0, start, &mut |n| {
                let at = items.partition_point(|item| item.0 < n);
                mine.extend(items[at..].iter().take_while(|item| item.0 == n));
            });
        };
        if skipped.is_some() {
            middle
                .iter()
                .filter(|(k, _)| bkey(k) == bkey(bind))
                .filter_map(|(_, n)| first_keys.iter().position(|f| bkey(f) == bkey(n)))
                .for_each(reached);
        } else {
            reached(owner);
        }
        if scope.distinct {
            // `records.uniq!`: one entry per row the target statement returned.
            seen.clear();
            mine.retain(|(_, index, _)| seen.insert(*index));
        }
        if !scope.order.is_empty() {
            mine.sort_by_key(|(_, index, _)| *index);
        }
        out.extend(mine.iter().map(|&(_, _, target)| (owner, target)));
        mine.clear();
    }
    Ok((read, out))
}

/// The places among `columns` of the columns the first link compares, in key order.
fn link_slots(hops: &[Hop], columns: &[ColumnInfo]) -> Option<Vec<usize>> {
    let compared = hops.first()?.to_cols().into_iter();
    compared
        .map(|column| columns.iter().position(|c| c.name == column))
        .collect()
}

/// The values at `slots` as one bind, a row for a composite link.
fn bind_at(binds: &[Bind], slots: &[usize]) -> Option<Bind> {
    let parts: Option<Vec<Bind>> = slots.iter().map(|&at| binds.get(at).cloned()).collect();
    let mut parts = parts?;
    Some(if parts.len() == 1 {
        parts.remove(0)
    } else {
        Bind::Row(parts)
    })
}

/// Keys and where each is: the one kind of table a preload looks its keys up in, since every other
/// kind is compiled for every key type.
type Places<'a, K> = FxHashMap<&'a K, usize>;

/// Whether `R` can be read hop by hop: its chain has more than one link. As a constant, so that the
/// code of such a chain is not compiled for every plain relation.
const fn many_links<R: Relation>() -> bool {
    const HABTM: &[u8] = b"has_and_belongs_to_many";
    if R::THROUGH {
        return true;
    }
    let kind = R::KIND.as_bytes();
    let mut at = 0;
    while at < kind.len() && at < HABTM.len() && kind[at] == HABTM[at] {
        at += 1;
    }
    at == kind.len() && at == HABTM.len()
}

/// Call `found` with each key `key` reaches through `levels` (pairs sorted by from key), in walk order.
fn reach(levels: &[Vec<(usize, usize)>], key: usize, found: &mut dyn FnMut(usize)) {
    let Some((pairs, rest)) = levels.split_first() else {
        return found(key);
    };
    let at = pairs.partition_point(|pair| pair.0 < key);
    for &(_, n) in pairs[at..].iter().take_while(|pair| pair.0 == key) {
        reach(rest, n, found);
    }
}

/// The statement that reads the targets of `chunk`'s keys, owner key last.
fn select_of(
    t: TargetMeta,
    base: &[Hop],
    filter: Option<&Node>,
    order: &[OrderAst],
    deleted: Option<Deleted>,
    per_parent: Option<u64>,
    chunk: &[Bind],
) -> SelectAst {
    // Built once: a default scope is a function and a read applies it once.
    let mut hops = base.to_vec();
    apply_deleted(&mut hops, deleted);
    let (mut ast, first) = chain_select_hops(&hops, t.table, Vec::new());
    let keyed = owner_slot(t, base) == t.columns.len();
    ast.columns = if keyed || per_parent.is_some() {
        t.named_nodes()
    } else {
        t.columns_nodes()
    };
    if keyed {
        ast.columns.extend(flat_columns(first.clone()));
    }
    let partition = flat_columns(first.clone());
    ast.and_filter(match chunk {
        [key] => eq_key(first, key.clone()),
        _ => in_keys(first, chunk.iter().cloned()),
    });
    if let Some(filter) = filter {
        ast.and_filter(filter.clone());
    }
    apply_scope_shape(&mut ast, base);
    crate::query::lead_with_default_scope(&mut ast, base);
    ast.order.extend(order.iter().cloned());
    match per_parent {
        Some(n) => windowed_per_parent(t, ast, partition, n),
        None => ast,
    }
}

/// `ast`, the statement of a preload, numbered per owner and cut to `n` rows each: the rows
/// are `ROW_NUMBER() OVER (PARTITION BY <owner key> ORDER BY <ast's order>)` in a derived table
/// named for the target, the numbers `<= n` are kept outside. The owner key columns that are not
/// the target's own are carried out under `__o<i>` so the row keeps its layout (target columns,
/// then the key).
fn windowed_per_parent(
    t: TargetMeta,
    mut inner: SelectAst,
    partition: Vec<Node>,
    n: u64,
) -> SelectAst {
    use crate::ast::{Func, WindowAst};
    const NUMBER: &str = "__rn";
    const OWNERS: [&str; 4] = ["__o0", "__o1", "__o2", "__o3"];
    let own = t.columns.len();
    let mut outer_columns = t.named_nodes();
    let mut keys: Vec<Node> = Vec::new();
    for (i, column) in inner.columns.split_off(own).into_iter().enumerate() {
        let alias = OWNERS.get(i).copied().unwrap_or("__o3");
        inner.columns.push(Node::Aliased(Box::new(column), alias));
        outer_columns.push(Node::AliasRef(alias));
        keys.push(Node::AliasRef(alias));
    }
    let order = std::mem::take(&mut inner.order);
    inner.columns.push(Node::Aliased(
        Box::new(Node::Over {
            func: Box::new(Node::Func(Func::RowNumber, Vec::new())),
            window: Box::new(WindowAst {
                partition,
                order,
                frame: None,
                named: None,
            }),
        }),
        NUMBER,
    ));
    let mut ast = SelectAst::new(t.table, outer_columns);
    ast.model = inner.model;
    ast.from = Some(Box::new(inner));
    ast.and_filter(Node::AliasRef(NUMBER).binary(
        BinOp::Le,
        Node::Bind(Bind::I64(i64::try_from(n).unwrap_or(i64::MAX))),
    ));
    ast.order = keys
        .into_iter()
        .map(|expr| OrderAst {
            expr,
            desc: false,
            nulls: None,
            bare: false,
        })
        .collect();
    ast.order.push(OrderAst {
        expr: Node::AliasRef(NUMBER),
        desc: false,
        nulls: None,
        bare: false,
    });
    ast
}

impl<R, N> Include<R, N>
where
    R: Relation,
    N: LoadSet<R::Target>,
{
    /// The statement this include sends, with one placeholder key: what a batch compares to merge
    /// includes. An empty key list is the constant false and drops every other condition,
    /// so the shapes of two relations that differ only in their scope would be equal.
    fn shape(&self) -> SelectAst {
        let width = self.hops().first().map_or(1, |hop| hop.to_cols().len());
        let key = if width > 1 {
            Bind::Row(vec![Bind::I64(0); width])
        } else {
            Bind::I64(0)
        };
        self.select(&[key])
    }

    /// The statement of this include for `chunk`'s keys.
    fn select(&self, chunk: &[Bind]) -> SelectAst {
        select_of(
            TargetMeta::of::<R::Target>(),
            &self.hops(),
            self.filter.as_ref(),
            &self.order,
            self.deleted,
            self.per_parent,
            chunk,
        )
    }

    /// The rows of this include's statements for `binds`, one statement per chunk of keys; with a
    /// `stamp`, the group's own scope joins each statement (an owner scope that adds only a filter
    /// and an order).
    fn read_chunks<'a, E: Executor>(
        &'a self,
        binds: &'a [Bind],
        stamp: Option<&'a SelectAst>,
        db: &'a E,
    ) -> impl Future<Output = Result<Vec<crate::driver::Row>>> + Send + 'a {
        let hops = self.hops();
        let db = crate::exec::Erased::new(db);
        async move {
            read_target_chunks(
                TargetMeta::of::<R::Target>(),
                hops,
                self.filter.as_ref(),
                &self.order,
                self.deleted,
                self.per_parent,
                binds,
                stamp,
                &db,
            )
            .await
        }
    }

    /// Whether a `Preloader` reads this include hop by hop: a `through` chain of plain
    /// links with no filter, order or composite key of its own.
    fn hop_mode(&self) -> bool {
        let hops = self.hops();
        debug_assert!(
            const { many_links::<R>() } || hops.len() < 2,
            "{} has more than one link",
            R::NAME
        );
        hops.len() > 1
            && !R::DISABLE_JOINS
            && !R::OWNER_SCOPED
            && !R::LINK_OWNER_SCOPED
            && !self.joined
            && self.filter.is_none()
            && self.order.is_empty()
            && self.per_parent.is_none()
            && hops.iter().all(hop_walkable)
            // `distinct` reads on the last link only (Rails' `records.uniq!` over the source's scope).
            && hops[..hops.len() - 1].iter().all(|h| !h.scope.distinct)
            // Rails reads a polymorphic chain whose scopes hold a condition in one join-based
            // statement, not hop by hop (`nested_through_associations_test`).
            && (hops.iter().all(|h| h.extra.is_none()) || hops.iter().all(|h| h.scope.filter.is_none()))
    }

    /// The pool row of `key` on the last link (the target's column the link compares).
    fn pool_by_key(&self, hop: &Hop) -> FxHashMap<BindKey, R::Target> {
        let columns = <R::Target as Model>::COLUMNS;
        let at = columns.iter().position(|c| c.name == hop.to_col);
        let at = at.filter(|_| self.pool_applies_to(hop));
        let bound = |row: &R::Target| Some((bkey(&row.__bind_at(at?)?), row.clone()));
        self.pool.iter().filter_map(bound).collect()
    }

    fn pool_applies_to(&self, hop: &Hop) -> bool {
        let scope = &hop.scope;
        !self.pool.is_empty()
            && hop.extra.is_none()
            && hop.to_table == <R::Target as Model>::TABLE
            && scope.filter.is_none()
            && scope.order.is_empty()
            && !scope.distinct
            && scope.pending.is_none()
            && scope.limit.is_none()
            && scope.offset.is_none()
            && scope.joins.is_empty()
    }

    /// The stage a loaded middle record lets the walk start after, with the keys it reads, when
    /// every owner carries one (a partly loaded batch reads the chain as usual).
    fn middle_start(&self, owners: &[Bind]) -> Option<(usize, Vec<Bind>)> {
        let (at, pairs) = self.middle.as_ref()?;
        let covered = owners
            .iter()
            .all(|o| pairs.iter().any(|(k, _)| bkey(k) == bkey(o)));
        if !covered {
            return None;
        }
        let mut seen = FxHashSet::default();
        let keys = pairs
            .iter()
            .filter(|(k, _)| owners.iter().any(|o| bkey(o) == bkey(k)))
            .filter(|(_, n)| seen.insert(bkey(n)))
            .map(|(_, n)| n.clone())
            .collect();
        Some((*at + 1, keys))
    }

    /// Wraps each owner's `targets` (nested loads, inverse) the way every preload path ends.
    fn finish_per_parent<E: Executor>(
        &self,
        parents: &[R::Source],
        per_parent: Vec<Vec<R::Target>>,
        db: &E,
    ) -> impl Future<Output = Result<Vec<<Self as Load<R::Source>>::Value>>> + Send {
        async move {
            let mut per_parent = per_parent;
            if let Some(n) = self.per_parent {
                let n = usize::try_from(n).unwrap_or(usize::MAX);
                for targets in &mut per_parent {
                    targets.truncate(n);
                }
            }
            // The targets move into one slice for the nested loads and back out by count: a
            // clone of every loaded row (every `String` in it) would cost an allocation each.
            let counts: Vec<usize> = per_parent.iter().map(Vec::len).collect();
            let flat: Vec<R::Target> = per_parent.into_iter().flatten().collect();
            let values = self.nested.load(&flat, db).await?;
            let mut flat = flat.into_iter();
            let mut at = 0;
            let mut out = Vec::with_capacity(parents.len());
            for (parent, count) in parents.iter().zip(counts) {
                let mut items: Vec<Reached<R, N>> = Vec::with_capacity(count);
                for target in flat.by_ref().take(count) {
                    items.push(reached::<R, N>(target, parent, values[at].clone()));
                    at += 1;
                }
                out.push(<R::Card as Cardinality>::collect(
                    items,
                    <R::Target as Model>::NAME,
                )?);
            }
            Ok(out)
        }
    }

    /// A `through` whose first link declares `scope_with`: owners whose link scope renders
    /// equal share one statement of the link (Rails groups the preloader branches by the merged
    /// scope), then one statement reads the rest of the chain for every link row found.
    fn link_scoped_rows<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Vec<R::Target>>>> + Send {
        async move {
            if !self.pool.is_empty() {
                return Err(Error::Configuration(
                    "`available` does not combine with a relation scope that reads the owner"
                        .into(),
                ));
            }
            let mut hops = self.hops();
            apply_deleted(&mut hops, self.deleted);
            let plain = hops.len() >= 2
                && hops[0].extra.is_none()
                && hops[0].rest.is_empty()
                && hops[0].key.is_some()
                && hops[1].key.is_some();
            if !plain {
                return Err(Error::Configuration(
                    "a `through` over a link that reads the owner needs a plain first link".into(),
                ));
            }
            let mut stamps: Vec<SelectAst> = Vec::with_capacity(parents.len());
            for parent in parents {
                let Some(stamp) = R::link_owner_scope_ast(parent).and_then(owner_stamp) else {
                    return Err(Error::Configuration(
                        "the scope of a link may add only a filter and an order when its `through` is preloaded".into(),
                    ));
                };
                stamps.push(stamp);
            }
            let keys = bind_keys::<R>(parents);
            let target = TargetMeta::of::<R::Target>();
            let (links, next) =
                read_links(target, &hops, &stamps, &keys, &crate::exec::Erased::new(db)).await?;
            let rest = hops[1..].to_vec();
            let mut reached: FxHashMap<BindKey, Vec<R::Target>> = FxHashMap::default();
            for (key, row) in read_reached(
                target,
                &rest,
                self.filter.as_ref(),
                &self.order,
                &next,
                &crate::exec::Erased::new(db),
            )
            .await?
            {
                reached
                    .entry(bkey(&key))
                    .or_default()
                    .push(<R::Target as Model>::__found(&row, 0)?);
            }
            let mut out = Vec::with_capacity(parents.len());
            for parent in parents {
                let mut found: Vec<R::Target> = Vec::new();
                if let Some(key) = R::source_key(parent) {
                    for link in links.get(&bkey(&key.to_bind())).into_iter().flatten() {
                        found.extend(reached.get(&bkey(link)).cloned().unwrap_or_default());
                    }
                }
                if <R::Card as Cardinality>::SINGLE {
                    found.truncate(1);
                }
                out.push(found);
            }
            Ok(out)
        }
    }

    /// Ask for stage 0 and the follow-up that asks for each next stage once the one before is read.
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    fn plan_hops(&self, parents: &[R::Source], plan: &mut Plan, nested: bool) {
        let mut hops = self.hops();
        apply_deleted(&mut hops, self.deleted);
        let owners = distinct_binds::<R>(parents);
        if owners.is_empty() {
            return;
        }
        let pooled = self.pool_by_key(&hops[hops.len() - 1]);
        let pool_keys: FxHashSet<BindKey> = pooled.keys().cloned().collect();
        let skipped = self.middle_start(&owners);
        let (start, first_keys) = skipped.unwrap_or((0, owners));
        let stage = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(start));
        let ask = {
            let hops = hops.clone();
            let owners = first_keys;
            let stage = stage.clone();
            move |fetched: Option<&Fetched>, plan: &mut Plan| {
                use std::sync::atomic::Ordering;
                let k = stage.load(Ordering::SeqCst);
                if k >= hops.len() {
                    return;
                }
                let walked;
                let keys: &[Bind] = if k == start {
                    &owners
                } else {
                    let Some(fetched) = fetched else { return };
                    // A decode error ends the chain here; `hop_rows` walks the same rows and re-raises it.
                    walked = walk_stages(
                        TargetMeta::of::<R::Target>(),
                        std::any::TypeId::of::<R>(),
                        &hops,
                        &owners,
                        fetched,
                        start,
                        k,
                    )
                    .unwrap_or_default();
                    &walked.1
                };
                let mut kept = Vec::with_capacity(keys.len());
                kept.extend(
                    keys.iter()
                        .filter(|key| k + 1 < hops.len() || !pool_keys.contains(&bkey(key)))
                        .cloned(),
                );
                let keys = kept;
                if keys.is_empty() {
                    stage.store(hops.len(), Ordering::SeqCst);
                    return;
                }
                stage.store(k + 1, Ordering::SeqCst);
                let build_hops = hops.clone();
                plan.add_distinct(
                    stage_select(TargetMeta::of::<R::Target>(), &hops, k, None),
                    keys,
                    Box::new(move |chunk| {
                        stage_select(TargetMeta::of::<R::Target>(), &build_hops, k, Some(chunk))
                    }),
                );
            }
        };
        ask(None, plan);
        let asked = stage.clone();
        let last_stage = hops.len();
        plan.follow(Box::new(move |fetched, plan| ask(Some(fetched), plan)));
        // A link whose scope preloads (`-> { includes(:tagging) }`) plans those loads once its
        // stage has been read.
        for (at, hop) in hops.iter().enumerate() {
            let Some(loads) = hop.scope.loads.clone() else {
                continue;
            };
            let shape = stage_select(TargetMeta::of::<R::Target>(), &hops, at, None);
            let asked = stage.clone();
            let done = std::sync::atomic::AtomicBool::new(false);
            plan.follow(Box::new(move |fetched, plan| {
                use std::sync::atomic::Ordering;
                if done.load(Ordering::SeqCst)
                    || asked.load(Ordering::SeqCst) <= at
                    || !fetched.has(&shape)
                {
                    return;
                }
                done.store(true, Ordering::SeqCst);
                let rows: Vec<&crate::driver::Row> = fetched.rows(&shape).collect();
                (loads.plan)(&rows, plan);
            }));
        }
        if nested {
            // The relations nested under this one are asked for once the last stage is in
            // (Rails' `Preloader` takes the levels below a through together).
            self.nested.anticipate(plan);
            let this = self.clone();
            let owners = parents.to_vec();
            let armed = std::sync::atomic::AtomicBool::new(false);
            let done = std::sync::atomic::AtomicBool::new(false);
            plan.follow(Box::new(move |fetched, plan| {
                use std::sync::atomic::Ordering;
                if done.load(Ordering::SeqCst) || asked.load(Ordering::SeqCst) < last_stage {
                    return;
                }
                // The call that finds every stage asked is the round that fetched the last one
                // only on the call after it.
                if !armed.swap(true, Ordering::SeqCst) {
                    return;
                }
                done.store(true, Ordering::SeqCst);
                if let Ok(rows) = this.hop_targets(&owners, fetched) {
                    let targets: Vec<R::Target> =
                        rows.into_iter().map(|(target, _)| target).collect();
                    this.nested.plan(&targets, plan);
                }
            }));
        }
    }

    /// The target rows of `parents` the hop-by-hop read found, as `load_with` keeps them.
    fn hop_targets(&self, parents: &[R::Source], fetched: &Fetched) -> Result<OwnedTargets<R>> {
        let (pooled, _) = self.split_pool(parents);
        let mut rows = self.hop_rows(parents, fetched)?;
        let pooled = pooled.into_iter().map(|(key, target)| (target, Some(key)));
        rows.splice(..0, pooled);
        if <R::Card as Cardinality>::SINGLE {
            first_per_owner(&mut rows);
        }
        Ok(rows)
    }

    /// The targets of each owner, read stage by stage from `fetched` (the pool covers the keys of
    /// the last link it holds a row for).
    fn hop_rows(&self, parents: &[R::Source], fetched: &Fetched) -> Result<OwnedTargets<R>> {
        let mut hops = self.hops();
        apply_deleted(&mut hops, self.deleted);
        let keyed = parents
            .iter()
            .filter_map(R::source_key)
            .map(|key| (key.to_bind(), key));
        let owner_keys = distinct_by(keyed, |(bind, _)| bkey(bind));
        let owners: Vec<Bind> = owner_keys.iter().map(|(bind, _)| bind.clone()).collect();
        let skipped = self.middle_start(&owners);
        let (pool_keys, pooled): (Vec<BindKey>, Vec<R::Target>) =
            self.pool_by_key(&hops[hops.len() - 1]).into_iter().unzip();
        let (read, reached) = walk_hops(
            TargetMeta::of::<R::Target>(),
            std::any::TypeId::of::<R>(),
            &hops,
            &owners,
            skipped.as_ref(),
            self.middle.as_ref().map_or(&[], |(_, pairs)| pairs),
            &pool_keys,
            fetched,
        )?;
        let mut targets: Vec<R::Target> = Vec::with_capacity(read.len() + pooled.len());
        for row in read {
            targets.push(<R::Target as Model>::__found(row, 0)?);
        }
        targets.extend(pooled);
        let mut rows = Vec::with_capacity(reached.len());
        for (owner, target) in reached {
            rows.push((targets[target].clone(), Some(owner_keys[owner].1.clone())));
        }
        Ok(rows)
    }

    /// Whether the pool may stand in for the statement: one plain link, no scope, no filter.
    fn pool_applies(&self) -> bool {
        if self.pool.is_empty() || self.filter.is_some() || !self.order.is_empty() {
            return false;
        }
        let hops = self.hops();
        let [hop] = hops.as_slice() else {
            return false;
        };
        self.pool_applies_to(hop)
    }

    /// The pool rows that stand in for a parent's target, by key (the last row of a key
    /// wins), and the distinct keys of `parents` they do not cover.
    /// Relations nested under this include can join the batch's plan: a plain statement of
    /// its own (no hops, join, owner-dependent scope or `disable_joins`).
    const fn nests_planned(&self) -> bool {
        // A hop-by-hop through nests too: the level below asks once the last stage is in.
        !self.joined && !R::DISABLE_JOINS && !R::OWNER_SCOPED && !R::LINK_OWNER_SCOPED
    }

    /// The rows this include reads from a batch's `fetched`: pooled rows, then the rows of its
    /// own keys, one per owner for a single-row relation.
    fn planned_rows(&self, parents: &[R::Source], fetched: &Fetched) -> Result<OwnedTargets<R>> {
        let (pooled, unique) = self.split_pool(parents);
        let width = owner_slot(TargetMeta::of::<R::Target>(), &self.hops());
        let mut rows = pooled_rows::<R>(pooled);
        self.push_wanted(&mut rows, fetched, &unique, width)?;
        if <R::Card as Cardinality>::SINGLE {
            first_per_owner(&mut rows);
        }
        Ok(rows)
    }

    /// Pushes the rows of `fetched` that belong to one of the `unique` owner keys.
    fn push_wanted(
        &self,
        rows: &mut OwnedTargets<R>,
        fetched: &Fetched,
        unique: &[R::Key],
        width: usize,
    ) -> Result<()> {
        let wanted: Places<'_, R::Key> = unique.iter().zip(0..).collect();
        for row in fetched.rows(&self.shape()) {
            let owner = <R::Key as SqlType>::decode(row, width)?;
            if owner.as_ref().is_some_and(|key| wanted.contains_key(key)) {
                rows.push((<R::Target as Model>::__found(row, 0)?, owner));
            }
        }
        Ok(())
    }

    fn split_pool(&self, parents: &[R::Source]) -> Pooled<R> {
        let mut keys: Vec<R::Key> = Vec::with_capacity(parents.len());
        keys.extend(parents.iter().filter_map(R::source_key));
        let mut seen = Places::with_capacity_and_hasher(keys.len(), <_>::default());
        let mut unique: Vec<R::Key> = Vec::with_capacity(keys.len());
        for (at, key) in keys.iter().enumerate() {
            if seen.insert(key, at).is_none() {
                unique.push(key.clone());
            }
        }
        let mut pooled: FxHashMap<R::Key, R::Target> = FxHashMap::default();
        if self.pool_applies() {
            // A pool row's key is read from every column of the link (`to_cols`), in key order,
            // and matched as one bind (a row for a composite link).
            if let Some(slots) = link_slots(&self.hops(), <R::Target as Model>::COLUMNS) {
                for row in &self.pool {
                    let key = bind_at(&row.__binds(), &slots)
                        .and_then(|bind| <R::Key as SqlType>::from_bind(&bind));
                    if let Some(key) = key
                        && seen.contains_key(&key)
                    {
                        pooled.insert(key, row.clone());
                    }
                }
            }
        }
        unique.retain(|key| !pooled.contains_key(key));
        (pooled, unique)
    }

    /// One copy of the body per relation, whatever the executor: `db` is erased here.
    fn load_with<E: Executor>(
        &self,
        parents: &[R::Source],
        fetched: Option<&Fetched>,
        db: &E,
    ) -> impl Future<Output = Result<Vec<<Self as Load<R::Source>>::Value>>> + Send {
        async move {
            let db = crate::exec::Erased::new(db);
            self.load_erased(parents, fetched, &db).await
        }
    }

    /// The targets of a relation whose scope reads the owner.
    #[allow(clippy::expect_used, reason = "`scopes` entry was `Some` above")]
    fn load_owner_scoped<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<<Self as Load<R::Source>>::Value>>> + Send {
        async move {
            // An owner-dependent scope reads one statement per owner and keeps each owner's
            // rows apart (Rails `Preloader::Branch`: a scope that takes the owner gets a
            // preloader per record), also for a `belongs_to`, where owners may share a key.
            if !self.pool.is_empty() {
                return Err(Error::Configuration(
                    "`available` does not combine with a relation scope that reads the owner"
                        .into(),
                ));
            }
            // Owners whose scope renders equal share one statement (Rails groups the preloader
            // branches by the merged scope relation): `... LIKE '%david%' AND author_id IN (1, 4)`.
            let scopes: Vec<Option<SelectAst>> = parents
                .iter()
                .map(|parent| owner_stamp(crate::query::owner_scope_ast::<R>(parent)))
                .collect();
            let keys = bind_keys::<R>(parents);
            let shared = share_groups(&scopes, &keys);
            let mut read: Vec<(Vec<usize>, OwnedTargets<R>)> = Vec::new();
            let width = owner_slot(TargetMeta::of::<R::Target>(), &self.hops());
            for (at, binds) in &shared {
                // reason: `shared` holds only owners whose `scopes` entry was `Some` above.
                let stamp = scopes[*at].as_ref().expect("grouped owners carry a scope");
                let members: Vec<usize> = (0..parents.len())
                    .filter(|i| scopes[*i].as_ref() == Some(stamp))
                    .collect();
                let read_rows = self.read_chunks(binds, Some(stamp), db).await?;
                let mut rows = Vec::with_capacity(read_rows.len());
                for row in &read_rows {
                    rows.push((
                        <R::Target as Model>::__found(row, 0)?,
                        <R::Key as SqlType>::decode(row, width)?,
                    ));
                }
                read.push((members, rows));
            }
            let mut per_parent: Vec<Vec<R::Target>> = Vec::with_capacity(parents.len());
            for (at, parent) in parents.iter().enumerate() {
                if let Some((_, rows)) = read.iter().find(|(members, _)| members.contains(&at)) {
                    let key = R::source_key(parent);
                    let mut found: Vec<R::Target> = rows
                        .iter()
                        .filter(|(_, owner)| owner.is_some() && *owner == key)
                        .map(|(target, _)| target.clone())
                        .collect();
                    if <R::Card as Cardinality>::SINGLE {
                        found.truncate(1);
                    }
                    per_parent.push(found);
                    continue;
                }
                let mut found = match R::source_key(parent) {
                    Some(key) => {
                        crate::query::owner_scope_rows::<R, E>(
                            parent,
                            &key,
                            self.filter.as_ref(),
                            &self.order,
                            db,
                        )
                        .await?
                    }
                    None => Vec::new(),
                };
                if <R::Card as Cardinality>::SINGLE {
                    found.truncate(1);
                }
                per_parent.push(found);
            }
            self.finish_per_parent(parents, per_parent, db).await
        }
    }

    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    fn load_erased<E: Executor>(
        &self,
        parents: &[R::Source],
        fetched: Option<&Fetched>,
        db: &E,
    ) -> impl Future<Output = Result<Vec<<Self as Load<R::Source>>::Value>>> + Send {
        async move {
            db.__report(&uses_of_type::<R>(crate::ast::UseContext::Preload))?;
            if R::LINK_OWNER_SCOPED && !R::DISABLE_JOINS && !self.joined {
                return crate::facts::rare(async move {
                    let per_parent = self.link_scoped_rows(parents, db).await?;
                    self.finish_per_parent(parents, per_parent, db).await
                })
                .await;
            }
            if R::OWNER_SCOPED && !R::DISABLE_JOINS {
                return crate::facts::rare(self.load_owner_scoped(parents, db)).await;
            }
            let planned = fetched;
            let keys: Vec<Option<R::Key>> = parents.iter().map(R::source_key).collect();
            let (pooled, unique) = self.split_pool(parents);
            let width = owner_slot(TargetMeta::of::<R::Target>(), &self.hops());
            let mut rows = pooled_rows::<R>(pooled);
            // A through chain of plain links goes hop by hop (Rails' preloader reads the middle rows,
            // then the targets: `Post.includes(:tags)` is posts, taggings, tags), so a `has_one`
            // link hands one row per owner on and the statement count is Rails'.
            let own = if const { many_links::<R>() } && fetched.is_none() && self.hop_mode() {
                let mut plan = Plan::default();
                self.plan_hops(parents, &mut plan, false);
                Some(plan.run(db).await?)
            } else {
                None
            };
            let fetched = fetched.or(own.as_ref());
            if R::DISABLE_JOINS {
                // `disable_joins`: one statement per link over every owner's key.
                let binds: Vec<Bind> = unique.iter().map(SqlType::to_bind).collect();
                rows.extend(
                    crate::facts::rare(crate::query::disabled::preload_rows::<R, E>(
                        &binds,
                        self.filter.as_ref(),
                        &self.order,
                        self.deleted,
                        db,
                    ))
                    .await?,
                );
            } else if const { many_links::<R>() }
                && let (Some(fetched), true) = (fetched, self.hop_mode())
            {
                let mut hop = self.hop_rows(parents, fetched)?;
                hop.splice(..0, rows);
                rows = hop;
            } else if let Some(fetched) = fetched {
                // A batch read the union of its members' keys in one statement: keep the rows
                // of this include's own keys.
                self.push_wanted(&mut rows, fetched, &unique, width)?;
            } else {
                // One statement per `BIND_CHUNK` keys: a statement binds at most 32766 values on
                // SQLite and 65535 on PostgreSQL. A parent's rows all come from its key's chunk.
                let binds: Vec<Bind> = unique.iter().map(SqlType::to_bind).collect();
                let read = self.read_chunks(&binds, None, db).await?;
                // One growth to the size the statements returned, not a doubling per fill.
                rows.reserve(read.len());
                for row in &read {
                    rows.push((
                        <R::Target as Model>::__found(row, 0)?,
                        <R::Key as SqlType>::decode(row, width)?,
                    ));
                }
            }
            // A relation that reaches one row from an owner (`has_one`, `belongs_to`) keeps the
            // first row read for each owner, so the nested loads read that row's relations
            // only (Rails instantiates no record the `has_one` did not pick).
            if <R::Card as Cardinality>::SINGLE {
                first_per_owner(&mut rows);
            }
            let (targets, owners): (Vec<R::Target>, Vec<Option<R::Key>>) = rows.into_iter().unzip();
            let values = match planned {
                Some(fetched) if self.nests_planned() => {
                    self.nested.load_planned(&targets, fetched, db).await?
                }
                _ => self.nested.load(&targets, db).await?,
            };
            // The rows of a key are kept at the last parent that holds it, which takes them by move;
            // only a key two parents share is cloned (every cloned row costs an allocation per
            // `String` in it).
            let mut last = Places::with_capacity_and_hasher(keys.len(), <_>::default());
            for (at, key) in keys.iter().enumerate() {
                if let Some(key) = key {
                    last.insert(key, at);
                }
            }
            let mut groups: Vec<Grouped<R, N>> = Vec::new();
            groups.resize_with(keys.len(), Vec::new);
            // Each owner's rows start at the average size, so a group is not grown 4, 8, 16, ...
            let average = (targets.len() / keys.len().max(1)).max(1);
            for ((target, value), owner) in targets.into_iter().zip(values).zip(owners) {
                if let Some(&at) = owner.as_ref().and_then(|key| last.get(key)) {
                    let group = &mut groups[at];
                    if group.capacity() == 0 {
                        group.reserve_exact(average);
                    }
                    group.push((target, value));
                }
            }
            let mut out = Vec::with_capacity(keys.len());
            for (at, (parent, key)) in parents.iter().zip(&keys).enumerate() {
                // Each parent's rows carry a copy of that parent in the inverse slot
                // (`inverse_of`), so reading it back needs no statement.
                let items: Vec<Reached<R, N>> = match key {
                    Some(key) if last[key] == at => std::mem::take(&mut groups[at])
                        .into_iter()
                        .map(|(target, nested)| reached::<R, N>(target, parent, nested))
                        .collect(),
                    Some(key) => groups[last[key]]
                        .iter()
                        .map(|(target, nested)| reached_ref::<R, N>(target, parent, nested.clone()))
                        .collect(),
                    None => Vec::new(),
                };
                out.push(<R::Card as Cardinality>::collect(
                    items,
                    <R::Target as Model>::NAME,
                )?);
            }
            Ok(out)
        }
    }

    fn load_rows_of<E: Executor>(
        &self,
        parents: &[R::Source],
        groups: &[Vec<usize>],
        rows: &[crate::driver::Row],
        offset: usize,
        db: &E,
    ) -> impl Future<Output = Result<Vec<<Self as Load<R::Source>>::Value>>> + Send {
        async move {
            if !self.joined {
                return self.load(parents, db).await;
            }
            let width = <R::Target as Model>::COLUMNS.len();
            let joined = !self.nested.eager_columns().is_empty();
            let present = joined_keys::<R>();
            let mut flat: Vec<R::Target> = Vec::new();
            // The statement's rows each target (and its own nested joined levels) came from;
            // only a nested joined level reads them.
            let mut target_rows: Vec<Vec<usize>> = Vec::new();
            let mut spans = Vec::with_capacity(groups.len());
            // The keys whose callbacks ran: two parents may reach one target, which Rails
            // builds once. Only a model with callbacks reads it.
            let mut found: FxHashSet<BindKey> = FxHashSet::default();
            for group in groups {
                let start = flat.len();
                let mut seen: Vec<(crate::types::Bind, usize)> = Vec::new();
                for &index in group {
                    let row = &rows[index];
                    // A `LEFT JOIN` that matched no row leaves the target's key columns NULL (Rails reads
                    // presence the same way, from the key, with no marker column of its own).
                    if !joined_present(row, offset, &present)? {
                        continue;
                    }
                    let target = <R::Target as Model>::__from_row(row, offset)?;
                    let mut known = false;
                    if let Some(key) = target.__key_bind().map(|(_, bind)| bind) {
                        if let Some((_, at)) = seen.iter().find(|(known, _)| *known == key) {
                            if joined {
                                target_rows[*at].push(index);
                            }
                            continue;
                        }
                        known = <R::Target as Model>::HOOKED && !found.insert(bkey(&key));
                        seen.push((key, flat.len()));
                    }
                    if !known {
                        target.__run_found();
                    }
                    if joined {
                        target_rows.push(vec![index]);
                    }
                    flat.push(target);
                }
                spans.push(flat.len() - start);
            }
            let values = if joined {
                self.nested
                    .load_rows(&flat, &target_rows, rows, offset + width, db)
                    .await?
            } else {
                self.nested.load(&flat, db).await?
            };
            let mut out = Vec::with_capacity(parents.len());
            let mut reached = flat.into_iter().zip(values);
            for (parent, span) in parents.iter().zip(spans) {
                let items: Vec<Reached<R, N>> = reached
                    .by_ref()
                    .take(span)
                    .map(|(target, value)| {
                        <R::Inv as Inverse<R>>::found(&target, parent);
                        <<R::Inv as Inverse<R>>::Set<N> as LoadSet<R::Target>>::wrap(
                            target,
                            <R::Inv as Inverse<R>>::values::<N>(parent, value),
                        )
                    })
                    .collect();
                out.push(<R::Card as Cardinality>::collect(
                    items,
                    <R::Target as Model>::NAME,
                )?);
            }
            Ok(out)
        }
    }
}

/// Whether a joined row of `eager_load` matched a target: the target's key columns (or, with no key, the column the
/// last link joins on) are non-NULL in the row, whose target columns start at `offset`.
fn joined_present(row: &crate::driver::Row, offset: usize, keys: &[usize]) -> Result<bool> {
    for at in keys {
        if row.is_null(offset + at)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The target columns [`joined_present`] reads: its key, or with no key the column the last link joins on.
fn joined_keys<R: Relation>() -> Vec<usize> {
    let columns = <R::Target as Model>::COLUMNS;
    let mut keys: Vec<usize> = (0..columns.len())
        .filter(|&i| columns[i].primary_key)
        .collect();
    if keys.is_empty() {
        let joined = R::hops().last().map_or("id", |hop| hop.to_col);
        keys.extend(columns.iter().position(|c| c.name == joined));
    }
    keys
}

/// A list of relations as a type: `()`, `(a,)`, `(a, b)`, … in the order of the
/// `includes` calls. It names the row type those calls give (see [`With`]).
#[doc(hidden)]
pub trait LoadList<M: Model> {
    /// The load set the `includes` calls build.
    type Set: LoadSet<M>;
}

impl<M: Model> LoadList<M> for () {
    type Set = ();
}

impl<M: Model, A: Preload<M>> LoadList<M> for (A,) {
    type Set = (A::Spec, ());
}

impl<M: Model, A: Preload<M>, B: Preload<M>> LoadList<M> for (A, B) {
    type Set = (B::Spec, (A::Spec, ()));
}

impl<M: Model, A: Preload<M>, B: Preload<M>, C: Preload<M>> LoadList<M> for (A, B, C) {
    type Set = (C::Spec, (B::Spec, (A::Spec, ())));
}

impl<M, A, B, C, D> LoadList<M> for (A, B, C, D)
where
    M: Model,
    A: Preload<M>,
    B: Preload<M>,
    C: Preload<M>,
    D: Preload<M>,
{
    type Set = (D::Spec, (C::Spec, (B::Spec, (A::Spec, ()))));
}

/// The row type of `M::query().with(a).with(b)`: `With<M, (a, b)>`. `#[model]` also
/// generates the shorter `post::With<(post::author, post::comments)>`.
pub type With<M, R> = <<R as LoadList<M>>::Set as LoadSet<M>>::Output;

/// A relation loaded with relations of its own, in the flat form [`With`] takes:
/// `post::With<(post::author, Nested<post::comments, (comment::author,)>)>`.
pub type Nested<R, L> = Include<R, <L as LoadList<<R as Relation>::Target>>::Set>;

/// Something accepted by `includes`: a relation constant or a prepared [`Include`].
#[doc(hidden)]
pub trait Preload<M: Model> {
    /// The loader it turns into.
    type Spec: Load<M>;
    #[doc(hidden)]
    fn into_load(self) -> Self::Spec;
}

/// In the type of a row: `post::With<(WithCount<post::comments>,)>`.
impl<R: Relation, A: CountName> Preload<R::Source> for WithCount<R, A>
where
    Self: Load<R::Source>,
{
    type Spec = Self;
    fn into_load(self) -> Self {
        self
    }
}

impl<R: Relation> Preload<R::Source> for R {
    type Spec = Include<R, ()>;
    fn into_load(self) -> Include<R, ()> {
        Include::new()
    }
}

impl<R, N> Preload<R::Source> for Include<R, N>
where
    R: Relation,
    N: LoadSet<R::Target>,
{
    type Spec = Self;
    fn into_load(self) -> Self {
        self
    }
}

/// Methods on a relation constant.
#[loco_orm_macros::terminals]
pub trait RelationOps: Relation {
    /// Load the relation together with a relation of its target.
    fn includes<P: Preload<Self::Target>>(self, preload: P) -> Include<Self, (P::Spec, ())> {
        Include::<Self, ()>::new().includes(preload)
    }

    /// Also join a relation of the target into the same `eager_load` statement
    /// (`Shop::items.eager_load(Item::tags)`).
    fn eager_load<E>(self, spec: E) -> Include<Self, (JoinedNested<E::Include>, ())>
    where
        E: EagerSpec,
        E::Rel: Relation<Source = Self::Target>,
    {
        Include::<Self, ()>::new().eager_load(spec)
    }

    /// Load only the target rows matching a condition.
    fn filter<C, I>(self, condition: C) -> Include<Self, ()>
    where
        C: IntoCond<Self::Target, I>,
    {
        Include::<Self, ()>::new().filter(condition)
    }

    /// At most `n` target rows for each parent: the first `n`
    /// in the include's `order`, in one statement.
    fn limit_per_parent(self, n: u64) -> Include<Self, ()> {
        Include::<Self, ()>::new().limit_per_parent(n)
    }

    /// Also count a `has_many` of the target rows (nested `with_count`).
    fn with_count<A, I>(self, relation: A) -> Include<Self, (WithCount<A::Rel>, ())>
    where
        A: CountArg<Self::Target, I>,
    {
        Include::<Self, ()>::new().with_count(relation)
    }

    /// The number of related rows of each of `parents`, in one grouped statement per chunk of
    /// parents and aligned to `parents` (`counts[i]` is `parents[i]`'s count; a parent with none, or
    /// without a key, counts `0`). `Post::count_for(Post::comments, &posts)` is the same call
    /// from the model.
    fn count_for<E: Executor>(
        self,
        parents: &[Self::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<i64>>> + Send
    where
        Self: Relation<Card = Many>,
    {
        let count = WithCount::<Self>::new();
        async move { count.load(parents, db).await }
    }

    /// [`count_for`](RelationOps::count_for) keyed by the parents' key instead of aligned to the
    /// list: `counts[&post.id]`. A composite key is a tuple. A parent without a key has
    /// no entry; one with no related rows has `0`.
    fn count_for_keyed<E: Executor>(
        self,
        parents: &[Self::Source],
        db: &E,
    ) -> impl Future<Output = Result<std::collections::HashMap<Self::Key, i64>>> + Send
    where
        Self: Relation<Card = Many>,
    {
        let count = WithCount::<Self>::new();
        async move { count.load_keyed(parents, db).await }
    }

    /// Load the rows strict: their own lazy `related(..)` reads fail.
    fn strict_loading(self) -> Include<Self, (StrictMark, ())> {
        Include::<Self, ()>::new().strict_loading()
    }

    /// Order the loaded rows of each parent.
    fn order<O, I>(self, order: O) -> Include<Self, ()>
    where
        O: IntoOrder<Self::Target, I>,
    {
        Include::<Self, ()>::new().order(order)
    }

    /// Load the soft-deleted target rows too.
    fn with_deleted(self) -> Include<Self, ()>
    where
        Self::Target: crate::model::SoftDelete,
    {
        Include::<Self, ()>::new().with_deleted()
    }

    /// Target rows already in hand, used instead of read ([`Include::available`]).
    fn available<P>(self, pool: P) -> Include<Self, ()>
    where
        Self::Card: SingleCard,
        P: IntoIterator<Item = Self::Target>,
    {
        Include::<Self, ()>::new().available(pool)
    }

    /// A loaded middle record of a `through` chain, for `owner` (`Include::via_loaded`).
    fn via_loaded<T: Model>(self, owner: &Self::Source, middle: &T) -> Include<Self, ()> {
        Include::<Self, ()>::new().via_loaded(owner, middle)
    }

    /// Load the target rows without the target's default scope (`Include::unscoped`).
    fn unscoped(self) -> Include<Self, ()> {
        Include::<Self, ()>::new().unscoped()
    }

    /// Load only the soft-deleted target rows.
    fn only_deleted(self) -> Include<Self, ()>
    where
        Self::Target: crate::model::SoftDelete,
    {
        Include::<Self, ()>::new().only_deleted()
    }

    /// Source rows that have at least one related row (Rails `where.associated`). In `filter` this
    /// is an `INNER JOIN` of the relation, so a row with several related rows comes back once per
    /// match (add `distinct` to collapse them); anywhere else it is an `EXISTS` subquery.
    fn exists(self) -> Cond<Self::Source> {
        let node = Node::Exists {
            query: Box::new(subquery::<Self>(None)),
            negated: false,
        };
        match association_lift::<Self>(false) {
            Some(lift) => Cond::lifting(node, lift),
            None => Cond::from_node(node),
        }
    }

    /// Source rows that have at least one related row matching a condition.
    fn any<C, I>(self, condition: C) -> Cond<Self::Source>
    where
        C: IntoCond<Self::Target, I>,
    {
        Cond::from_node(Node::Exists {
            query: Box::new(subquery::<Self>(Some(condition.into_cond_node()))),
            negated: false,
        })
    }

    /// The number of related rows, as a value the source's own row computes: the correlated
    /// `(SELECT COUNT(*) FROM <target> WHERE <link to the source row>)`. Rails'
    /// `reset_counters` recount, read instead of written; compare it with a counter column
    /// (`User::followers_count.ne(cast::<i64, _>(..))`) to find the drifted rows.
    fn related_count(self) -> crate::expr::Expr<Self::Source, i64, crate::types::NotNull> {
        self.related_count_where_node(None)
    }

    /// [`related_count`](RelationOps::related_count) over the related rows matching a condition.
    fn related_count_where<C, I>(
        self,
        condition: C,
    ) -> crate::expr::Expr<Self::Source, i64, crate::types::NotNull>
    where
        C: IntoCond<Self::Target, I>,
    {
        self.related_count_where_node(Some(condition.into_cond_node()))
    }

    #[doc(hidden)]
    fn related_count_where_node(
        self,
        filter: Option<Node>,
    ) -> crate::expr::Expr<Self::Source, i64, crate::types::NotNull> {
        let mut ast = subquery::<Self>(filter);
        ast.columns = vec![Node::CountStar];
        crate::expr::Expr::from_node(Node::Scalar(Box::new(ast)))
    }

    /// Source rows whose link points at `target` (Rails `where(author: record)`): the source's
    /// link column equals the target's `primary_key` column. A relation of one link only; a
    /// `through` chain is `Error::Unsupported`.
    fn is(self, target: &Self::Target) -> Result<Cond<Self::Source>> {
        let hop = one_link::<Self>("is")?;
        let mut sets = Vec::new();
        for (to, from) in hop.to_cols().into_iter().zip(hop.source_cols()) {
            let value = crate::model::bind_of(target, to).ok_or_else(|| {
                Error::Configuration(format!(
                    "`{}::is`: the target has no column `{to}`",
                    Self::NAME
                ))
            })?;
            sets.push((from, value));
        }
        Ok(Cond::from_node(eq_sets(hop.from_table, sets)))
    }

    /// Source rows whose link points at one of `targets` (Rails `where(author: [a, b])`): `IN (..)` over the link column,
    /// one equality for a single target, and for a composite key the targets' conditions joined with `OR`. No targets
    /// match nothing.
    ///
    /// # Errors
    /// As [`is`](Self::is).
    fn is_any<'t>(
        self,
        targets: impl IntoIterator<Item = &'t Self::Target>,
    ) -> Result<Cond<Self::Source>>
    where
        Self::Target: 't,
    {
        let hop = one_link::<Self>("is_any")?;
        let mut each = targets
            .into_iter()
            .map(|target| self.is(target).map(Cond::node))
            .collect::<Result<Vec<Node>>>()?;
        if each.len() == 1 {
            return Ok(Cond::from_node(each.remove(0)));
        }
        // One column and a key in every target is an `IN`; a target without a key is the link `IS NULL`.
        let one_column = hop.source_cols().len() == 1;
        if one_column && !each.is_empty() && each.iter().all(|n| matches!(n, Node::Binary(..))) {
            let keys = each
                .into_iter()
                .filter_map(|node| match node {
                    Node::Binary(_, _, key) => Some(*key),
                    _ => None,
                })
                .collect();
            let link = hop.source_node(hop.from_table);
            return Ok(Cond::from_node(Node::within(link, keys, false)));
        }
        Ok(Cond::from_node(if each.is_empty() {
            Node::Const(false)
        } else {
            balanced_or(each)
        }))
    }

    /// Source rows whose link points at no target (Rails `where(author: nil)`): the link column `IS NULL`, and every column of
    /// a composite key. No join is written; [`missing`](Self::missing) also finds a link to a row that is gone.
    ///
    /// # Errors
    /// `Error::Configuration` for a `through` chain.
    fn is_null(self) -> Result<Cond<Self::Source>> {
        let hop = one_link::<Self>("is_null")?;
        Ok(Cond::from_node(
            hop.source_cols()
                .into_iter()
                .map(|from| Node::IsNull(Box::new(Node::column(hop.from_table, from))))
                .reduce(Node::and)
                .unwrap_or(Node::Const(true)),
        ))
    }

    /// Source rows whose link points at a row of `query` (Rails `where(author: Author.where(..))`, and from the other side
    /// `where(essays: Essay.where(..))`): the link column `IN` a select of the column it is compared with. A query with a
    /// select list of its own (`.select(Author::name)`) is taken with it.
    ///
    /// # Errors
    /// `Error::Configuration` for a `through` chain.
    fn in_query<Q: TargetRows<Self::Target>>(self, query: Q) -> Result<Cond<Self::Source>> {
        let hop = one_link::<Self>("in_query")?;
        let mut rows = query.key_select(&hop.to_cols());
        // An `as =` relation: the rows of this owner's type only.
        if let Some((table, column, stored)) = hop.extra.filter(|(table, ..)| *table == rows.table)
        {
            let kind = Node::Bind(Bind::Text(stored.to_owned()));
            rows.and_filter(Node::column(table, column).binary(BinOp::Eq, kind));
        }
        Ok(Cond::from_node(crate::query::compose::in_query_node(
            hop.source_node(hop.from_table),
            rows,
            false,
        )))
    }

    /// Source rows that have no related row. As Rails'
    /// `where.missing`, a `LEFT OUTER JOIN` along the whole chain with the last table's
    /// key `IS NULL`: a row is reported when any link on some path dead-ends, so an owner with
    /// one empty middle row is missing even if its other middle rows lead somewhere.
    /// A query's `filter` writes exactly that join, so the rows repeat as Rails' do; inside
    /// an `or` or a `not`, where Rails has no equivalent, it is the nested `EXISTS`, once per row.
    fn missing(self) -> Cond<Self::Source> {
        let node = missing_node(&Self::hops(), <Self::Target as Model>::TABLE);
        match association_lift::<Self>(true) {
            Some(lift) => Cond::lifting(node, lift),
            None => Cond::from_node(node),
        }
    }
}

impl<R: Relation> RelationOps for R {}

/// The only link of `R`, for the conditions that read the source's own columns.
fn one_link<R: Relation>(method: &str) -> Result<Hop> {
    let mut hops = R::hops();
    if hops.len() == 1 {
        return Ok(hops.remove(0));
    }
    Err(Error::Configuration(format!(
        "`{}::{method}` needs a relation of one link; `through` chains have more",
        R::NAME
    )))
}

/// The rows [`RelationOps::in_query`] looks a link up in: a query of `N`, or a select from one.
#[doc(hidden)]
pub trait TargetRows<N> {
    #[doc(hidden)]
    fn key_select(self, key: &[&'static str]) -> SelectAst;
}

impl<N: Model, S, L: LoadSet<N>> TargetRows<N> for Query<N, S, L> {
    fn key_select(self, key: &[&'static str]) -> SelectAst {
        let mut ast = self.resolved().into_ast();
        if !ast.narrowed {
            ast.columns = key.iter().map(|c| Node::column(N::TABLE, c)).collect();
        }
        ast
    }
}

impl<N, S, T> TargetRows<N> for crate::query::Select<S, T> {
    fn key_select(self, _key: &[&'static str]) -> SelectAst {
        self.into_select_ast()
    }
}

/// `missing` over `hops`: `NOT EXISTS` of the first link, or a first-link row for which the rest
/// is missing in turn (the `LEFT JOIN` chain keeps a row whose path stops at any link).
fn missing_node(hops: &[Hop], target: &'static str) -> Node {
    let first_only = subquery_hops(&hops[..hops.len().min(1)], target, None);
    let none = Node::Exists {
        query: Box::new(first_only),
        negated: true,
    };
    if hops.len() < 2 {
        return none;
    }
    // The rest, correlated with the first link's row (its table is the rest's outer row).
    let rest = missing_node(&hops[1..], target);
    let inner = subquery_hops(&hops[..1], target, Some(rest));
    let some_dead_end = Node::Exists {
        query: Box::new(inner),
        negated: false,
    };
    none.joined(BinOp::Or, some_dead_end)
}

/// `where.associated` / `where.missing` as a join of `R`'s chain and a test of its last link's column
/// (`INNER JOIN` and `IS NOT NULL`, or `LEFT OUTER JOIN` and `IS NULL`); `None` for a relation whose chain
/// the join machinery does not take.
fn association_lift<R: Relation>(missing: bool) -> Option<crate::expr::Lift> {
    let hops = R::hops();
    let last = hops.last()?;
    let column = last.to_cols().into_iter().next()?;
    #[allow(clippy::items_after_statements, reason = "helper by its single use")]
    fn push<R: Relation>(ast: &mut SelectAst, left: bool) -> &'static str {
        ast.joins_collection |= !<R::Card as Cardinality>::SINGLE;
        push_forward_joins::<R>(ast, left, true, None, None, None)
    }
    Some(crate::expr::Lift {
        push: push::<R>,
        column,
        missing,
    })
}

fn subquery<R: Relation>(filter: Option<Node>) -> SelectAst {
    subquery_hops(&R::hops(), <R::Target as Model>::TABLE, filter)
}

fn subquery_hops(hops: &[Hop], target: &'static str, filter: Option<Node>) -> SelectAst {
    // A chain that ends in the outer row's own table is refused by `chain_select_in`.
    let (mut ast, first) = chain_select_in(
        hops,
        target,
        Vec::new(),
        hops.first().map(|hop| hop.from_table),
    );
    let source = hops.first().map(|hop| hop.source_node(hop.from_table));
    if let Some(source) = source {
        ast.and_filter(eq_nodes(first, source));
    }
    if let Some(filter) = filter {
        // The target of a self-referential chain is read under an alias (`chain_select_in`):
        // a condition written against its table names the alias, not the outer row.
        let filter = match ast.from_table {
            Some(table) if table != ast.table => {
                if let Some(filter) = filter.retable(table, ast.table) {
                    filter
                } else {
                    ast.pending = Some(ALIASED_SCOPE);
                    filter
                }
            }
            _ => filter,
        };
        ast.and_filter(filter);
    }
    ast
}

/// A relation whose every link reaches at most one row.
#[doc(hidden)]
pub trait SingleCard: Cardinality {}
impl SingleCard for One {}
impl SingleCard for OptionalOne {}

/// The links of a relation value (for the macro, which has the value and not the type).
#[doc(hidden)]
pub fn hops_of<R: Relation>(_relation: R) -> Vec<Hop> {
    R::hops()
}

/// The link of `#[has_many(.., as = field)]` on `S`: the target's `<field>_id` holds `S`'s
/// key, and its `<field>_type` holds `S`'s stored name.
#[doc(hidden)]
pub fn morph_hop<S: Keyed, P: MorphTo<S>>(field: P) -> Hop {
    morph_hop_of::<S, S, P>(field)
}

/// [`morph_hop`] for an STI subtype `S` of the base `B`: the reference stores the base class name
/// (Rails `polymorphic_name` is `base_class.name`), and the rows are `S`'s. The `#[polymorphic]`
/// field may name the base `B` or the subtype `S` itself (its stored name is the base's either
/// way). Generated code calls `MorphProbe::<S, B, _>::new(field).hop()` with [`MorphProbeSub`] in
/// scope: the inherent `hop` serves a field that names the base (preferred when it names both),
/// and method resolution falls back to the trait's when only the subtype is named.
#[doc(hidden)]
pub struct MorphProbe<S, B, P> {
    field: P,
    _kinds: PhantomData<fn() -> (S, B)>,
}

impl<S, B, P> MorphProbe<S, B, P> {
    #[doc(hidden)]
    pub const fn new(field: P) -> Self {
        Self {
            field,
            _kinds: PhantomData,
        }
    }
}

impl<S: Keyed, B: Keyed, P: MorphTo<B>> MorphProbe<S, B, P> {
    #[doc(hidden)]
    pub fn hop(self) -> Hop {
        morph_hop_of::<S, B, P>(self.field)
    }
}

/// The fallback of [`MorphProbe::hop`]: a field that names the subtype itself.
#[doc(hidden)]
pub trait MorphProbeSub {
    fn hop(self) -> Hop;
}

impl<S: Keyed, B, P: MorphTo<S>> MorphProbeSub for MorphProbe<S, B, P> {
    fn hop(self) -> Hop {
        morph_hop_of::<S, S, P>(self.field)
    }
}

fn morph_hop_of<S: Keyed, K: Keyed, P: MorphTo<K>>(_field: P) -> Hop {
    assert!(
        P::ID_COLUMNS.len() == 1,
        "a `has_many(as = ..)` over a composite-key `#[polymorphic(.., id = (..))]` is not built yet"
    );
    let table = <P::Model as Model>::TABLE;
    Hop {
        from_table: S::TABLE,
        key: None,
        rel: None,
        from_col: S::KEY_COLUMN,
        to_table: table,
        model: Some(<P::Model as Model>::NAME),
        star: <P::Model as Model>::STAR_COLUMNS,
        to_col: P::ID_COLUMN,
        extra: Some((table, P::TYPE_COLUMN, P::STORED)),
        scope: default_hop_scope::<P::Model>(),
        rest: &[],
    }
}

/// The kind column of a `#[polymorphic]` field (Rails `reflection.foreign_type` / `type`).
#[doc(hidden)]
pub const fn morph_type_column<S: Keyed, P: MorphTo<S>>(_field: P) -> &'static str {
    P::TYPE_COLUMN
}

/// The key column of a `#[polymorphic]` field.
#[doc(hidden)]
pub const fn morph_id_column<S: Keyed, P: MorphTo<S>>(_field: P) -> &'static str {
    P::ID_COLUMN
}

/// Whether a `#[polymorphic]` field is declared `id_text`: no statement can compare its column with
/// the keys of its targets.
#[doc(hidden)]
pub const fn morph_key_is_text<P: Morph>(_field: P) -> bool {
    P::TEXT_KEY
}

/// Whether a `#[polymorphic]` field holds a column of its targets (`primary_key = column`).
#[doc(hidden)]
pub const fn morph_is_by_column<P: Morph>(_field: P) -> bool {
    P::BY_COLUMN
}

/// Whether a `#[polymorphic]` field holds `column` of `S` when it points at one.
#[doc(hidden)]
pub const fn morph_links_by<S: Keyed, P: MorphTo<S>>(_field: P, column: &str) -> bool {
    match P::LINK_COLUMN {
        Some(held) => same_str(held, column),
        None => true,
    }
}

/// Whether the column a reference names holds the text `id`. A column that is no `String` has its own compile error.
#[doc(hidden)]
#[must_use]
pub fn is_text<T: std::any::Any>(id: &str, column: &T) -> bool {
    <dyn std::any::Any>::downcast_ref::<String>(column).is_some_and(|text| text == id)
}

/// `a == b`, for a compile-time check.
#[doc(hidden)]
#[must_use]
pub const fn same_str(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// The kind column of the polymorphic reference `field` (Rails `reflect_on_association(:x)
/// .foreign_type`): `<field>_type`, or the `foreign_type = col` the field names.
#[must_use]
pub const fn foreign_type_of<P: Morph>(_field: P) -> RelColumn {
    RelColumn::new(<P::Model as Model>::TABLE, P::TYPE_COLUMN)
}

/// The key column of the polymorphic reference `field` (Rails `.foreign_key`).
#[must_use]
pub const fn foreign_key_of<P: Morph>(_field: P) -> RelColumn {
    RelColumn::new(<P::Model as Model>::TABLE, P::ID_COLUMN)
}

/// The link from a `#[polymorphic]` field to the model `T` it can point at (the `source`
/// of a `through` with `source_type = T`).
#[doc(hidden)]
pub fn morph_source_hop<T: Keyed, P: MorphTo<T>>(_field: P) -> Hop {
    assert!(
        P::ID_COLUMNS.len() == 1,
        "a `through` over a composite-key `#[polymorphic(.., id = (..))]` is not built yet"
    );
    let table = <P::Model as Model>::TABLE;
    Hop {
        from_table: table,
        rel: None,
        // The text of a column of the target, whatever the key of the relation is.
        key: P::LINK_COLUMN.map(|_| decode_key::<String> as KeyFn),
        from_col: P::ID_COLUMN,
        to_table: T::TABLE,
        model: Some(T::NAME),
        star: T::STAR_COLUMNS,
        to_col: P::LINK_COLUMN.unwrap_or(T::KEY_COLUMN),
        extra: Some((table, P::TYPE_COLUMN, P::STORED)),
        scope: default_hop_scope::<T>(),
        rest: &[],
    }
}

/// Compile-time check that a `through` relation declared to reach `D` does:
/// `through` reaches the model `source` starts from, and `source` reaches `D`.
#[doc(hidden)]
#[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
pub fn check_through<D, A, B>(_through: A, _source: B)
where
    A: Relation,
    B: Relation<Source = A::Target, Target = D>,
{
}

/// As [`check_through`], with a polymorphic `source`.
#[doc(hidden)]
#[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
pub fn check_through_morph<D: Keyed, A, P>(_through: A, _source: P)
where
    A: Relation<Target = P::Model>,
    P: MorphTo<D>,
{
}

/// `through` and `source` of a `has_one … through` reach one row each.
#[doc(hidden)]
#[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
pub fn check_single<A: Relation>(_relation: A)
where
    A::Card: SingleCard,
{
}

/// A `has_many` declared with `counter_cache = col`: the owner's count column. Only
/// such a relation can be `reset` by `Model::counters`, so a missing option is a compile error.
pub trait Counted: Relation {
    /// `false` when declared `counter_cache(active = false)`: `size` counts rows.
    #[doc(hidden)]
    const ACTIVE: bool = true;
    /// The count column on the owner.
    #[doc(hidden)]
    fn counter() -> &'static str;
    /// The rows `reset_counters` counts for the owner with `key`: the relation's own, or, for a
    /// `has_many through`, those of its through association (Rails `reset_counters(id, :tags)` counts
    /// `through_reflection` records and writes that association's counter column).
    #[doc(hidden)]
    fn live_count<E: Executor>(
        key: &Self::Key,
        db: &E,
    ) -> impl Future<Output = Result<i64>> + Send {
        async move {
            crate::query::related_query::<Self>(key)
                .__in_count(db)
                .await
        }
    }
}

/// The column a `counter_cache` names, checked to be a column of `T`.
#[doc(hidden)]
pub const fn counter_column<T: Model, C: crate::model::Column<Model = T>>(
    _column: C,
) -> &'static str {
    C::NAME
}

/// What a loaded polymorphic reference reads as: the record enum (`&Record`) or, for a
/// `.optional()` preload, `Option<&Record>`.
#[doc(hidden)]
pub trait MorphView {
    /// The accessor's answer.
    type View<'a>
    where
        Self: 'a;
    /// Borrow the loaded value.
    fn view(&self) -> Self::View<'_>;
}

impl<T> MorphView for Option<T> {
    type View<'a>
        = Option<&'a T>
    where
        T: 'a;
    fn view(&self) -> Option<&T> {
        self.as_ref()
    }
}

/// A loaded polymorphic reference read as one target model: the record it holds when it is a
/// `T`. The macro implements it for the record enum, once per target model.
#[doc(hidden)]
pub trait MorphVariant<T> {
    /// The `T` row, when the reference points at one.
    fn variant(&self) -> Option<&T>;
}

impl<T, R: MorphVariant<T>> MorphVariant<T> for Option<R> {
    fn variant(&self) -> Option<&T> {
        self.as_ref().and_then(MorphVariant::variant)
    }
}

/// `T` is one of the models a polymorphic reference points at: what `under::<T, _>` checks.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{T}` is not a target of this polymorphic reference",
    label = "name one of the models the `#[polymorphic(..)]` field lists"
)]
pub trait MorphTarget<T> {}

/// What is loaded under the `T` records of a polymorphic reference.
#[doc(hidden)]
pub struct Under<T, L> {
    load: L,
    _target: PhantomData<fn() -> T>,
}

impl<T, L: Clone> Clone for Under<T, L> {
    fn clone(&self) -> Self {
        Self {
            load: self.load.clone(),
            _target: PhantomData,
        }
    }
}

/// One `under` slot of a loaded reference: what was loaded below its `T` record, or nothing when
/// the reference points at another model.
#[doc(hidden)]
pub struct Slot<T, V> {
    value: Option<V>,
    _target: PhantomData<fn() -> T>,
}

impl<T, V: Clone> Clone for Slot<T, V> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            _target: PhantomData,
        }
    }
}

impl<T, V: Debug> Debug for Slot<T, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

/// Every `under` of a polymorphic preload, loaded after the reference (Rails loads the nested
/// preloads of each target class once its rows are in): `()` or `(Under, rest)`.
#[doc(hidden)]
pub trait UnderSet<V>: Clone + Send + Sync + 'static {
    /// The slots of one loaded reference.
    type Values: Clone + Debug + Send + Sync + 'static;
    /// Load below the references in `values`, one slot list per reference and in order.
    fn load<E: Executor>(
        &self,
        values: &[V],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
}

impl<V: Sync> UnderSet<V> for () {
    type Values = ();
    fn load<E: Executor>(
        &self,
        values: &[V],
        _db: &E,
    ) -> impl Future<Output = Result<Vec<()>>> + Send {
        let n = values.len();
        async move { Ok(vec![(); n]) }
    }
}

impl<V, T, L, Rest> UnderSet<V> for (Under<T, L>, Rest)
where
    V: MorphVariant<T> + Send + Sync,
    T: Model,
    L: Load<T>,
    Rest: UnderSet<V>,
{
    type Values = (Slot<T, L::Value>, Rest::Values);

    fn load<E: Executor>(
        &self,
        values: &[V],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            // The list is built newest first: the oldest `under` is the tail and loads first.
            let tails = self.1.load(values, db).await?;
            let rows: Vec<T> = values.iter().filter_map(|v| v.variant().cloned()).collect();
            let loaded = if rows.is_empty() {
                Vec::new()
            } else {
                self.0.load.load(&rows, db).await?
            };
            let mut loaded = loaded.into_iter();
            Ok(values
                .iter()
                .zip(tails)
                .map(|(value, tail)| {
                    let slot = value.variant().and_then(|_| loaded.next());
                    (
                        Slot {
                            value: slot,
                            _target: PhantomData,
                        },
                        tail,
                    )
                })
                .collect())
        }
    }
}

/// The slot of the `T` records in a loaded reference's `under` list (`Here` / `There` find it
/// by type, as the accessors of a loaded relation do).
#[doc(hidden)]
pub trait UnderValue<T, I> {
    /// What was loaded below a `T` record.
    type Value;
    /// The slot's value: `None` when the reference points at another model.
    fn slot(&self) -> Option<&Self::Value>;
}

impl<T, V, R> UnderValue<T, Here> for (Slot<T, V>, R) {
    type Value = V;
    fn slot(&self) -> Option<&V> {
        self.0.value.as_ref()
    }
}

#[diagnostic::do_not_recommend]
impl<T, I, H, R: UnderValue<T, I>> UnderValue<T, There<I>> for (H, R) {
    type Value = R::Value;
    fn slot(&self) -> Option<&R::Value> {
        self.1.slot()
    }
}

/// A polymorphic reference loaded with relations of its target models
/// (`Sponsor::sponsorable.under::<Author, _>(Author::post)`, Rails'
/// `preload(sponsorable: [:post, :membership])`).
///
/// It derefs to the plain loaded value (the record enum, or its `Option`); [`MorphLoaded::nested`]
/// reads what was loaded below the records of one target model.
#[derive(Clone, Debug)]
pub struct MorphLoaded<V, N> {
    record: V,
    nested: N,
}

impl<V, N> std::ops::Deref for MorphLoaded<V, N> {
    type Target = V;
    fn deref(&self) -> &V {
        &self.record
    }
}

impl<V, N> MorphLoaded<V, N> {
    /// What was loaded below the `T` record, or `None` when the reference points at another
    /// model.
    pub fn nested<T, I>(&self) -> Option<&<N as UnderValue<T, I>>::Value>
    where
        N: UnderValue<T, I>,
    {
        self.nested.slot()
    }
}

impl<V, N> MorphView for MorphLoaded<V, N> {
    type View<'a>
        = &'a Self
    where
        Self: 'a;
    fn view(&self) -> &Self {
        self
    }
}

/// A polymorphic reference together with what is loaded under its target models.
#[derive(Clone)]
pub struct MorphWith<B, N = ()> {
    base: B,
    nested: N,
}

impl<B> MorphWith<B, ()> {
    #[doc(hidden)]
    pub const fn __new(base: B) -> Self {
        Self { base, nested: () }
    }
}

impl<B, N> MorphWith<B, N> {
    /// Also load a relation of the `T` records the reference points at. Name the model:
    /// `Sponsor::sponsorable.under::<Author, _>(Author::post)`; one `under` per target model.
    #[must_use]
    pub fn under<T, P>(self, preload: P) -> MorphWith<B, (Under<T, P::Spec>, N)>
    where
        B: MorphTarget<T>,
        T: Model,
        P: Preload<T>,
    {
        MorphWith {
            base: self.base,
            nested: (
                Under {
                    load: preload.into_load(),
                    _target: PhantomData,
                },
                self.nested,
            ),
        }
    }
}

impl<M, B, N> Load<M> for MorphWith<B, N>
where
    M: Model,
    B: Load<M>,
    B::Value: Sync,
    N: UnderSet<B::Value>,
{
    type Value = MorphLoaded<B::Value, N::Values>;
    const POLYMORPHIC: Option<&'static str> = B::POLYMORPHIC;
    type Mode<T: StrictMode> = T;

    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        async move {
            let records = self.base.load(parents, db).await?;
            let nested = erased(self.nested.load(&records, db)).await?;
            Ok(records
                .into_iter()
                .zip(nested)
                .map(|(record, nested)| MorphLoaded { record, nested })
                .collect())
        }
    }

    fn groups(&self) -> bool {
        false
    }
}

impl<M, B, N> Preload<M> for MorphWith<B, N>
where
    M: Model,
    Self: Load<M>,
{
    type Spec = Self;
    fn into_load(self) -> Self {
        self
    }
}

impl<B, N> EagerStep for MorphWith<B, N> {
    type Step<S: crate::scope::Scope> = S;
}

/// The name of a column (`primary_key = Target::col` on a relation).
#[doc(hidden)]
pub const fn column_name<C: crate::model::Column>(_column: C) -> &'static str {
    C::NAME
}

/// The target column a `has_one` / `has_many` names as its `foreign_key` (or the default
/// `<owner>_id`): a name the target does not have is a compile error.
#[doc(hidden)]
#[inline(always)]
pub const fn foreign_key_column<C: crate::model::Column>(_column: C) -> &'static str {
    C::NAME
}

/// A key field as the macro sees it: `K` or `Option<K>`.
#[doc(hidden)]
pub trait KeyField<K> {
    fn key_option(&self) -> Option<K>;
}

impl<K: Clone> KeyField<K> for K {
    #[inline(always)]
    fn key_option(&self) -> Option<K> {
        Some(self.clone())
    }
}

impl<K: Clone> KeyField<K> for Option<K> {
    #[inline(always)]
    fn key_option(&self) -> Self {
        self.clone()
    }
}

/// A text column that holds an integer key (Rails' `postesques.author_id` is a `string` that
/// `belongs_to :author` reads as the author's integer id): the text is cast to the key type the
/// way Rails' attribute cast does, and a value that is not an integer reaches no row.
impl<M> KeyField<crate::types::Id<M>> for Option<String> {
    #[inline(always)]
    fn key_option(&self) -> Option<crate::types::Id<M>> {
        self.as_deref()
            .and_then(|text| text.trim().parse::<i64>().ok())
            .map(crate::types::Id::new)
    }
}

/// The type of component `I` of a composite key: `CompositeKey<(A, B)>` is `A` at 0 and `B` at 1.
/// The macro states it per foreign-key field, so a mismatch names the field, not the tuple.
#[doc(hidden)]
pub trait KeyComponent<const I: usize> {
    type Part;
}

impl<A, B> KeyComponent<0> for CompositeKey<(A, B)> {
    type Part = A;
}

impl<A, B> KeyComponent<1> for CompositeKey<(A, B)> {
    type Part = B;
}

impl<A, B, C> KeyComponent<0> for CompositeKey<(A, B, C)> {
    type Part = A;
}

impl<A, B, C> KeyComponent<1> for CompositeKey<(A, B, C)> {
    type Part = B;
}

impl<A, B, C> KeyComponent<2> for CompositeKey<(A, B, C)> {
    type Part = C;
}

impl<A, B, C, D> KeyComponent<0> for CompositeKey<(A, B, C, D)> {
    type Part = A;
}

impl<A, B, C, D> KeyComponent<1> for CompositeKey<(A, B, C, D)> {
    type Part = B;
}

impl<A, B, C, D> KeyComponent<2> for CompositeKey<(A, B, C, D)> {
    type Part = C;
}

impl<A, B, C, D> KeyComponent<3> for CompositeKey<(A, B, C, D)> {
    type Part = D;
}

/// Witness: the relation is the first one loaded.
#[doc(hidden)]
pub struct Here;
/// Witness: the relation is further down the list.
#[doc(hidden)]
pub struct There<I>(PhantomData<fn() -> I>);

/// A load list that holds the rows of the relation `R` at the place `I`: what the accessor of a
/// loaded relation reads, whether an `includes`, a joined `eager_load` or an `inverse_of`
/// filled it.
#[doc(hidden)]
pub trait Holds<R: Relation, I>: LoadSet<R::Source> {
    type Item: Clone + std::fmt::Debug + Send + Sync + 'static;
    #[doc(hidden)]
    fn __held(
        values: &<Self as LoadSet<R::Source>>::Values,
    ) -> &<R::Card as Cardinality>::Wrap<Self::Item>;
}

impl<R: Relation, N: LoadSet<R::Target>, T: LoadSet<R::Source>> Holds<R, Here>
    for (Include<R, N>, T)
{
    type Item = Reached<R, N>;
    #[inline]
    fn __held(
        values: &<Self as LoadSet<R::Source>>::Values,
    ) -> &<R::Card as Cardinality>::Wrap<Self::Item> {
        &values.0
    }
}

impl<R: Relation, N: LoadSet<R::Target>, T: LoadSet<R::Source>> Holds<R, Here>
    for (JoinedNested<Include<R, N>>, T)
{
    type Item = Reached<R, N>;
    #[inline]
    fn __held(
        values: &<Self as LoadSet<R::Source>>::Values,
    ) -> &<R::Card as Cardinality>::Wrap<Self::Item> {
        &values.0
    }
}

impl<R: Relation, T: LoadSet<R::Source>> Holds<R, Here> for (Seeded<R>, T) {
    type Item = R::Target;
    #[inline]
    fn __held(
        values: &<Self as LoadSet<R::Source>>::Values,
    ) -> &<R::Card as Cardinality>::Wrap<Self::Item> {
        &values.0
    }
}

impl<R: Relation, I, H: Load<R::Source>, T: Holds<R, I>> Holds<R, There<I>> for (H, T) {
    type Item = T::Item;
    #[inline]
    fn __held(
        values: &<Self as LoadSet<R::Source>>::Values,
    ) -> &<R::Card as Cardinality>::Wrap<Self::Item> {
        T::__held(&values.1)
    }
}

/// A load list that holds the count of the relation `R` at the place `I`: what
/// `<relation>_count()` reads.
#[doc(hidden)]
pub trait HoldsCount<R: Relation, I>: LoadSet<R::Source> {
    #[doc(hidden)]
    fn __held(values: &<Self as LoadSet<R::Source>>::Values) -> i64;
}

impl<R: Relation, T: LoadSet<R::Source>> HoldsCount<R, Here> for (WithCount<R, ()>, T) {
    #[inline]
    fn __held(values: &<Self as LoadSet<R::Source>>::Values) -> i64 {
        values.0
    }
}

impl<R: Relation, I, H: Load<R::Source>, T: HoldsCount<R, I>> HoldsCount<R, There<I>> for (H, T) {
    #[inline]
    fn __held(values: &<Self as LoadSet<R::Source>>::Values) -> i64 {
        T::__held(&values.1)
    }
}

/// Load rows by key into a map; used by polymorphic loaders.
#[doc(hidden)]
pub async fn load_by_keys<M: Keyed, E: Executor>(
    keys: Vec<M::Key>,
    db: &E,
) -> Result<FxHashMap<M::Key, M>> {
    load_by_keys_scoped::<M, E>(keys, |q| q, db).await
}

/// A polymorphic key `k`'s row: moved out of `m` when each key was asked for once (`o`), else cloned.
#[doc(hidden)]
pub fn morph_take<K: Hash + Eq, M: Clone, S: std::hash::BuildHasher>(
    (o, m): &mut (bool, std::collections::HashMap<K, M, S>),
    k: &K,
) -> Option<M> {
    m.get(k).filter(|_| !*o).cloned().or_else(|| m.remove(k))
}

/// [`load_by_keys`] through a `#[polymorphic(.., scope = f)]` scope on the target query.
#[doc(hidden)]
pub async fn load_by_keys_scoped<M: Keyed, E: Executor>(
    keys: Vec<M::Key>,
    scope: fn(Query<M>) -> Query<M>,
    db: &E,
) -> Result<FxHashMap<M::Key, M>> {
    let unique = distinct_by(keys, M::Key::clone);
    let mut out = FxHashMap::default();
    if unique.is_empty() {
        return Ok(out);
    }
    for chunk in unique.chunks(chunk_of(M::KEY_COLUMNS.len())) {
        let mut ast = scope(Query::<M>::new()).into_ast();
        ast.and_filter(crate::model::keys_filter::<M>(chunk.iter()));
        for row in fetch_models::<M, E>(ast, db).await? {
            out.insert(row.key(), row);
        }
    }
    Ok(out)
}

/// Load rows by the text value of one column (`#[polymorphic(.., primary_key = col)]`); the
/// column is expected to be unique in the target table, the first row read wins otherwise.
#[doc(hidden)]
pub async fn load_by_column<M: Model, E: Executor>(
    table: &'static str,
    column: &'static str,
    value_of: fn(&M) -> String,
    keys: Vec<String>,
    db: &E,
) -> Result<FxHashMap<String, M>> {
    let unique = distinct_by(keys, String::clone);
    let mut out = FxHashMap::default();
    for chunk in unique.chunks(chunk_of(1)) {
        let mut ast = Query::<M>::new().into_ast();
        ast.and_filter(Node::In {
            expr: Box::new(Node::column(table, column)),
            list: chunk.iter().map(|k| Node::Bind(k.to_bind())).collect(),
            negated: false,
        });
        for row in fetch_models::<M, E>(ast, db).await? {
            out.entry(value_of(&row)).or_insert(row);
        }
    }
    Ok(out)
}

/// Every load set under a second name. The generated accessors bound the second
/// name, so that a relation that was not loaded is reported as an unsatisfied trait
/// instead of a missing method.
#[doc(hidden)]
pub trait SameSet<M: Model>: LoadSet<M> {
    /// `Self`.
    type Me: LoadSet<M>;
    /// The identity on the loaded values.
    fn same(values: &Self::Values) -> &<Self::Me as LoadSet<M>>::Values;
}

impl<M: Model, L: LoadSet<M>> SameSet<M> for L {
    type Me = L;
    fn same(values: &Self::Values) -> &Self::Values {
        values
    }
}

// ---------------------------------------------------------------------------
// A preloader over rows already in hand (Rails `Preloader`).
//
// `Preloader::on(rows).includes(Post::author).run()` loads the relations for rows the caller
// holds with the statements `Query::includes(..).preload_onto(rows, db)` sends; a relation can be
// given target rows that are reused instead of read ([`Include::available`]). Rows of several
// models load together with `also`: includes of different preloaders that read the same target,
// key and scope share one statement (Rails' grouped preloader). Only the first level of each
// preloader is grouped.

/// Relations to load for rows of one model that are already in hand.
pub struct Preloader<M: Model, L: LoadSet<M> = ()> {
    rows: Vec<M>,
    loads: L,
}

impl<M: Model> Preloader<M, ()> {
    /// The relations first, the rows after: `Preloader::spec(Post::author).over(rows)` takes rows
    /// of which some already carry what is loaded (`Row::Loaded`).
    #[must_use]
    pub fn spec<P: Preload<M>>(preload: P) -> Preloader<M, (P::Spec, ())> {
        Self::on(Vec::new()).includes(preload)
    }

    /// Preload for `rows`. The loaded rows come back in the order given.
    #[must_use]
    pub const fn on(rows: Vec<M>) -> Self {
        Self { rows, loads: () }
    }
}

#[loco_orm_macros::terminals]
impl<M: Model, L: LoadSet<M>> Preloader<M, L> {
    /// Load a relation: a relation constant or an [`Include`]
    /// (`Post::author.available(authors)`). The result type gains its accessor, as on `Query`.
    #[must_use]
    pub fn includes<P: Preload<M>>(self, preload: P) -> Preloader<M, (P::Spec, L)> {
        Preloader {
            rows: self.rows,
            loads: (preload.into_load(), self.loads),
        }
    }

    /// Load the relations: one statement per relation, none for a relation whose keys the
    /// `available` rows cover, none when there are no rows.
    ///
    /// # Errors
    ///
    /// The database error of a statement, or `Error::NotFound` for a required relation
    /// whose target is missing.
    pub async fn run<E: Executor>(self, db: &E) -> Result<Vec<L::Output>> {
        let mut plan = Plan::default();
        self.plan(&mut plan);
        let fetched = plan.run(db).await?;
        self.fill(&fetched, db).await
    }

    /// Preload for `rows`, of which some already carry every relation of this preloader
    /// (Rails' `Preloader` skips an association that is loaded on a record). A
    /// `Row::Loaded` comes back as it is, with no statement for it; a `Row::Plain` is loaded.
    /// The rows come back in the order given, all of one type.
    #[must_use]
    pub fn over(self, rows: Vec<Row<M, L>>) -> OverRows<M, L> {
        let mut plain = Vec::new();
        let mut slots = Vec::with_capacity(rows.len());
        for row in rows {
            match row {
                Row::Loaded(loaded) => slots.push(Some(L::unwrap(loaded))),
                Row::Plain(model) => {
                    plain.push(model);
                    slots.push(None);
                }
            }
        }
        OverRows {
            plain,
            slots,
            loads: self.loads,
        }
    }

    /// Load this preloader's relations together with another's: includes that read the same
    /// target, key and scope are one statement. The result is a pair of the two results
    /// (nested for more: `((a, b), c)`).
    #[must_use]
    pub const fn also<P: Participant>(self, other: P) -> Group<Self, P> {
        Group {
            first: self,
            second: other,
        }
    }
}

/// A loaded row (`post::With<(post::author,)>`) taken apart: the record and what is loaded.
#[doc(hidden)]
pub trait LoadedRow: Sized {
    /// The record.
    type Model: Model;
    /// The relations the row carries.
    type Set: LoadSet<Self::Model>;
    /// The record and its loaded values.
    fn split(self) -> (Self::Model, <Self::Set as LoadSet<Self::Model>>::Values);
}

/// Two load sets side by side: `Self` first, then `B` (the type [`Extending`] returns).
#[doc(hidden)]
pub trait JoinSet<M: Model, B: LoadSet<M>>: LoadSet<M> {
    /// `Self`'s relations followed by `B`'s.
    type Out: LoadSet<M>;
    /// The values of both, in that order.
    fn join(a: Self::Values, b: B::Values) -> <Self::Out as LoadSet<M>>::Values;
}

impl<M: Model, B: LoadSet<M>> JoinSet<M, B> for () {
    type Out = B;
    fn join((): (), b: B::Values) -> B::Values {
        b
    }
}

impl<M: Model, B: LoadSet<M>, H: Load<M>, T: JoinSet<M, B>> JoinSet<M, B> for (H, T) {
    type Out = (H, T::Out);
    fn join(a: Self::Values, b: B::Values) -> <Self::Out as LoadSet<M>>::Values {
        (a.0, T::join(a.1, b))
    }
}

impl<M: Model> Preloader<M, ()> {
    /// Preload more relations on rows that already carry some (Rails' `Preloader` skips an
    /// association a record has loaded): `Preloader::loaded(rows).includes(Invoice::shipping_lines)`.
    /// The relations in the rows' type are not read again; the ones named here are planned
    /// together, so those that read the same target, key and scope share one statement. The
    /// result type carries both, so a level is skipped by not naming it again.
    #[must_use]
    pub fn loaded<R: LoadedRow<Model = M>>(rows: Vec<R>) -> Extending<M, R::Set, ()> {
        let (models, olds) = rows.into_iter().map(LoadedRow::split).unzip();
        Extending {
            models,
            olds,
            loads: (),
        }
    }
}

/// A [`Preloader`] over rows that already carry the relations `Old`: it loads `L` and returns
/// rows carrying both.
#[doc(hidden)]
pub struct Extending<M: Model, Old: LoadSet<M>, L: LoadSet<M>> {
    models: Vec<M>,
    olds: Vec<Old::Values>,
    loads: L,
}

impl<M: Model, Old: LoadSet<M>, L: LoadSet<M>> Extending<M, Old, L> {
    /// Load one more relation (see [`Preloader::includes`]).
    #[must_use]
    pub fn includes<P: Preload<M>>(self, preload: P) -> Extending<M, Old, (P::Spec, L)> {
        Extending {
            models: self.models,
            olds: self.olds,
            loads: (preload.into_load(), self.loads),
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Model, Old: LoadSet<M>, L: JoinSet<M, Old>> Extending<M, Old, L> {
    /// Load the new relations; the old ones come back as they were, with no statement for them.
    ///
    /// # Errors
    ///
    /// As [`Preloader::run`].
    pub async fn run<E: Executor>(self, db: &E) -> Result<Vec<<L::Out as LoadSet<M>>::Output>> {
        let mut plan = Plan::default();
        self.plan(&mut plan);
        let fetched = plan.run(db).await?;
        self.fill(&fetched, db).await
    }

    /// Load this preloader's relations together with another's (see [`Preloader::also`]).
    #[must_use]
    pub const fn also<P: Participant>(self, other: P) -> Group<Self, P> {
        Group {
            first: self,
            second: other,
        }
    }
}

impl<M: Model, Old: LoadSet<M>, L: JoinSet<M, Old>> Participant for Extending<M, Old, L> {
    type Output = Vec<<L::Out as LoadSet<M>>::Output>;

    fn plan(&self, plan: &mut Plan) {
        self.loads.plan(&self.models, plan);
    }

    fn fill<E: Executor>(
        self,
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<<L::Out as LoadSet<M>>::Output>>> + Send {
        async move {
            let values = self.loads.load_planned(&self.models, fetched, db).await?;
            Ok(self
                .models
                .into_iter()
                .zip(values)
                .zip(self.olds)
                .map(|((model, new), old)| <L::Out as LoadSet<M>>::wrap(model, L::join(new, old)))
                .collect())
        }
    }
}

/// Something a [`Group`] loads: a preloader, or a group of them.
pub trait Participant: Sized + Send {
    /// What it returns.
    type Output: Send;
    #[doc(hidden)]
    fn plan(&self, plan: &mut Plan);
    #[doc(hidden)]
    fn fill<E: Executor>(
        self,
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Self::Output>> + Send;
}

impl<M: Model, L: LoadSet<M>> Participant for Preloader<M, L> {
    type Output = Vec<L::Output>;

    fn plan(&self, plan: &mut Plan) {
        self.loads.plan(&self.rows, plan);
    }

    fn fill<E: Executor>(
        self,
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<L::Output>>> + Send {
        async move {
            let values = self.loads.load_planned(&self.rows, fetched, db).await?;
            Ok(self
                .rows
                .into_iter()
                .zip(values)
                .map(|(row, values)| L::wrap(row, values))
                .collect())
        }
    }
}

/// A row handed to [`Preloader::over`]: one that already carries the preloader's relations
/// (the type a preloader returns, `post::With<(post::author,)>`), or a plain record.
pub enum Row<M: Model, L: LoadSet<M>> {
    /// Carries what the preloader loads; no statement is sent for it.
    Loaded(L::Output),
    /// A plain record, loaded as `Preloader::on` loads it.
    Plain(M),
}

/// A [`Preloader`] over [`Row`]s, some of them loaded already.
pub struct OverRows<M: Model, L: LoadSet<M>> {
    plain: Vec<M>,
    slots: Vec<Option<(M, L::Values)>>,
    loads: L,
}

#[loco_orm_macros::terminals]
impl<M: Model, L: LoadSet<M>> OverRows<M, L> {
    /// Load the plain rows; the loaded rows are returned untouched.
    ///
    /// # Errors
    ///
    /// As [`Preloader::run`].
    pub async fn run<E: Executor>(self, db: &E) -> Result<Vec<L::Output>> {
        let mut plan = Plan::default();
        self.plan(&mut plan);
        let fetched = plan.run(db).await?;
        self.fill(&fetched, db).await
    }

    /// Load this preloader's relations together with another's (see [`Preloader::also`]).
    #[must_use]
    pub const fn also<P: Participant>(self, other: P) -> Group<Self, P> {
        Group {
            first: self,
            second: other,
        }
    }
}

impl<M: Model, L: LoadSet<M>> Participant for OverRows<M, L> {
    type Output = Vec<L::Output>;

    fn plan(&self, plan: &mut Plan) {
        self.loads.plan(&self.plain, plan);
    }

    fn fill<E: Executor>(
        self,
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<Vec<L::Output>>> + Send {
        async move {
            let mut values = self
                .loads
                .load_planned(&self.plain, fetched, db)
                .await?
                .into_iter();
            let mut plain = self.plain.into_iter();
            let mut out = Vec::with_capacity(self.slots.len());
            for slot in self.slots {
                let (model, values) = match slot {
                    Some(carried) => carried,
                    None => (
                        plain
                            .next()
                            .ok_or_else(|| Error::Configuration("a preloader lost a row".into()))?,
                        values
                            .next()
                            .ok_or_else(|| Error::Configuration("a preloader lost a row".into()))?,
                    ),
                };
                out.push(L::wrap(model, values));
            }
            Ok(out)
        }
    }
}

/// Preloaders for rows of several models, loaded together (`Preloader::also`).
pub struct Group<A, B> {
    first: A,
    second: B,
}

#[loco_orm_macros::terminals]
impl<A: Participant, B: Participant> Group<A, B> {
    /// Load every member; includes with an equal statement shape send one statement.
    ///
    /// # Errors
    ///
    /// As [`Preloader::run`].
    pub async fn run<E: Executor>(self, db: &E) -> Result<(A::Output, B::Output)> {
        let mut plan = Plan::default();
        self.plan(&mut plan);
        let fetched = plan.run(db).await?;
        self.fill(&fetched, db).await
    }

    /// Add another member.
    #[must_use]
    pub const fn also<P: Participant>(self, other: P) -> Group<Self, P> {
        Group {
            first: self,
            second: other,
        }
    }
}

impl<A: Participant, B: Participant> Participant for Group<A, B> {
    type Output = (A::Output, B::Output);

    fn plan(&self, plan: &mut Plan) {
        self.first.plan(plan);
        self.second.plan(plan);
    }

    fn fill<E: Executor>(
        self,
        fetched: &Fetched,
        db: &E,
    ) -> impl Future<Output = Result<(A::Output, B::Output)>> + Send {
        async move {
            let first = self.first.fill(fetched, db).await?;
            let second = self.second.fill(fetched, db).await?;
            Ok((first, second))
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod scope_join_tests {
    use super::*;
    use crate::types::Bind;

    fn hop(filter: Node) -> Hop {
        Hop {
            from_table: "shops",
            from_col: "id",
            to_table: "items",
            model: None,
            star: None,
            to_col: "shop_id",
            key: None,
            rel: None,
            extra: None,
            scope: HopScope {
                filter: Some(filter),
                ..HopScope::default()
            },
            rest: &[],
        }
    }

    fn col(table: &'static str, column: &'static str) -> Node {
        Node::column(table, column)
    }

    /// Rails' first-attribute rule: own-table terms stay in the link's `ON`; a term on another
    /// table, a term that starts on another table and a term with no column go to the tail.
    #[test]
    fn terms_are_routed_by_their_first_column() {
        let own = col("items", "name").binary(BinOp::Eq, col("items", "kind"));
        let other = col("kinds", "name").binary(BinOp::Eq, col("items", "kind"));
        let constant = Node::Bind(Bind::I64(1)).binary(BinOp::Eq, Node::Bind(Bind::I64(1)));
        let filter = own.clone().and(other.clone()).and(constant.clone());
        let (on, tail) = scope_join_on(&hop(filter), "shops", "items").unwrap();
        assert_eq!(on, hop(own.clone()).on_as("shops", "items").and(own));
        assert_eq!(tail, Some(other.and(constant)));
    }

    #[test]
    fn a_link_read_under_an_alias_is_split_under_that_name() {
        let own = |table| col(table, "name").binary(BinOp::Eq, col(table, "kind"));
        let other = |table| col("kinds", "name").binary(BinOp::Eq, col(table, "kind"));
        let filter = own("items").and(other("items"));
        let (on, tail) = scope_join_on(&hop(filter), "shops_1", "items_1").unwrap();
        let bare = hop(own("items"));
        assert_eq!(on, bare.on_as("shops_1", "items_1").and(own("items_1")));
        assert_eq!(tail, Some(other("items_1")));
    }

    /// Rails' `AliasTracker`: the second read of a name is the base, the third `_2`, the fourth `_3`.
    #[test]
    fn a_table_read_again_is_aliased_by_count() {
        let mut taken: Vec<&'static str> = vec!["shops", "items"];
        let second = rails_alias("shops_items", &taken);
        assert_eq!(second, "shops_items");
        taken.push(second);
        let third = rails_alias("shops_items", &taken);
        assert_eq!(third, "shops_items_2");
        taken.push(third);
        assert_eq!(rails_alias("shops_items", &taken), "shops_items_3");
    }

    /// `Project.developers` (habtm) read after `Mentor.developers`: Rails names the target
    /// `developers_projects` (`<plural_name>_<parent table>`, the parent is `projects`, not the
    /// join table) and the join table, now taken by it, `developers_projects_projects_join`
    /// (`<table>_<parent>_join`); a second read of either gets `_2`.
    #[test]
    fn a_habtm_chain_is_named_from_its_parent_table() {
        let mut taken: Vec<&'static str> = vec!["projects", "mentors", "developers"];
        let target = rails_alias("developers_projects", &taken);
        assert_eq!(target, "developers_projects");
        taken.push(target);
        let link = chain_link_alias("developers_projects", "projects", &taken);
        assert_eq!(link, "developers_projects_projects_join");
        taken.push(link);
        assert_eq!(
            chain_link_alias("developers_projects", "projects", &taken),
            "developers_projects_projects_join_2"
        );
    }

    /// The alias is cut to Postgres' 63 bytes (and the count to 61 plus `_n`).
    #[test]
    fn a_long_alias_is_cut_to_the_alias_length() {
        let base = "a_very_long_association_name_that_goes_on_and_on_and_on_and_on_parent_table";
        let mut taken: Vec<&'static str> = Vec::new();
        let first = rails_alias(base, &taken);
        assert_eq!(first.len(), 63);
        assert_eq!(first, &base[..63]);
        taken.push(first);
        let second = rails_alias(base, &taken);
        assert_eq!(second.len(), 63);
        assert_eq!(second, format!("{}_2", &base[..61]));
    }

    fn joined_hop(filter: Node, assoc: &'static str) -> Hop {
        let mut hop = hop(filter);
        hop.scope.joins = vec![JoinAst {
            left: true,
            assoc: Some(assoc),
            ..plain_join(
                "shops",
                col("shops", "id").binary(BinOp::Eq, col("items", "shop_id")),
            )
        }];
        hop
    }

    /// A link in the middle of a `through` chain is a join: Rails adds `_join` to its alias base
    /// (`join_dependency.rb`); the target link does not.
    #[test]
    fn a_middle_link_of_a_through_chain_is_aliased_with_join() {
        let hop = joined_hop(
            col("items", "name").binary(BinOp::Eq, col("items", "name")),
            "shops",
        );
        let mut taken = vec!["shops", "items"];
        let last = scope_joins_of(&hop, "items", &mut taken, false).unwrap();
        assert_eq!(last[0].alias, Some("shops_items"));
        let mut taken = vec!["shops", "items"];
        let middle = scope_joins_of(&hop, "items", &mut taken, true).unwrap();
        assert_eq!(middle[0].alias, Some("shops_items_join"));
        // The second read of that name counts up from `_2`.
        taken.push("shops_items_join_2");
        let again = scope_joins_of(&hop, "items", &mut taken, true).unwrap();
        assert_eq!(again[0].alias, Some("shops_items_join_3"));
    }

    /// A term that starts on the link's table but names the table the scope joins cannot sit in
    /// the link's `ON`: it is refused, by every reader of the scope.
    #[test]
    fn a_term_mixing_the_link_and_a_scope_join_is_refused() {
        let mixed = col("items", "shop_id").binary(BinOp::Eq, col("shops", "id"));
        let plain = col("shops", "name").binary(BinOp::Eq, col("items", "name"));
        let own = col("items", "name").binary(BinOp::Eq, col("items", "name"));
        assert_eq!(
            scope_mixed_term(&joined_hop(mixed.clone(), "shops")),
            Some(MIXED_SCOPE_TERM)
        );
        // A term that starts on the joined table goes to that join: fine. So is an own-table one.
        assert_eq!(scope_mixed_term(&joined_hop(plain, "shops")), None);
        assert_eq!(scope_mixed_term(&joined_hop(own, "shops")), None);
        let mut taken = Vec::new();
        assert_eq!(
            aliased_link(
                &joined_hop(mixed, "shops"),
                "shops",
                "hot_items",
                &mut taken
            )
            .err(),
            Some(MIXED_SCOPE_TERM)
        );
    }

    /// The cut is in bytes, back to a character boundary: a multibyte character that straddles the
    /// limit goes whole.
    #[test]
    fn a_long_alias_is_cut_on_a_character_boundary() {
        let base = format!("{}é_tail", "a".repeat(62));
        let cut = rails_alias(&base, &[]);
        assert_eq!(cut, "a".repeat(62));
        assert!(cut.len() <= 63);
        let second = rails_alias(&base, &[cut]);
        assert_eq!(second, format!("{}_2", "a".repeat(61)));
    }
}

#[cfg(test)]
mod chunk_tests {
    use super::*;

    /// A statement binds at most 32766 values on SQLite: a key of `n` columns takes
    /// `30000 / n` keys, and never more than `BIND_CHUNK`.
    #[test]
    fn chunk_of_keeps_the_binds_of_a_statement_under_the_limit() {
        for width in 0..=4 {
            let keys = chunk_of(width);
            assert!((1..=BIND_CHUNK).contains(&keys));
            assert!(keys * width.max(1) <= 30_000);
        }
        assert_eq!(chunk_of(1), BIND_CHUNK);
        assert_eq!(chunk_of(4), 7_500);
    }

    /// 25 000 composite keys are three statements of at most 7 500 keys of four columns.
    #[test]
    fn a_long_composite_key_list_splits_into_chunks() {
        let keys: Vec<u32> = (0..25_000).collect();
        let sizes: Vec<usize> = keys.chunks(chunk_of(4)).map(<[u32]>::len).collect();
        assert_eq!(sizes, [7_500, 7_500, 7_500, 2_500]);
    }

    /// The OR of many keys is a balanced tree, not a chain of that depth.
    #[test]
    fn a_long_key_list_is_not_a_deep_chain() {
        fn depth(node: &Node) -> usize {
            match node {
                Node::Binary(left, _, right) => 1 + depth(left).max(depth(right)),
                _ => 1,
            }
        }
        let terms: Vec<Node> = (0..5_000)
            .map(|n| Node::column("t", "a").binary(BinOp::Eq, Node::Bind(Bind::I64(n))))
            .collect();
        assert!(depth(&balanced_or(terms)) < 20);
    }
}

/// The `(row, nested values)` pairs under one owner key.
type Grouped<R, N> = Vec<(
    <R as Relation>::Target,
    <N as LoadSet<<R as Relation>::Target>>::Values,
)>;

/// Per-hop `(from, to)` pairs of a walk (by from key, in walk order; a key as its place in its
/// stage's keys), and the keys it ended on.
type Walked = (Vec<Vec<(usize, usize)>>, Vec<Bind>);

/// The database a polymorphic target model is read from when the executor routes by a registry
/// ([`Db::routed_by`](crate::Db::routed_by)); `None` reads it from the executor itself.
#[doc(hidden)]
pub fn database_of<M: Model, E: Executor>(db: &E) -> Option<crate::exec::Db> {
    db.__pool()?.routed_database(M::DATABASE)
}

/// A load's future behind a box. Without it every level of `includes(a.includes(b))` nests its
/// loads' futures inside the level above, and the `async fn` that awaits the read lays all of them
/// out: three levels overflow the compiler's query depth (`recursion_limit`). Behind the box the
/// depth no longer grows with the nesting. One allocation per include per read, next to the
/// statement the include sends; a read with no includes allocates none.
fn erased<'a, T>(
    load: impl Future<Output = Result<T>> + Send + 'a,
) -> Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>> {
    Box::pin(load)
}
