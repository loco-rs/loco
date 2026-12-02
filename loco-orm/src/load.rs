//! Relations and typed loaded state (SPEC §5).
//!
//! `Query::with(relation)` records the relation in the query's type. Each relation
//! is loaded with one extra statement (`WHERE key IN (..)`), whatever the number of
//! parent rows, and the result type has an accessor for exactly the relations that
//! were asked for.

use std::collections::HashMap;
use std::fmt::Debug;
use std::future::Future;
use std::hash::Hash;
use std::marker::PhantomData;

use crate::ast::{BinOp, Node, OrderAst, SelectAst};
use crate::error::{Error, Result};
use crate::exec::Executor;
use crate::expr::{Cond, IntoCond, IntoOrder};
use crate::model::{Keyed, Model};
use crate::query::{fetch_models, model_columns};
use crate::types::SqlType;

/// How many target rows a relation reaches from one source row.
#[doc(hidden)]
pub trait Cardinality: Send + Sync + 'static {
    /// `T`, `Option<T>` or `Vec<T>`.
    type Wrap<T: Clone + Debug + Send + Sync + 'static>: Clone + Debug + Send + Sync + 'static;
    #[doc(hidden)]
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        model: &'static str,
    ) -> Result<Self::Wrap<T>>;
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

impl Cardinality for One {
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = T;
    fn collect<T: Clone + Debug + Send + Sync>(items: Vec<T>, model: &'static str) -> Result<T> {
        items.into_iter().next().ok_or(Error::NotFound { model })
    }
}

impl Cardinality for OptionalOne {
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = Option<T>;
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        _model: &'static str,
    ) -> Result<Option<T>> {
        Ok(items.into_iter().next())
    }
}

impl Cardinality for Many {
    type Wrap<T: Clone + Debug + Send + Sync + 'static> = Vec<T>;
    fn collect<T: Clone + Debug + Send + Sync>(
        items: Vec<T>,
        _model: &'static str,
    ) -> Result<Vec<T>> {
        Ok(items)
    }
}

/// A relation constant such as `Post::comments`.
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
    /// The linking column on the source table.
    const SOURCE_COLUMN: &'static str;
    /// The linking column on the target table.
    const TARGET_COLUMN: &'static str;
    #[doc(hidden)]
    fn source_key(source: &Self::Source) -> Option<Self::Key>;
    #[doc(hidden)]
    fn target_key(target: &Self::Target) -> Option<Self::Key>;
}

/// One thing loaded next to a list of `M` rows.
#[doc(hidden)]
pub trait Load<M: Model>: Send + Sync + 'static {
    /// What is attached to each row.
    type Value: Clone + Debug + Send + Sync + 'static;
    /// Load the values for `parents`, one per parent and in the same order.
    #[doc(hidden)]
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send;
}

/// Everything loaded next to a list of `M` rows: `()` or `(first, rest)`.
#[doc(hidden)]
pub trait LoadSet<M: Model>: Send + Sync + Sized + 'static {
    /// The loaded values attached to one row.
    type Values: Clone + Debug + Send + Sync + 'static;
    /// What the query returns per row: `M` when nothing is loaded.
    type Output: Clone + Debug + Send + Sync + 'static;
    #[doc(hidden)]
    fn wrap(model: M, values: Self::Values) -> Self::Output;
    #[doc(hidden)]
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send;
}

impl<M: Model> LoadSet<M> for () {
    type Values = ();
    type Output = M;
    fn wrap(model: M, _values: ()) -> M {
        model
    }
    fn load<E: Executor>(
        &self,
        parents: &[M],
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
    type Values = (H::Value, T::Values);
    type Output = M::Loaded<(H, T)>;
    fn wrap(model: M, values: Self::Values) -> Self::Output {
        M::__loaded::<(H, T)>(model, values)
    }
    fn load<E: Executor>(
        &self,
        parents: &[M],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Values>>> + Send {
        async move {
            let heads = self.0.load(parents, db).await?;
            let tails = self.1.load(parents, db).await?;
            Ok(heads.into_iter().zip(tails).collect())
        }
    }
}

/// A relation prepared for loading: optionally filtered, ordered and with relations
/// of its own (`Post::comments.with(Comment::author)`).
pub struct Include<R, N = ()> {
    nested: N,
    filter: Option<Node>,
    order: Vec<OrderAst>,
    _relation: PhantomData<fn() -> R>,
}

impl<R: Relation> Include<R, ()> {
    fn new() -> Self {
        Self {
            nested: (),
            filter: None,
            order: Vec::new(),
            _relation: PhantomData,
        }
    }
}

impl<R: Relation, N> Include<R, N> {
    /// Also load a relation of the target rows.
    pub fn with<P: Preload<R::Target>>(self, preload: P) -> Include<R, (P::Spec, N)> {
        Include {
            nested: (preload.into_load(), self.nested),
            filter: self.filter,
            order: self.order,
            _relation: PhantomData,
        }
    }

    /// Load only the target rows matching a condition.
    pub fn filter<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<R::Target, I>,
    {
        let node = condition.into_cond_node();
        self.filter = Some(match self.filter.take() {
            Some(existing) => existing.and(node),
            None => node,
        });
        self
    }

    /// Order the loaded rows of each parent.
    pub fn order_by<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<R::Target, I>,
    {
        order.into_orders(&mut self.order);
        self
    }
}

impl<R, N> Load<R::Source> for Include<R, N>
where
    R: Relation,
    N: LoadSet<R::Target>,
{
    type Value = <R::Card as Cardinality>::Wrap<N::Output>;

    fn load<E: Executor>(
        &self,
        parents: &[R::Source],
        db: &E,
    ) -> impl Future<Output = Result<Vec<Self::Value>>> + Send {
        async move {
            let keys: Vec<Option<R::Key>> = parents.iter().map(R::source_key).collect();
            let mut unique: Vec<R::Key> = Vec::new();
            {
                let mut seen = std::collections::HashSet::new();
                for key in keys.iter().flatten() {
                    if seen.insert(key.clone()) {
                        unique.push(key.clone());
                    }
                }
            }
            let targets: Vec<R::Target> = if unique.is_empty() {
                Vec::new()
            } else {
                let mut ast =
                    SelectAst::new(<R::Target as Model>::TABLE, model_columns::<R::Target>());
                ast.and_filter(Node::In {
                    expr: Box::new(Node::column(<R::Target as Model>::TABLE, R::TARGET_COLUMN)),
                    list: unique.iter().map(|k| Node::Bind(k.to_bind())).collect(),
                    negated: false,
                });
                if let Some(filter) = &self.filter {
                    ast.and_filter(filter.clone());
                }
                ast.order = self.order.clone();
                fetch_models::<R::Target, E>(ast, db).await?
            };
            let values = self.nested.load(&targets, db).await?;
            let mut groups: HashMap<R::Key, Vec<N::Output>> = HashMap::new();
            for (target, value) in targets.into_iter().zip(values) {
                if let Some(key) = R::target_key(&target) {
                    groups.entry(key).or_default().push(N::wrap(target, value));
                }
            }
            let mut out = Vec::with_capacity(keys.len());
            for key in &keys {
                let items = match key {
                    Some(key) => groups.get(key).cloned().unwrap_or_default(),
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
}

/// A list of relations as a type: `()`, `(a,)`, `(a, b)`, … in the order of the
/// `with` calls. It names the row type those calls give (see [`With`]).
#[doc(hidden)]
pub trait LoadList<M: Model> {
    /// The load set the `with` calls build.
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
#[doc(hidden)]
pub type With<M, R> = <<R as LoadList<M>>::Set as LoadSet<M>>::Output;

/// Something accepted by `with`: a relation constant or a prepared [`Include`].
#[doc(hidden)]
pub trait Preload<M: Model> {
    /// The loader it turns into.
    type Spec: Load<M>;
    #[doc(hidden)]
    fn into_load(self) -> Self::Spec;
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
pub trait RelationOps: Relation {
    /// Load the relation together with a relation of its target.
    fn with<P: Preload<Self::Target>>(self, preload: P) -> Include<Self, (P::Spec, ())> {
        Include::<Self, ()>::new().with(preload)
    }

    /// Load only the target rows matching a condition.
    fn filter<C, I>(self, condition: C) -> Include<Self, ()>
    where
        C: IntoCond<Self::Target, I>,
    {
        Include::<Self, ()>::new().filter(condition)
    }

    /// Order the loaded rows of each parent.
    fn order_by<O, I>(self, order: O) -> Include<Self, ()>
    where
        O: IntoOrder<Self::Target, I>,
    {
        Include::<Self, ()>::new().order_by(order)
    }

    /// Source rows that have at least one related row (`EXISTS`).
    fn exists(self) -> Cond<Self::Source> {
        Cond::from_node(Node::Exists {
            query: Box::new(subquery::<Self>(None)),
            negated: false,
        })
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

    /// Source rows that have no related row (`NOT EXISTS`).
    fn missing(self) -> Cond<Self::Source> {
        Cond::from_node(Node::Exists {
            query: Box::new(subquery::<Self>(None)),
            negated: true,
        })
    }
}

impl<R: Relation> RelationOps for R {}

fn subquery<R: Relation>(filter: Option<Node>) -> SelectAst {
    // TODO(spec §4.4): a self-referential relation needs an alias here.
    let mut ast = SelectAst::new(<R::Target as Model>::TABLE, Vec::new());
    ast.and_filter(
        Node::column(<R::Target as Model>::TABLE, R::TARGET_COLUMN).binary(
            BinOp::Eq,
            Node::column(<R::Source as Model>::TABLE, R::SOURCE_COLUMN),
        ),
    );
    if let Some(filter) = filter {
        ast.and_filter(filter);
    }
    ast
}

/// A key field as the macro sees it: `K` or `Option<K>`.
#[doc(hidden)]
pub trait KeyField<K> {
    fn key_option(&self) -> Option<K>;
}

impl<K: Clone> KeyField<K> for K {
    fn key_option(&self) -> Option<K> {
        Some(self.clone())
    }
}

impl<K: Clone> KeyField<K> for Option<K> {
    fn key_option(&self) -> Self {
        self.clone()
    }
}

/// Witness: the relation is the first one loaded.
#[doc(hidden)]
pub struct Here;
/// Witness: the relation is further down the list.
#[doc(hidden)]
pub struct There<I>(PhantomData<fn() -> I>);

/// Load rows by key into a map; used by polymorphic loaders.
#[doc(hidden)]
pub async fn load_by_keys<M: Keyed, E: Executor>(
    keys: Vec<M::Key>,
    db: &E,
) -> Result<HashMap<M::Key, M>> {
    let mut unique: Vec<M::Key> = Vec::new();
    {
        let mut seen = std::collections::HashSet::new();
        for key in keys {
            if seen.insert(key.clone()) {
                unique.push(key);
            }
        }
    }
    let mut out = HashMap::new();
    if unique.is_empty() {
        return Ok(out);
    }
    let mut ast = SelectAst::new(M::TABLE, model_columns::<M>());
    ast.and_filter(Node::In {
        expr: Box::new(Node::column(M::TABLE, M::KEY_COLUMN)),
        list: unique.iter().map(|k| Node::Bind(k.to_bind())).collect(),
        negated: false,
    });
    for row in fetch_models::<M, E>(ast, db).await? {
        out.insert(row.key(), row);
    }
    Ok(out)
}

/// Every load set under a second name. The generated accessors bound the second
/// name, so that a relation that was not loaded is reported as an unsatisfied trait
/// (with the message SPEC §15 fixes) instead of a missing method.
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
