//! Association writers: `post.assoc(Post::comments).create(new).on(&db)`.
//!
//! `record.assoc(Relation)` answers a proxy chosen by the relation's kind, so a method that
//! does not exist for the kind (`set` on a `has_many`) does not compile. Every method takes
//! the connection explicitly, runs the owner's and the child's hooks, validations, counter
//! caches and `touch` through the ordinary typed write paths, and the sequences of more than
//! one statement (a replace, a through create) run in one transaction when handed a pool.

use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::graph::hooks;
use super::{
    delete_record, insert_in, ungrouped, watch, Changes, Dependent, NewRow, OneRow, Writable,
};
use crate::ast::{BinOp, DeleteAst, Node, SelectAst, UpdateAst};
use crate::error::{Error, Op, Result};
use crate::exec::{Executor, MultiStatement, Suits};
use crate::load::{bkey, BindKey, Hop, Relation};
use crate::model::{key_filter, Keyed, Model};
use crate::password::settled;
use crate::query::{fetch_models, members_of, related_query, Query};
use crate::types::{Bind, LogicalType, SqlType};

/// Run `body` inside a transaction when `db` is a pool, else on `db` itself.
macro_rules! in_tx {
    ($db:expr, $body:expr ; $($arg:expr),*) => {
        match $db.__pool() {
            Some(pool) => pool.transaction(async |tx| $body($($arg,)* tx).await).await,
            None => $body($($arg,)* $db).await,
        }
    };
}

/// [`in_tx!`] for a writer that Rails runs in `transaction do ... end` and that raises on failure
/// (`replace`): under a transaction that is not joinable (the test harness's fixture transaction)
/// that block is a real savepoint, so a failure inside takes back everything the block wrote,
/// the leavers of a replacement included.
macro_rules! in_tx_nested {
    ($db:expr, $body:expr ; $($arg:expr),*) => {
        match $db.__pool() {
            Some(pool) => pool.transaction(async |tx| $body($($arg,)* tx).await).await,
            None if $db.__tx_ref().is_some_and(|t| !t.is_joinable()) => {
                match $db.__savepoint().await? {
                    Some(savepoint) => {
                        let out = $body($($arg,)* &savepoint).await;
                        if out.is_ok() {
                            savepoint.commit().await?;
                        } else {
                            savepoint.rollback().await.ok();
                        }
                        out
                    }
                    None => $body($($arg,)* $db).await,
                }
            }
            None => $body($($arg,)* $db).await,
        }
    };
}

/// Every create shape, finished or not: the columns it sets so far. An association writer
/// completes the shape with the owner's key, so a shape that lacks only that column is
/// accepted; any other missing column is the database's `NotNullViolation`.
#[doc(hidden)]
pub trait PartialRow<M: Model>: Sized {
    /// The columns the shape sets, in call order.
    #[doc(hidden)]
    fn __partial(self) -> Vec<(&'static str, Bind)>;

    /// Rails' `Model.new(attrs)` from a shape that need not be finished: the new record holds the
    /// columns set, else the table's default, else NULL (a NOT NULL column included, as Rails'
    /// `Post.new.title` is `nil`). It is a value to compare, hash and inspect, not a write; a
    /// finished shape also has [`NewRow::unsaved`](crate::write::NewRow::unsaved).
    fn new_record<E: crate::exec::Executor>(
        self,
        db: &E,
    ) -> impl std::future::Future<Output = crate::error::Result<crate::write::Unsaved<M>>> + Send
    {
        let values = self.__partial();
        crate::write::Unsaved::build(values, db)
    }

    /// The rows a relation reaches from this shape's values, before any save (Rails reads an
    /// unsaved record's association by the key it was given: `Cpk::Book.new(id: [1, 10]).chapters`).
    /// The columns the relation's first link reads must be set; one that is not reaches nothing.
    /// Reads, never writes: the shape is not a stored row, so the rows are those the
    /// database holds for the values.
    fn related<R>(self, _relation: R) -> <R::Card as crate::load::Cardinality>::Rows<R::Target>
    where
        R: Relation<Source = M>,
    {
        use crate::load::Cardinality;
        // No record is in hand, so there is no owner for an inverse to seed.
        R::Card::rows(crate::query::related_query_of_values::<R>(
            &self.__partial(),
        ))
    }
}

/// A create shape with the association's key already set: `.create().on(&db)` inserts it.
/// `assoc(..).build(new)` returns one; it is also a [`NewRow`], so it goes into
/// `insert_all`.
#[must_use = "a built row does nothing until `.create().on(&db)` is awaited"]
pub struct Built<M: Model> {
    values: Vec<(&'static str, Bind)>,
    /// `values` with the digests of its passwords, once one of them was read.
    settled: std::sync::OnceLock<Vec<(&'static str, Bind)>>,
    /// The record it is built for, a [`Bind::Held`].
    owner: Option<Bind>,
    _model: PhantomData<fn() -> M>,
}

impl<M: Model> Clone for Built<M> {
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            settled: self.settled.clone(),
            owner: self.owner.clone(),
            _model: PhantomData,
        }
    }
}

impl<M: Model> Built<M> {
    pub(crate) fn new(values: Vec<(&'static str, Bind)>) -> Self {
        Self {
            values,
            settled: std::sync::OnceLock::new(),
            owner: None,
            _model: PhantomData,
        }
    }

    /// Built for `owner`.
    fn of<O: Model>(mut self, owner: &O) -> Self {
        self.owner = Some(super::owner_bind(owner));
        self
    }

    /// The values, marked with the owner for the model's checks.
    fn marked(&self, mut values: Vec<(&'static str, Bind)>) -> Vec<(&'static str, Bind)> {
        if M::VALIDATED || M::HOOKED {
            values.extend(self.owner.clone().map(|owner| (super::OWNER, owner)));
        }
        values
    }

    /// The values with every digest, made here on the first call when a password waits for one:
    /// the row that is inserted later has the digest that was read.
    fn with_digests(&self) -> &[(&'static str, Bind)] {
        if !crate::password::unsettled::<M, _>(&self.values) {
            return &self.values;
        }
        self.settled.get_or_init(|| {
            let mut values = self.values.clone();
            crate::password::settle_here::<M, _>(&mut values);
            values
        })
    }

    fn into_values(self) -> Vec<(&'static str, Bind)> {
        self.settled.into_inner().unwrap_or(self.values)
    }
}

impl<M: Model> Built<M> {
    /// The record this one is built for (Rails' `inverse_of`: `car.bulbs.build.car`): `O` is its model. A copy
    /// of the record that was asked; `None` for a row built in another way.
    #[must_use]
    pub fn owner<O: Model>(&self) -> Option<&O> {
        match self.owner.as_ref()? {
            Bind::Held(held) => held.get(),
            _ => None,
        }
    }

    /// The columns the shape sets, in the order set (for `to_param`).
    pub(crate) fn values(&self) -> &[(&'static str, Bind)] {
        self.settled.get().unwrap_or(&self.values)
    }

    /// The columns the shape sets and their values, in the order set: what an unsaved record
    /// holds before the database fills its defaults.
    #[doc(hidden)]
    #[must_use]
    pub fn __set_values(&self) -> &[(&'static str, Bind)] {
        self.with_digests()
    }

    /// The value the unsaved row holds for the column (Rails reading an attribute of a
    /// record from `new`); `None` when the shape gives none, or NULL. The first read of a password
    /// digest makes it, on the calling thread.
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        let digest = C::NAME.strip_suffix("_digest").is_some_and(|attribute| {
            M::PASSWORDS
                .iter()
                .any(|name| name.strip_prefix('~') == Some(attribute))
        });
        let values = if digest {
            self.with_digests()
        } else {
            self.values()
        };
        super::graph::NewValues::<M>::of(values).get(column)
    }

    /// The value the unsaved row reads for the column, as Rails reads an attribute of a record
    /// from `new`: the value the shape sets, else the kind a single-table-inheritance model writes, else, for a `NOT NULL` column the database
    /// defaults (`#[column(default)]`), the zero of its type (`0`, `0.0`, `false`, `""`); else
    /// `None`. The schema's literal default is not carried, so a non-zero default reads `None`
    /// here until the row is inserted.
    #[must_use]
    pub fn read<C: crate::model::Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        if let Some(set) = self.get(column) {
            return Some(set);
        }
        if self.values.iter().any(|(name, _)| *name == C::NAME) {
            return None;
        }
        if let Some((column, kind)) = M::__sti_create_default().or_else(M::__sti_default)
            && column == C::NAME
        {
            return <C::Type as SqlType>::from_bind(&kind);
        }
        let info = M::COLUMNS.iter().find(|c| c.name == C::NAME)?;
        if info.nullable || !info.has_default {
            return None;
        }
        let zero = match <C::Type as SqlType>::LOGICAL {
            crate::types::LogicalType::Bool => Bind::Bool(false),
            crate::types::LogicalType::SmallInt => Bind::I16(0),
            crate::types::LogicalType::Integer => Bind::I32(0),
            crate::types::LogicalType::BigInt => Bind::I64(0),
            crate::types::LogicalType::Real => Bind::F32(0.0),
            crate::types::LogicalType::Double => Bind::F64(0.0),
            crate::types::LogicalType::Text => Bind::Text(String::new()),
            _ => return None,
        };
        <C::Type as SqlType>::from_bind(&zero)
    }

    /// Whether the unsaved row passes the model's `#[validate]` rules (Rails `valid?` on a
    /// new record); rules that need a query (`unique`) are not run.
    pub fn validate(&self) -> std::result::Result<(), crate::error::ValidationErrors> {
        super::validate_new::<M>(&self.marked(self.values().to_vec()))
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable> Built<M> {
    /// Insert the row and return it as stored.
    pub async fn create<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        let values = self.marked(Vec::new());
        let mut row = self.into_values();
        row.extend(values);
        super::insert::<M, E>(row, db).await
    }
}

impl<M: Model> NewRow<M> for Built<M> {
    fn __values(self) -> Vec<(&'static str, Bind)> {
        self.into_values()
    }
}

impl<M: Model> PartialRow<M> for Built<M> {
    fn __partial(self) -> Vec<(&'static str, Bind)> {
        self.into_values()
    }
}

// ---- a row created through `record.related(Rel)` ------------------------------------------------

/// What a row created through a query needs besides its own columns.
#[doc(hidden)]
#[derive(Clone)]
pub enum CreateVia {
    /// Nothing.
    Values,
    /// The query is of a relation of an owner that is not saved.
    Unsaved {
        /// The owner's model.
        model: &'static str,
        /// The relation.
        association: &'static str,
    },
    /// The query is of a relation nothing can be written through.
    Readonly,
    /// The row is linked by a join row.
    Join(JoinVia),
}

/// The owner a created row is linked to, and how.
#[doc(hidden)]
#[derive(Clone)]
pub struct JoinVia {
    key: Bind,
    owner: Arc<dyn std::any::Any + Send + Sync>,
    link: LinkFn,
}

impl std::fmt::Debug for CreateVia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Values => f.write_str("Values"),
            Self::Unsaved { .. } => f.write_str("Unsaved"),
            Self::Readonly => f.write_str("Readonly"),
            Self::Join(via) => write!(f, "Join({:?})", via.key),
        }
    }
}

/// Two queries are equal by their statement: how a row is created is no part of it.
impl PartialEq for CreateVia {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Where in the create a [`LinkFn`] is called.
#[derive(Clone, Copy)]
enum LinkStep<'a> {
    /// The row is about to be inserted with these values.
    Before(&'a [(&'static str, Bind)]),
    /// The row, a value of the target, is inserted.
    After(&'a (dyn std::any::Any + Send + Sync)),
}

/// Runs the add callbacks of a relation and writes the join row.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct LinkFn(
    for<'a> fn(&'a JoinVia, LinkStep<'a>, &'a crate::exec::Erased<'a>) -> super::TxFuture<'a>,
);

/// The writers of the relation `R`, when it has any: `LinkOf::<R>::LINK` is the inherent constant
/// where its bounds hold and [`NoLink`]'s otherwise.
#[doc(hidden)]
pub struct LinkOf<R>(PhantomData<R>);

/// See [`LinkOf`].
#[doc(hidden)]
pub trait NoLink {
    /// No writer.
    const LINK: Option<LinkFn> = None;
}
impl<R> NoLink for LinkOf<R> {}

impl<R> LinkOf<R>
where
    R: ThroughJoin,
    R::Via: ThroughSource,
    R::Target: Keyed + Writable,
{
    /// Links through the join model.
    pub const LINK: Option<LinkFn> = Some(LinkFn(link_through::<R>));
}

fn link_through<'a, R>(
    via: &'a JoinVia,
    step: LinkStep<'a>,
    db: &'a crate::exec::Erased<'a>,
) -> super::TxFuture<'a>
where
    R: ThroughJoin,
    R::Target: Keyed + Writable,
{
    Box::pin(async move {
        let (Some(owner), Some(key)) = (
            via.owner.downcast_ref::<R::Source>(),
            R::Key::from_bind(&via.key),
        ) else {
            return Ok(());
        };
        let hops = through_hops::<R>(db.dialect())?;
        match step {
            LinkStep::Before(values) => {
                hooks!(before_add::<R>(
                    owner,
                    super::graph::Member::New(super::graph::NewValues::of(values)),
                    db
                ));
            }
            LinkStep::After(made) => {
                let Some(target) = made.downcast_ref::<R::Target>() else {
                    return Ok(());
                };
                let bind = join_target_bind::<R>(&hops.1, target)?;
                let join = join_values::<R>(&hops.0, &hops.1, &key, bind);
                insert_join::<R, _>(owner, join, db).await?;
                hooks!(after_add::<R>(
                    owner,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
        }
        Ok(())
    })
}

/// The writer of a `has_and_belongs_to_many`.
#[doc(hidden)]
pub struct LinkHabtm<R>(PhantomData<R>);

impl<R> LinkHabtm<R>
where
    R: crate::load::Habtm,
    R::Target: Keyed,
{
    /// Links through the join table.
    pub const LINK: Option<LinkFn> = Some(LinkFn(link_habtm::<R>));
}

fn link_habtm<'a, R>(
    via: &'a JoinVia,
    step: LinkStep<'a>,
    db: &'a crate::exec::Erased<'a>,
) -> super::TxFuture<'a>
where
    R: crate::load::Habtm,
    R::Target: Keyed,
{
    Box::pin(async move {
        let Some(owner) = via.owner.downcast_ref::<R::Source>() else {
            return Ok(());
        };
        match step {
            LinkStep::Before(values) => {
                hooks!(before_add::<R>(
                    owner,
                    super::graph::Member::New(super::graph::NewValues::of(values)),
                    db
                ));
            }
            LinkStep::After(made) => {
                let Some(target) = made.downcast_ref::<R::Target>() else {
                    return Ok(());
                };
                let hops = through_hops::<R>(db.dialect())?;
                habtm_link(&hops, &via.key, vec![target.key().to_bind()], db).await?;
                hooks!(after_add::<R>(
                    owner,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
        }
        Ok(())
    })
}

/// How a row is created through the relation `R` of `owner`.
pub fn create_via<R: Relation>(owner: &R::Source, key: &R::Key) -> CreateVia {
    match R::LINKS {
        Some(link) => CreateVia::Join(JoinVia {
            key: key.to_bind(),
            owner: Arc::new(owner.clone()),
            link,
        }),
        None if R::THROUGH => CreateVia::Readonly,
        None => CreateVia::Values,
    }
}

impl CreateVia {
    const fn refusal(&self, db: crate::error::Dialect) -> Option<Error> {
        match self {
            Self::Unsaved { model, association } => {
                Some(Error::OwnerNotSaved { model, association })
            }
            Self::Readonly => Some(Error::Unsupported {
                feature:
                    "a write through a nested `through`, or one whose source is not a `belongs_to`",
                dialect: db,
            }),
            Self::Values | Self::Join(_) => None,
        }
    }

    /// Whether the values of the query are all a new row takes.
    pub(crate) const fn values_do(&self) -> bool {
        matches!(self, Self::Values)
    }

    /// Why a bulk write through the query is refused: it runs no callbacks and links nothing, so its
    /// rows would belong to no one (Rails raises `ArgumentError` for a `has_many through`).
    pub(crate) fn bulk_refusal(&self) -> Option<Error> {
        match self {
            Self::Values => None,
            Self::Unsaved { model, association } => {
                Some(Error::OwnerNotSaved { model, association })
            }
            Self::Readonly | Self::Join(_) => Some(Error::Configuration(
                "Bulk insert or upsert is currently not supported for has_many through association"
                    .into(),
            )),
        }
    }

    /// Insert `values` as a row of `M` and link it, in one transaction.
    pub(crate) async fn create<M, E>(self, values: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
    where
        M: Writable,
        E: Executor,
    {
        async fn run<M, E>(values: Vec<(&'static str, Bind)>, via: &JoinVia, db: &E) -> Result<M>
        where
            M: Writable,
            E: Executor,
        {
            (via.link.0)(
                via,
                LinkStep::Before(&values),
                &crate::exec::Erased::new(db),
            )
            .await?;
            let made = super::insert_given_in::<M, E>(values, db).await?;
            (via.link.0)(via, LinkStep::After(&made), &crate::exec::Erased::new(db)).await?;
            Ok(made)
        }
        if let Some(refusal) = self.refusal(db.dialect()) {
            return Err(refusal);
        }
        let Self::Join(via) = self else {
            return super::insert_given_in::<M, E>(values, db).await;
        };
        let values = settled::<M, _>(values).await?;
        in_tx!(db, run::<M, _>; values, &via)
    }
}

/// A relation that can write: it names the proxy `record.assoc(Rel)` answers.
#[doc(hidden)]
pub trait Assoc: Relation {
    /// The proxy of this kind of relation.
    type Proxy<'a>: Strictly;
    /// Make the proxy for `owner`.
    #[doc(hidden)]
    fn __proxy(owner: &Self::Source) -> Self::Proxy<'_>;
}

/// A proxy that knows whether its owner is strict-loading (Rails `owner.strict_loading?`): what loads the
/// target of a strict owner is refused, as `record.related(..)` is.
#[doc(hidden)]
pub trait Strictly: Sized {
    /// The proxy of an owner that is `strict` or not.
    #[must_use]
    fn strictly(self, strict: bool) -> Self;
}

macro_rules! strictly {
    ($proxy:ident) => {
        impl<R: Relation> Strictly for $proxy<'_, R> {
            fn strictly(mut self, strict: bool) -> Self {
                self.strict = strict;
                self
            }
        }

        impl<R: Relation> $proxy<'_, R> {
            /// `Error::StrictLoading` when the target may not be loaded (Rails `find_target`).
            #[allow(dead_code, reason = "not every proxy loads")]
            #[allow(
                clippy::trivially_copy_pass_by_ref,
                reason = "the same for every proxy"
            )]
            fn may_load<E: Executor>(&self, db: &E) -> Result<()> {
                refuse_lazy::<R, E>(crate::model::refuses_lazy::<R>(self.strict), db)
            }
        }
    };
}

/// The error of a read of `R` that strict loading refuses, or the report of it when violations are only logged.
fn refuse_lazy<R: Relation, E: Executor>(refused: bool, db: &E) -> Result<()> {
    if !refused {
        return Ok(());
    }
    let mut ast = SelectAst::new(<R::Target as Model>::TABLE, Vec::new());
    ast.strict_violation = Some((
        <R::Source as Model>::NAME,
        R::NAME,
        <R::Target as Model>::NAME,
    ));
    crate::render::select(&crate::exec::strict_checked(&ast, db), db.dialect()).map(drop)
}

/// A `has_one` / `has_many` over one link, with its `dependent` option.
#[doc(hidden)]
pub trait Owns: Relation {
    /// The relation's `dependent`, when it has one.
    const DEPENDENT: Option<Dependent>;
}

/// A `source` a `has_one` / `has_many … through` can write through: a `belongs_to` of the
/// join model (or a polymorphic one with `source_type`) or a `through` of its own (a nested
/// through, whose writers answer `Error::Unsupported` at run time). Rails raises
/// `HasManyThroughCantAssociateThroughHasOneOrManyReflection` (`HasOneThrough…`) for a
/// `has_many` / `has_one` source and `…NestedAssociationsAreReadonly` for a `source` that is
/// itself a `through`; here the writers (`push`, `create`, `replace`, `delete`, `clear`, `set`
/// ..) are bounded by it, so they do not compile for a `has_many` / `has_one` source.
/// Emitted by `#[model]` next to [`Parent`](crate::write::Parent).
#[doc(hidden)]
pub trait ThroughSource {}

/// The source of a polymorphic `source_type` through, the reference `F` of the join model: always
/// writable.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct MorphVia<F>(std::marker::PhantomData<fn() -> F>);
impl<F> ThroughSource for MorphVia<F> {}

/// The `#[polymorphic]` reference a model declares under a name, found as [`RelOf`] finds a relation.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "the `source` of a `through` relation with `source_type` is not a `#[polymorphic]` field of `{Self}`"
)]
pub trait MorphOf<const NAME: u64>: Model {
    /// The reference.
    type Field: crate::model::Morph<Model = Self>;
}

/// The relation a model declares under a name, found by the name's hash (a `through` names
/// the type of its `source` relation with it). Emitted by `#[model]` for each relation.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "the `source` of a `through` relation is not a relation of `{Self}`",
    label = "`through` names a relation of the join model with `source = ..`; a `#[polymorphic]` field needs `source_type`",
    note = "a `has_many ... through` looks for `source` (default: the singular relation name) on the join model"
)]
pub trait RelOf<const NAME: u64>: Model {
    /// The relation's type.
    type Rel: Relation;
}

/// A `has_one` / `has_many … through` over one plain link to a join model.
#[doc(hidden)]
pub trait ThroughJoin: Relation {
    /// The `source` relation on the join model, which decides whether writers exist
    /// ([`ThroughSource`]).
    #[doc(hidden)]
    type Via;
    /// The join model.
    type Join: Joined;
    /// The relation that leads to the join model (`has_many :pet_treasures`): its add
    /// callbacks run on the join row a through attach writes.
    #[doc(hidden)]
    type JoinRel: Relation<Source = Self::Source, Target = Self::Join>;
    /// The name of the relation that leads to the join model (`categorizations`).
    #[doc(hidden)]
    const JOIN_NAME: &'static str;
    /// The name of the `source` relation on the join model (`category`); empty for a polymorphic `source_type` through.
    #[doc(hidden)]
    const SOURCE_NAME: &'static str = "";
    /// The relation's `dependent`, when it has one.
    const DEPENDENT: Option<Dependent>;
    /// The owner's count column (`counter_cache = col` on the relation): an unlink with a
    /// `dependent` of `delete` (destroy) or `nullify` takes the rows it removed off it.
    #[doc(hidden)]
    #[must_use]
    fn counter() -> Option<&'static str> {
        None
    }
}

/// Hooks of a join model that has no primary key (`#[model(primary_key = none, join_hooks)]`), whose rows an association removes by their
/// column values: Rails' `after_destroy` of `LessonStudent`. A keyed join model has the whole `Callbacks` chain.
pub trait JoinHooks: Sized {
    /// Run after the association took `self` out of the join.
    fn after_destroy(&self) -> Result<()> {
        Ok(())
    }
}

/// A model that can be the join of a `has_many … through`. Emitted by `#[model]`.
#[doc(hidden)]
pub trait Joined: Model + Writable {
    /// How its rows are written: [`KeyedRows`], [`UnkeyedRows`] or [`HookedRows`].
    type Rows: JoinRows<Self>;
}

/// How the rows of a join are taken out and pointed elsewhere. Its functions are written here
/// for every model, so a model says only which of them is its own.
#[doc(hidden)]
pub trait JoinRows<M> {
    /// Take `rows` out of the join the way `how` says.
    fn remove<E: Executor>(
        rows: &[M],
        columns: &[&'static str],
        how: Option<Dependent>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<()>> + Send;

    /// Point `row` at another target: set the link columns `sets` (one pair, or one per
    /// component of a composite link).
    fn retarget<E: Executor>(
        row: &M,
        sets: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<M>> + Send;
}

/// A join with a key: its rows go one by one, with hooks, and a new target is one `UPDATE`.
#[doc(hidden)]
pub struct KeyedRows;

/// A join without a key: its rows go by their column values.
#[doc(hidden)]
pub struct UnkeyedRows;

/// [`UnkeyedRows`] of a model with [`JoinHooks`].
#[doc(hidden)]
pub struct HookedRows;

impl<M: Keyed + Writable> JoinRows<M> for KeyedRows {
    fn remove<E: Executor>(
        rows: &[M],
        columns: &[&'static str],
        how: Option<Dependent>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        remove_keyed_rows::<M, E>(rows, columns, how, db)
    }

    async fn retarget<E: Executor>(row: &M, sets: Vec<(&'static str, Bind)>, db: &E) -> Result<M> {
        write_columns::<M, E>(row, sets, false, false, db).await
    }
}

impl<M: Model + Writable> JoinRows<M> for UnkeyedRows {
    fn remove<E: Executor>(
        rows: &[M],
        _columns: &[&'static str],
        _how: Option<Dependent>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        remove_unkeyed_rows::<M, E>(rows, db)
    }

    fn retarget<E: Executor>(
        row: &M,
        sets: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<M>> + Send {
        retarget_unkeyed_row::<M, E>(row, sets, db)
    }
}

impl<M: JoinHooks + Writable> JoinRows<M> for HookedRows {
    async fn remove<E: Executor>(
        rows: &[M],
        _columns: &[&'static str],
        _how: Option<Dependent>,
        db: &E,
    ) -> Result<()> {
        remove_unkeyed_rows::<M, E>(rows, db).await?;
        for row in rows {
            M::after_destroy(row)?;
        }
        Ok(())
    }

    fn retarget<E: Executor>(
        row: &M,
        sets: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<M>> + Send {
        retarget_unkeyed_row::<M, E>(row, sets, db)
    }
}

/// [`JoinRows::retarget`] for a keyless join: the row goes and its replacement comes.
async fn retarget_unkeyed_row<M: Model + Writable, E: Executor>(
    row: &M,
    sets: Vec<(&'static str, Bind)>,
    db: &E,
) -> Result<M> {
    crate::facts::facts::<M>().writable(sets.iter().map(|(name, _)| *name))?;
    remove_unkeyed_rows::<M, E>(std::slice::from_ref(row), db).await?;
    let mut values: Vec<(&'static str, Bind)> = M::COLUMNS
        .iter()
        .map(|c| c.name)
        .zip(row.__binds())
        .collect();
    for (name, bind) in &mut values {
        if let Some((_, value)) = sets.iter().find(|(column, _)| column == name) {
            *bind = value.clone();
        }
    }
    insert_in::<M, E>(values, db).await
}

/// [`JoinRows::remove`] for a keyless join: each row is deleted by its column values.
async fn remove_unkeyed_rows<M: Model + Writable, E: Executor>(rows: &[M], db: &E) -> Result<()> {
    for row in rows {
        let mut filter: Option<Node> = None;
        for (info, bind) in M::COLUMNS.iter().zip(row.__binds()) {
            let column = Node::column(M::TABLE, info.name);
            let condition = if matches!(bind, Bind::Null(_)) {
                Node::IsNull(Box::new(column))
            } else {
                column.binary(BinOp::Eq, Node::Bind(bind))
            };
            filter = Some(match filter {
                Some(previous) => previous.and(condition),
                None => condition,
            });
        }
        let ast = DeleteAst {
            table: M::TABLE,
            filter,
        };
        db.__execute(crate::render::delete(&ast, db.dialect())?)
            .await?;
    }
    Ok(())
}

// ---- shared helpers ---------------------------------------------------------------------------

/// A child link [`cascade_values`] rewrites, with the `SET` that moves the child's lock version.
#[derive(Clone, Debug)]
pub(super) struct KeyCascade {
    hop: Hop,
    lock: Option<(&'static str, Node)>,
}

impl KeyCascade {
    pub(super) fn of<R: Relation>() -> Self {
        Self {
            hop: one_hop::<R>(),
            lock: super::lock_moved(crate::facts::facts::<R::Target>()),
        }
    }
}

/// The values `owner` has in the columns its children link to.
pub(super) fn link_keys<R: Relation>(owner: &R::Source) -> Vec<Option<Bind>> {
    one_hop::<R>()
        .source_cols()
        .into_iter()
        .map(|column| crate::model::bind_of(owner, column))
        .collect()
}

/// `value` in the integer width of `held`: a child's key column may be narrower than its owner's.
/// One that does not fit is left as it is, and the row's `UPDATE` has refused it already.
fn sized_as(held: &Bind, value: &Bind) -> Bind {
    use crate::types::LogicalType as L;
    let wide = match value {
        Bind::I16(v) => i64::from(*v),
        Bind::I32(v) => i64::from(*v),
        Bind::I64(v) => *v,
        _ => return value.clone(),
    };
    match held {
        Bind::I16(_) | Bind::Null(L::SmallInt) => i16::try_from(wide).ok().map(Bind::I16),
        Bind::I32(_) | Bind::Null(L::Integer) => i32::try_from(wide).ok().map(Bind::I32),
        Bind::I64(_) | Bind::Null(L::BigInt) => Some(Bind::I64(wide)),
        _ => None,
    }
    .unwrap_or_else(|| value.clone())
}

/// What [`cascade`] wrote to the rows of `children`, in memory: `new` in the link columns of each
/// that holds `old`, and the next lock version.
pub(super) fn carry_keys<'c, R>(
    old: &[Option<Bind>],
    new: &[Option<Bind>],
    children: impl IntoIterator<Item = &'c mut R::Target>,
) where
    R: Relation,
    R::Target: Writable + 'c,
{
    if old == new {
        return;
    }
    let columns = one_hop::<R>().to_cols();
    for child in children {
        let linked = columns.iter().zip(old).all(|(column, old)| {
            let held = crate::model::bind_of(child, column);
            matches!((&held, old), (Some(held), Some(old))
                if !matches!(old, Bind::Null(_)) && key_text(held) == key_text(old))
        });
        if !linked {
            continue;
        }
        for (column, new) in columns.iter().zip(new) {
            if let Some(new) = new
                && let Some(held) = crate::model::bind_of(child, column)
            {
                child.__set_bind(column, &sized_as(&held, new));
            }
        }
        if let Some(column) = <R::Target as Model>::LOCK_VERSION
            && let Some(held) = crate::model::bind_of(child, column)
            && let Some(next) = super::bumped_value(&held)
        {
            child.__set_bind(column, &next);
        }
    }
}

/// The values of the link's columns `before` and `after` the write that changed them
/// (`Changes::cascade`).
pub(super) fn cascade_keys(
    model: &crate::facts::Facts,
    cascade: &KeyCascade,
    before: &dyn Fn(usize) -> Option<Bind>,
    after: &dyn Fn(usize) -> Option<Bind>,
) -> Vec<(Option<Bind>, Option<Bind>)> {
    cascade
        .hop
        .source_cols()
        .iter()
        .map(|column| {
            let at = crate::model::column_index(model.columns, column);
            (at.and_then(before), at.and_then(after))
        })
        .collect()
}

/// `UPDATE table SET to = <new> WHERE to = <old>` for the link columns the owner's write
/// changed, from their [`cascade_keys`].
pub(super) fn cascade_values<'a>(
    keys: Vec<(Option<Bind>, Option<Bind>)>,
    to: &'a KeyCascade,
    db: &'a crate::exec::Erased<'_>,
) -> super::TxFuture<'a> {
    Box::pin(cascade(keys, to, db))
}

async fn cascade(
    keys: Vec<(Option<Bind>, Option<Bind>)>,
    KeyCascade { hop, lock }: &KeyCascade,
    db: &crate::exec::Erased<'_>,
) -> Result<()> {
    let (table, to) = (hop.to_table, hop.to_cols());
    let mut sets = Vec::new();
    let mut filter: Option<Node> = None;
    let mut moved = false;
    for (values, t) in keys.into_iter().zip(&to) {
        let (Some(old), Some(new)) = values else {
            continue;
        };
        if matches!(old, Bind::Null(_)) {
            // A NULL old key links no child: `fk IS NULL` would rewrite every orphan.
            return Ok(());
        }
        moved |= old != new;
        sets.push((*t, Node::Bind(new)));
        let condition = Node::column(table, t).binary(BinOp::Eq, Node::Bind(old));
        filter = Some(match filter {
            Some(previous) => previous.and(condition),
            None => condition,
        });
    }
    if !moved {
        return Ok(());
    }
    if let Some((extra_table, column, stored)) = hop.extra
        && extra_table == table
    {
        let kind = Node::column(table, column)
            .binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned())));
        filter = filter.map(|f| f.and(kind));
    }
    if let Some(scope) = hop.scope.filter.clone() {
        filter = filter.map(|f| f.and(scope));
    }
    sets.extend(lock.clone());
    let ast = crate::ast::UpdateAst {
        table,
        sets,
        filter,
        returning: Vec::new(),
    };
    db.__execute(crate::render::update(&ast, db.dialect())?)
        .await?;
    Ok(())
}

/// The columns a `nullify` of the rows `hop` reaches clears: the key, and for a polymorphic
/// `has_many as:` the type column too (an optional `#[polymorphic]` on the target).
pub fn nullify_sets<M: Model>(hop: &Hop) -> Vec<(&'static str, Bind)> {
    let mut sets: Vec<(&'static str, Bind)> = hop
        .to_cols()
        .into_iter()
        .map(|column| (column, null_bind(crate::facts::facts::<M>(), column)))
        .collect();
    if let Some((table, column, _)) = hop.extra
        && table == hop.to_table
    {
        sets.push((column, Bind::Null(LogicalType::Text)));
    }
    sets
}

pub(super) fn null_bind(model: &crate::facts::Facts, column: &'static str) -> Bind {
    Bind::Null(
        crate::model::column_info(model.columns, column).map_or(LogicalType::BigInt, |c| c.logical),
    )
}

/// Whether creating an `M` is one statement: no callback or query rule needs a transaction around it.
const fn one_statement<M: Model>() -> bool {
    !<M::Write as crate::exec::WriteKind>::MULTI && !M::QUERY_RULES
}

pub(super) fn link_values<R: Relation>(hop: &Hop, key: &R::Key) -> Vec<(&'static str, Bind)> {
    let mut values = hop.to_sets(key.to_bind());
    if let Some((_, type_column, stored)) = hop.extra {
        values.push((type_column, Bind::Text(stored.to_owned())));
    }
    values
}

/// The values a new target starts with from the relation's own scope (Rails
/// `association.scope.scope_for_create`): the equality conditions of the link's scope and of the
/// target's default scope, e.g. `belongs_to :bob_firm, -> { where name: "Bob" }` starts a firm
/// named Bob. A column the new row already has is left alone.
pub(super) fn scope_defaults<R: Relation>() -> Vec<(&'static str, Bind)> {
    let (chain, _) = crate::load::chain_select::<R>(Vec::new());
    chain
        .filter
        .map(crate::write::equalities::<R::Target>)
        .unwrap_or_default()
}

/// `values` plus the scope defaults of columns it does not set.
pub(super) fn with_scope_defaults<R: Relation>(
    mut values: Vec<(&'static str, Bind)>,
) -> Vec<(&'static str, Bind)> {
    for (column, bind) in scope_defaults::<R>() {
        if !values.iter().any(|(name, _)| *name == column) {
            values.push((column, bind));
        }
    }
    values
}

#[allow(clippy::expect_used, reason = "macros emit at least one hop")]
pub(super) fn one_hop<R: Relation>() -> Hop {
    R::hops().into_iter().next().expect("a relation has a link") // reason: the relation macros emit at least one hop
}

/// The owner's columns that make up the link of `R`: its foreign key and, for a polymorphic
/// `belongs_to`, the type column (what Rails' `parent_changed?` reads).
pub(super) fn link_columns<R: Relation>() -> Vec<&'static str> {
    let hop = one_hop::<R>();
    let mut columns = hop.source_cols();
    if let Some((_, type_column, _)) = hop.extra {
        columns.push(type_column);
    }
    columns
}

/// Whether a write changed the link of `R` (Rails `parent_previously_changed?`).
pub fn link_changed<R: Relation>(columns: &[&'static str]) -> bool {
    let link = link_columns::<R>();
    columns.iter().any(|c| link.contains(c))
}

/// `lift`: Rails does this write with `update_all`, which writes a `#[column(readonly)]` column too.
pub(super) async fn write_columns<M, E>(
    record: &M,
    sets: Vec<(&'static str, Bind)>,
    skip_validation: bool,
    lift: bool,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor,
{
    let mut changes = Changes::<M, OneRow>::for_record(record.clone());
    changes.lift_readonly = lift;
    for (column, bind) in sets {
        changes = changes.put_node(column, Node::Bind(bind));
    }
    if skip_validation {
        changes = changes.skip_validation();
    }
    changes.update_in(db, false).await.map(|(record, _)| record)
}

/// The rows of `R` that `owner` reaches, as `related` reads them (a limit and a scope that takes
/// the owner apply), restricted to `only` keys when given.
fn member_query<R>(
    owner: &R::Source,
    key: &R::Key,
    only: Option<&[<R::Target as Keyed>::Key]>,
) -> SelectAst
where
    R: Relation,
    R::Target: Keyed,
{
    let mut ast = members_of::<R>(owner, key).into_ast();
    if let Some(keys) = only {
        ast.and_filter(crate::model::keys_filter::<R::Target>(keys.iter()));
    }
    ast
}

/// The records of [`member_query`], each once.
async fn members<R, E>(
    owner: &R::Source,
    key: &R::Key,
    only: Option<&[<R::Target as Keyed>::Key]>,
    db: &E,
) -> Result<Vec<R::Target>>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    if only.is_some_and(<[_]>::is_empty) {
        return Ok(Vec::new());
    }
    let ast = member_query::<R>(owner, key, only);
    let joined = !ast.joins.is_empty() || !ast.raw_joins.is_empty();
    let mut rows = fetch_models::<R::Target, E>(ast, db).await?;
    if joined {
        let mut seen = HashSet::new();
        rows.retain(|row| seen.insert(bkey(&row.key().to_bind())));
    }
    Ok(rows)
}

/// The record a `has_one` holds: the first one its scope reaches (Rails `load_target`). The
/// owner's other rows are not the association's to remove. `but` is a row this call just made: it
/// is not the one held, unless the scope's own order puts it first.
async fn held_one<R, E>(
    owner: &R::Source,
    key: &R::Key,
    but: Option<&<R::Target as Keyed>::Key>,
    db: &E,
) -> Result<Vec<R::Target>>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    let mut ast = member_query::<R>(owner, key, None);
    if let Some(but) = but.filter(|_| ast.order.is_empty()) {
        ast.and_filter(crate::model::keys_filter::<R::Target>([but]).negate());
    }
    crate::query::only_first(crate::facts::facts::<R::Target>(), &mut ast);
    let mut rows = fetch_models::<R::Target, E>(ast, db).await?;
    rows.retain(|row| Some(&row.key()) != but);
    Ok(rows)
}

/// `DELETE FROM table WHERE key = ?`: no hooks, no dependents (Rails `delete`).
/// The rows of `ids` in the order given, a repeated id giving its row again (Rails
/// `collection_singular_ids=` maps every id to its record: `ids.map { |id| records[id] }`);
/// `NotFound` when one is missing.
pub(super) async fn rows_for_ids<M: Keyed, E: Executor>(
    ids: Vec<M::Key>,
    db: &E,
) -> Result<Vec<M>> {
    let found = M::__in_find_present(ids.clone(), db).await?;
    let by_key: std::collections::HashMap<M::Key, M> =
        found.into_iter().map(|r| (r.key(), r)).collect();
    let absent = ids.iter().filter(|id| !by_key.contains_key(id));
    let missing: Vec<Bind> = absent.map(SqlType::to_bind).collect();
    if !missing.is_empty() {
        let asked: Vec<Bind> = ids.iter().map(SqlType::to_bind).collect();
        return Err(crate::model::values_missing(
            M::NAME,
            M::KEY_COLUMNS.to_vec(),
            &asked,
            asked.len() - missing.len(),
            &missing,
            None,
        ));
    }
    Ok(ids.iter().filter_map(|k| by_key.get(k).cloned()).collect())
}

/// `rows` with each one once: a child has one owner, so a `has_many` holds it once.
fn each_once<M: Keyed>(mut rows: Vec<M>) -> Vec<M> {
    let mut seen = std::collections::HashSet::with_capacity(rows.len());
    rows.retain(|row| seen.insert(row.key()));
    rows
}

/// One `DELETE` by key alone: a collection takes a row out with `delete_all` (Rails
/// `delete_records`), whatever version of it the caller holds.
async fn delete_by_key<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<u64> {
    let mut query = SelectAst::new(M::TABLE, Vec::new());
    query.filter = Some(key_filter::<M>(&record.key()));
    crate::write::delete_matching::<M, E>(query, db).await
}

/// Take `children` out of the association the way `dependent` says: `Delete` destroys each
/// (hooks and dependents run), `DeleteAll` deletes the rows, anything else clears the
/// foreign key (Rails' default for a `has_many`, `nullify`).
/// `by_association` is Rails' `destroyed_by_association`: a `has_one` removal sets it
/// (`has_one_association.rb` `remove_target!`), a `has_many` collection operation does not (only the
/// owner's own `dependent: :destroy` does, `has_many_association.rb` `handle_dependency`).
/// Take the old `has_one` target out for an assignment: nullified through a validated save, as
/// Rails' `remove_target!` does, so an invalid old record stops the swap (`RecordNotSaved`).
async fn release_old_one<R, E>(hop: &Hop, old: &[R::Target], db: &E) -> Result<()>
where
    R: Owns,
    R::Target: Keyed + Writable,
    E: Executor,
{
    if matches!(R::DEPENDENT, Some(Dependent::Delete | Dependent::DeleteAll)) {
        return remove_children::<R, E>(hop, old, R::DEPENDENT, true, db).await;
    }
    for child in old {
        let sets = nullify_sets::<R::Target>(hop);
        write_columns::<R::Target, E>(child, sets, false, false, db)
            .await
            .map_err(|e| match e {
                Error::Validation(errors) => Error::HasOneNotSaved {
                    association: R::NAME,
                    existing: true,
                    errors: Box::new(errors),
                },
                e => e,
            })?;
    }
    Ok(())
}

/// Take the record the owner's `has_one` holds out for another one, unless its key is `keep`.
/// How many left.
pub(super) async fn release_old_targets<R, E>(
    owner: &R::Source,
    key: &R::Key,
    keep: Option<&<R::Target as Keyed>::Key>,
    db: &E,
) -> Result<usize>
where
    R: Owns,
    R::Target: Keyed + Writable,
    E: Executor,
{
    let mut old = held_one::<R, E>(owner, key, None, db).await?;
    old.retain(|child| Some(&child.key()) != keep);
    release_old_one::<R, E>(&one_hop::<R>(), &old, db).await?;
    Ok(old.len())
}

async fn remove_children<R, E>(
    hop: &Hop,
    children: &[R::Target],
    how: Option<Dependent>,
    by_association: bool,
    db: &E,
) -> Result<()>
where
    R: Relation,
    R::Target: Keyed + Writable,
    E: Executor,
{
    for child in children {
        match how {
            Some(Dependent::Delete) => {
                if by_association {
                    crate::write::delete_record_by_association::<R::Target, E>(child, db).await?;
                } else {
                    crate::write::delete_record::<R::Target, E>(child, db).await?;
                }
            }
            Some(Dependent::DeleteAll) => {
                // Rails: `target.delete` for a `has_one`, `delete_all` for a collection.
                let gone = if by_association {
                    crate::write::delete_row::<R::Target, E>(child, db).await?
                } else {
                    delete_by_key::<R::Target, E>(child, db).await?
                };
                if <R::Target as Model>::COUNTS && gone > 0 {
                    child.__count_parents(None, -1, false, db).await?;
                }
            }
            _ => {
                let sets = nullify_sets::<R::Target>(hop);
                write_columns::<R::Target, E>(child, sets, true, !by_association, db).await?;
            }
        }
    }
    Ok(())
}

/// The count columns a child keeps on the owner that move when children leave without their callbacks. Rails moves the
/// association's own column alone (`reflection.counter_cache_column`): the one the relation names, else
/// `<association>_count`. With neither, every column the child keeps moves here, where Rails leaves them too high.
fn left_counters<R: Relation>() -> Vec<&'static str> {
    if owner_counter::<R>().is_some() {
        return Vec::new();
    }
    let mut kept = moved_counters::<R>();
    let own =
        R::COUNTER_CACHE.map_or_else(|| format!("{}_count", R::NAME), |c| c.name().to_owned());
    if R::COUNTER_CACHE.is_some() || kept.iter().any(|column| *column == own) {
        kept.retain(|column| *column == own);
    }
    kept
}

/// Whether the rows of `R`'s target count on nothing but `R`'s owner, so that one `UPDATE` moves every count when
/// rows go by one statement.
fn counts_on_owner_alone<R: Relation>() -> bool {
    let link = one_hop::<R>().to_cols();
    <R::Target as Model>::__counted_parents()
        .iter()
        .all(|c| c.table == <R::Source as Model>::TABLE && c.link == link)
}

/// Let members of `owner`'s collection go by one statement over the association's scope, as Rails' `delete_records` does:
/// a `DELETE`, or an `update_all` that clears their link. No callback runs, no timestamp moves and no parent is touched; a
/// lock version moves up, and the count a child keeps on this owner moves down (the relation's own is the caller's).
/// Answers how many rows it wrote.
async fn release_members<R, E>(
    owner: &R::Source,
    key: &R::Key,
    only: Option<&[<R::Target as Keyed>::Key]>,
    how: Dependent,
    db: &E,
) -> Result<u64>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
    E: Executor,
{
    // Rails' `where(id: [..])`: `=` for one key, `IN` for several.
    let ast = match only {
        Some([one]) => {
            let mut ast = member_query::<R>(owner, key, None);
            ast.and_filter(key_filter::<R::Target>(one));
            ast
        }
        only => member_query::<R>(owner, key, only),
    };
    let ast = ungrouped(ast);
    let n = if how == Dependent::DeleteAll {
        crate::write::delete_matching::<R::Target, E>(ast, db).await?
    } else {
        let sets = nullify_sets::<R::Target>(&one_hop::<R>());
        clear_columns::<R::Target, E>(ast, sets, db).await?
    };
    if n > 0 {
        let by = -i64::try_from(n).unwrap_or(i64::MAX);
        for column in left_counters::<R>() {
            super::counters::bump::<R::Source, E>(column, by, &owner.key(), db).await?;
        }
    }
    Ok(n)
}

/// `update_all` of `sets` on the rows of `ast`.
async fn clear_columns<M: Model, E: Executor>(
    ast: SelectAst,
    sets: Vec<(&'static str, Bind)>,
    db: &E,
) -> Result<u64> {
    let model = crate::facts::facts::<M>();
    let mut sets: Vec<_> = sets
        .into_iter()
        .map(|(column, bind)| (column, Node::Bind(bind)))
        .collect();
    sets.extend(super::lock_moved(model));
    let statement = crate::render::update(
        &UpdateAst {
            table: M::TABLE,
            sets,
            filter: super::bulk_filter(model, ast, "update_all", db.dialect())?,
            returning: Vec::new(),
        },
        db.dialect(),
    )?
    .labelled(M::NAME, crate::ast::StatementKind::UpdateAll);
    db.__execute(statement).await
}

/// The owner's count column a `has_many(.., counter_cache = col)` keeps by itself (Rails
/// `has_many_association.rb` `update_counter`): `None` when the relation names none, is
/// `active = false`, or the child's own `belongs_to` counter already moves that column
/// (`inverse_updates_counter_cache?`), which would count each row twice.
fn owner_counter<R: Relation>() -> Option<&'static str> {
    let column = R::COUNTER_CACHE.filter(|_| R::COUNTER_ACTIVE)?;
    let moved = <R::Target as Model>::__counted_parents()
        .iter()
        .any(|counted| counted.table == column.table() && counted.column == column.name());
    (!moved).then(|| column.name())
}

/// The count columns of the owner that a child of `R` moves when it joins or leaves: those the
/// child's own `belongs_to` keeps over the columns that link it to the owner, and the relation's
/// own ([`owner_counter`]).
pub(super) fn moved_counters<R: Relation>() -> Vec<&'static str> {
    let mut columns: Vec<&'static str> = Vec::new();
    if <R::Target as Model>::COUNTS {
        let link = one_hop::<R>().to_cols();
        let counted = <R::Target as Model>::__counted_parents();
        columns.extend(
            counted
                .iter()
                .filter(|c| c.table == <R::Source as Model>::TABLE && c.link == link)
                .map(|c| c.column),
        );
    }
    columns.extend(owner_counter::<R>());
    // A `#[polymorphic]` reference to several models of one table names its column for each.
    let mut seen = HashSet::new();
    columns.retain(|column| seen.insert(*column));
    columns
}

/// Whether `child` already carries the link `sets` would write.
pub(super) fn is_linked<T: Model>(child: &T, sets: &[(&'static str, Bind)]) -> bool {
    let model = crate::facts::facts::<T>();
    sets.iter().all(|(column, bind)| {
        crate::model::bind_of(child, column)
            .is_some_and(|was| super::same_value(model, column, &was, bind))
    })
}

/// The writes sent through a collection proxy whose relation has an active `counter_cache`: the
/// count the owner holds in memory is from before them. Shared by a proxy, its clones and the
/// collections made from it; empty for a relation without a counter.
#[derive(Clone, Default)]
struct Moves(Option<Arc<AtomicU64>>);

impl Moves {
    /// More than any number of single rows a [`Collection`] is told about.
    const UNKNOWN: u64 = 1 << 32;

    fn of<R: Relation>() -> Self {
        Self((R::COUNTER_CACHE.is_some() && R::COUNTER_ACTIVE).then(Arc::default))
    }

    /// `rows` children are about to join or leave, one by one. Noted before the write, so that one
    /// that fails or is dropped half-way counts too.
    fn note(&self, rows: usize) {
        if let Some(moves) = &self.0 {
            moves.fetch_add(rows as u64, Ordering::Relaxed);
        }
    }

    /// A write that joins or removes a number of children not known here.
    fn lose(&self) {
        if let Some(moves) = &self.0 {
            moves.fetch_add(Self::UNKNOWN, Ordering::Relaxed);
        }
    }

    fn seen(&self) -> u64 {
        self.0.as_ref().map_or(0, |m| m.load(Ordering::Relaxed))
    }
}

/// The rows of `R` as a query, the parts of its scope that take one owner (`limit`, `offset`, an
/// owner argument) included.
fn owned_query<R: Relation>(owner: &R::Source, key: &R::Key) -> Query<R::Target> {
    members_of::<R>(owner, key).created_via(create_via::<R>(owner, key))
}

/// How many children the owner's counter says it has (Rails `has_active_cached_counter?` and
/// `owner.read_attribute(counter_cache_column).to_i`): NULL is 0. `None` when the relation declares
/// no active `counter_cache`, or the owner was read without the column.
fn cached_count<R: Relation>(owner: &R::Source) -> Option<i64> {
    let column = R::COUNTER_CACHE.filter(|_| R::COUNTER_ACTIVE)?;
    match crate::model::bind_of(owner, column.name())? {
        Bind::Null(_) => Some(0),
        Bind::I16(n) => Some(i64::from(n)),
        Bind::I32(n) => Some(i64::from(n)),
        Bind::I64(n) => Some(n),
        _ => None,
    }
}

/// A counter is not above the relation's own `limit` (Rails `[limit_value, count].compact.min`).
fn within_limit(count: i64, limit: Option<u64>) -> i64 {
    limit
        .and_then(|limit| i64::try_from(limit).ok())
        .map_or(count, |limit| count.min(limit))
}

/// Move the owner's counter of a `has_many` by `by` rows (see [`owner_counter`]).
pub(super) async fn move_owner_counter<R, E>(owner: &R::Source, by: i64, db: &E) -> Result<()>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
    E: Executor,
{
    if let (Some(column), true) = (owner_counter::<R>(), by != 0) {
        let key = owner.key();
        super::counters::bump::<R::Source, E>(column, by, &key, db).await?;
    }
    Ok(())
}

/// Report a deprecated association's method (`create_deprecated_bulb`, `deprecated_tire_ids=`).
fn report_method<R: Relation, E: Executor>(db: &E, kind: crate::ast::MethodKind) -> Result<()> {
    db.__report(&crate::load::uses_of_type::<R>(
        crate::ast::UseContext::Method(kind),
    ))
}

// ---- has_many ---------------------------------------------------------------------------------

/// A member of a collection's target: a stored row, or a new record built into it.
pub enum TargetMember<'a, M: Model> {
    /// A row the database has.
    Stored(&'a M),
    /// A record built into the target and not saved.
    Built(&'a Built<M>),
}

/// What `record.assoc(Rel)` answers for a `has_many` over one link.
///
/// `size`, `is_empty`, `any` and `has_none` read the owner's `counter_cache` column until something
/// is written through this proxy or a clone of it, and count the rows from then on: the owner is a
/// value, so its column does not move. Another `owner.assoc(..)` reads the column again; `reload`
/// the owner after a write.
pub struct HasManyOf<'a, R: Relation> {
    owner: &'a R::Source,
    moves: Moves,
    /// Whether the owner is strict-loading.
    strict: bool,
}

strictly!(HasManyOf);

impl<R: Relation> Clone for HasManyOf<'_, R> {
    fn clone(&self) -> Self {
        Self {
            owner: self.owner,
            moves: self.moves.clone(),
            strict: self.strict,
        }
    }
}

/// Rails compares two association objects by identity: the same association of the same owner.
impl<R: Relation> PartialEq for HasManyOf<'_, R> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.owner, other.owner)
    }
}

/// A `has_many` proxy narrowed by a scope (`post.comments.where(..)`): it still knows the
/// association it came from (`proxy_association`).
pub struct ScopedMany<'a, R: Relation> {
    proxy: HasManyOf<'a, R>,
    query: Query<R::Target>,
}

impl<'a, R: Relation> ScopedMany<'a, R> {
    /// The narrowed query.
    #[must_use]
    pub fn into_query(self) -> Query<R::Target> {
        self.query
    }

    /// Rails `proxy_association`: the association this scope came from.
    #[must_use]
    pub fn proxy_association(&self) -> HasManyOf<'a, R> {
        self.proxy.clone()
    }
}

impl<'a, R: Relation> HasManyOf<'a, R>
where
    R::Target: Keyed,
{
    /// `post.comments.where(..)`: the collection narrowed by `narrow`; it keeps its association.
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub fn scoped(
        self,
        narrow: impl FnOnce(Query<R::Target>) -> Query<R::Target>,
    ) -> ScopedMany<'a, R> {
        let key = R::source_key(self.owner).expect("an owner has a key"); // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
        ScopedMany {
            proxy: self,
            query: narrow(related_query::<R>(&key)),
        }
    }
}

impl<R: Relation> HasManyOf<'_, R> {
    /// Rails `proxy_association`: the association itself.
    #[must_use]
    pub fn proxy_association(&self) -> Self {
        self.clone()
    }
}

impl<'a, R: Relation> HasManyOf<'a, R> {
    #[doc(hidden)]
    pub fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
            moves: Moves::of::<R>(),
        }
    }

    /// Rails `proxy_association.owner`: the record this collection belongs to, for an extension
    /// written as a trait on the proxy.
    #[must_use]
    pub const fn owner(&self) -> &'a R::Source {
        self.owner
    }
}

#[loco_orm_macros::terminals]
impl<R> HasManyOf<'_, R>
where
    R: Owns,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "public signature kept")]
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// A create shape with this owner's key set (`post.comments.build`); nothing is written.
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        // The caller saves it, or does not.
        self.moves.lose();
        self.shaped(new)
    }

    #[allow(clippy::trivially_copy_pass_by_ref, reason = "a method of the proxy")]
    fn shaped<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        let mut values = new.__partial();
        values.extend(link_values::<R>(&one_hop::<R>(), &self.key()));
        let values = with_scope_defaults::<R>(values);
        run_after_build::<R::Target>(&values);
        Built::new(values).of(self.owner)
    }

    /// [`build`](Self::build) with the collection's `before_add` / `after_add` callbacks run
    /// (`post.comments.build`): the callbacks see the record as new, nothing is written.
    pub fn build_added<N: PartialRow<R::Target>>(&self, new: N) -> Result<Built<R::Target>> {
        let built = self.build(new);
        let mut values = built.values().to_vec();
        super::scope_defaults::<R::Target>(&mut values);
        super::graph::added_new::<R>(self.owner, &values)?;
        Ok(built)
    }

    /// Insert a child of this owner (`post.comments.create(..)`): the shape plus the key.
    /// Validations, callbacks and counter caches of the child run.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        async fn run<R, E>(owner: &R::Source, built: Built<R::Target>, db: &E) -> Result<R::Target>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let mut values = built.into_values();
            super::scope_defaults::<R::Target>(&mut values);
            hooks!(before_add::<R>(
                owner,
                super::graph::Member::New(super::graph::NewValues::of(&values)),
                db
            ));
            super::mark_owner::<R::Target, _>(&mut values, owner);
            let made = insert_in::<R::Target, E>(values, db).await?;
            move_owner_counter::<R, E>(owner, 1, db).await?;
            hooks!(after_add::<R>(
                owner,
                super::graph::Member::Stored(&made),
                db
            ));
            Ok(made)
        }
        let built = Built::new(settled::<R::Target, _>(self.shaped(new).into_values()).await?);
        self.moves.note(1);
        // The add callbacks, the insert and the owner's counter are one unit: an `after_add`
        // that fails undoes the row, and the counter moves with it.
        if one_statement::<R::Target>()
            && super::graph::one_add::<R>()
            && owner_counter::<R>().is_none()
        {
            return with_owner::<R, _>(self.owner, run::<R, E>(self.owner, built, db)).await;
        }
        watch::one(with_owner::<R, _>(self.owner, async {
            in_tx!(db, run::<R, _>; self.owner, built)
        }))
        .await
    }

    /// Rails `author.books.insert_all!(rows)`: one bulk insert whose rows all carry this
    /// owner's key (it wins over a key a row names). A has-many-through has no such method
    /// (Rails raises `ArgumentError`).
    pub fn insert_all<N, I>(&self, rows: I) -> crate::write::InsertMany<R::Target>
    where
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        crate::write::InsertMany::new(rows.into_iter().map(|row| self.build(row)))
    }

    /// Rails `author.books.upsert_all(rows)`; the rows carry this owner's key.
    pub fn upsert_all<N, I>(&self, rows: I) -> crate::upsert::Upsert<R::Target, crate::upsert::Bulk>
    where
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        crate::upsert::Upsert::__new(rows.into_iter().map(|row| self.build(row)))
    }

    /// One [`create`](Self::create) per shape, in order (`post.comments.create([{..}, {..}])`);
    /// the first error stops the loop and the rows already inserted stay.
    pub async fn create_all<E, N, I>(&self, rows: I, db: &E) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        let mut made = Vec::new();
        for new in rows {
            made.push(self.__in_create(new, db).await?);
        }
        Ok(made)
    }

    /// Make `child` this owner's (`post.comments << comment`): sets the key and saves,
    /// returning the child as stored.
    pub async fn push<E>(&self, child: &R::Target, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let sets = link_values::<R>(&one_hop::<R>(), &self.key());
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner: &R::Source,
            child: &R::Target,
            sets: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            hooks!(before_add::<R>(
                owner,
                super::graph::Member::Stored(child),
                db
            ));
            let joins = !is_linked::<R::Target>(child, &sets);
            let saved = write_columns(child, sets, false, false, db).await?;
            move_owner_counter::<R, E>(owner, i64::from(joins), db).await?;
            hooks!(after_add::<R>(
                owner,
                super::graph::Member::Stored(&saved),
                db
            ));
            Ok(saved)
        }
        self.moves.note(1);
        watch::one(with_owner::<R, _>(self.owner, async {
            in_tx!(db, run::<R, _>; self.owner, child, sets)
        }))
        .await
    }

    /// Take `child` out of the collection as `dependent` says (Rails `collection.delete`):
    /// `delete` destroys it, `delete_all` deletes the row, otherwise the key is cleared.
    /// A child that is not this owner's is left alone. Answers how many rows were taken out.
    pub async fn delete<E>(&self, child: &R::Target, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.delete_many_in(std::slice::from_ref(child), db).await
    }

    /// Take each of `children` out of the collection as `dependent` says (Rails
    /// `collection.delete(a, b)`), in one transaction. The row of a child that is not a member is left
    /// alone, though the remove callbacks run for it, as in Rails. Answers how many rows were taken out. For `dependent: :delete_all` (several
    /// children, no counter cache to move) it is one `DELETE .. WHERE <owner's rows> AND
    /// (<key> OR <key>)`, as Rails writes it, not a statement per child.
    pub async fn delete_many<E>(&self, children: &[R::Target], db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let keys: Vec<_> = children.iter().map(Keyed::key).collect();
        if matches!(R::DEPENDENT, Some(Dependent::DeleteAll))
            && keys.len() > 1
            && !<R::Target as Model>::COUNTS
            && owner_counter::<R>().is_none()
        {
            async fn run<R, E>(
                owner: &R::Source,
                key: &R::Key,
                children: &[R::Target],
                keys: &[<R::Target as Keyed>::Key],
                db: &E,
            ) -> Result<u64>
            where
                R: Owns,
                R::Source: Keyed + Writable,
                R::Target: Keyed + Writable,
                E: Executor,
            {
                for child in children {
                    hooks!(before_remove::<R>(
                        owner,
                        super::graph::Member::Stored(child),
                        db
                    ));
                }
                let ast = member_query::<R>(owner, key, Some(keys));
                let deleted =
                    crate::write::delete_matching::<R::Target, E>(ungrouped(ast), db).await?;
                for child in children {
                    hooks!(after_remove::<R>(
                        owner,
                        super::graph::Member::Stored(child),
                        db
                    ));
                }
                Ok(deleted)
            }
            let key = self.key();
            self.moves.note(keys.len());
            return in_tx!(db, run::<R, _>; self.owner, &key, children, &keys);
        }
        self.delete_many_in(children, db).await
    }

    /// Rails' `remove_records`: the callbacks run for every record named, a member or not; only a member's row
    /// is written.
    async fn delete_many_in<E: Executor>(&self, children: &[R::Target], db: &E) -> Result<u64> {
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            children: &[R::Target],
            db: &E,
        ) -> Result<u64>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let keys: Vec<_> = children.iter().map(Keyed::key).collect();
            let found = members::<R, E>(owner, key, Some(&keys), db).await?;
            let is_member = |child: &&R::Target| found.iter().any(|f| f.key() == child.key());
            let others: Vec<_> = children.iter().filter(|child| !is_member(child)).collect();
            for child in &others {
                hooks!(before_remove::<R>(
                    owner,
                    super::graph::Member::Stored(*child),
                    db
                ));
            }
            leave::<R, E>(owner, key, &found, R::DEPENDENT, db).await?;
            let count = i64::try_from(found.len()).unwrap_or(i64::MAX);
            move_owner_counter::<R, E>(owner, -count, db).await?;
            for child in &others {
                hooks!(after_remove::<R>(
                    owner,
                    super::graph::Member::Stored(*child),
                    db
                ));
            }
            Ok(found.len() as u64)
        }
        let key = self.key();
        self.moves.note(children.len());
        with_owner::<R, _>(self.owner, async {
            in_tx!(db, run::<R, _>; self.owner, &key, children)
        })
        .await
    }

    /// Take the children with these keys out of the collection (Rails `post.comments.delete(1, 2)`):
    /// they are read, as `dependent` and the callbacks need them. A key that is not in the collection
    /// is left alone, where Rails raises `RecordNotFound`. Answers how many rows were taken out.
    pub async fn delete_ids<E, K>(
        &self,
        keys: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        let keys: Vec<<R::Target as Keyed>::Key> = keys.into_iter().map(Into::into).collect();
        let taken = self.take(db, Some(&keys), R::DEPENDENT).await?;
        Ok(taken.len() as u64)
    }

    /// Destroy `child` (Rails `collection.destroy(child)`): its row is deleted through its own
    /// delete, callbacks included, whatever `dependent` says. No read: the record handed in is
    /// destroyed as it is, and its owner is not checked (Rails `delete_records(.., :destroy)` is
    /// `records.each(&:destroy!)`). Answers the records destroyed, by value (they have no write
    /// path left; Rails' `frozen?` has no counterpart).
    pub async fn destroy<E>(&self, child: &R::Target, db: &E) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.take_given(
            db,
            Some(&[child.key()]),
            Some(std::slice::from_ref(child)),
            Some(Dependent::Delete),
        )
        .await
    }

    /// Destroy each of `children` (`collection.destroy([a, b])`), in one transaction, and answer
    /// the records destroyed. Like [`destroy`](Self::destroy), with no read and no owner check.
    pub async fn destroy_many<E>(&self, children: &[R::Target], db: &E) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let keys: Vec<_> = children.iter().map(Keyed::key).collect();
        self.take_given(db, Some(&keys), Some(children), Some(Dependent::Delete))
            .await
    }

    /// Destroy every child (`collection.destroy_all`) and answer the records destroyed. The
    /// children are read and destroyed in one transaction.
    pub async fn destroy_all<E>(&self, db: &E) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.may_load(db)?;
        self.take(db, None, Some(Dependent::Delete)).await
    }

    /// Destroy the children with these keys (Rails `post.comments.destroy(1, 2)`): they are read within the
    /// collection, then deleted through their own delete in one transaction, whatever `dependent` says. A key that
    /// is not in the collection is left alone, where Rails raises `RecordNotFound`. Answers the records destroyed.
    pub async fn destroy_ids<E, K>(
        &self,
        keys: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        let keys: Vec<<R::Target as Keyed>::Key> = keys.into_iter().map(Into::into).collect();
        self.take(db, Some(&keys), Some(Dependent::Delete)).await
    }

    async fn take<E: Executor>(
        &self,
        db: &E,
        keys: Option<&[<R::Target as Keyed>::Key]>,
        how: Option<Dependent>,
    ) -> Result<Vec<R::Target>> {
        self.take_given(db, keys, None, how).await
    }

    /// [`take`](Self::take) over records the caller holds: `collection.destroy(record)` destroys
    /// the records it was handed, with no read and no ownership check (Rails
    /// `delete_records(.., :destroy)` is `records.each(&:destroy!)`).
    async fn take_given<E: Executor>(
        &self,
        db: &E,
        keys: Option<&[<R::Target as Keyed>::Key]>,
        given: Option<&[R::Target]>,
        how: Option<Dependent>,
    ) -> Result<Vec<R::Target>> {
        #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            keys: Option<&[<R::Target as Keyed>::Key]>,
            given: Option<&[R::Target]>,
            how: Option<Dependent>,
            db: &E,
        ) -> Result<Vec<R::Target>>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let found = match given {
                Some(rows) => rows.to_vec(),
                None => members::<R, E>(owner, key, keys, db).await?,
            };
            leave::<R, E>(owner, key, &found, how, db).await?;
            move_owner_counter::<R, E>(owner, -(found.len() as i64), db).await?;
            Ok(found)
        }
        let key = self.key();
        match keys {
            Some(keys) => self.moves.note(keys.len()),
            None => self.moves.lose(),
        }
        watch::seen::<R::Target, _>(
            with_owner::<R, _>(self.owner, async {
                in_tx!(db, run::<R, _>; self.owner, &key, keys, given, how)
            }),
            |watch, records| records.iter_mut().for_each(|r| watch.refresh(r)),
        )
        .await
    }

    /// Empty the collection without running the children's callbacks (`collection.clear`,
    /// `delete_all`): `delete` and `delete_all` delete the rows, anything else clears the
    /// key. Answers how many children it took out: the rows of that one statement.
    pub async fn clear<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let how = match R::DEPENDENT {
            Some(Dependent::Delete | Dependent::DeleteAll) => Dependent::DeleteAll,
            _ => Dependent::Nullify,
        };
        if <R::Target as Model>::COUNTS || owner_counter::<R>().is_some() {
            // A child that keeps a counter cache on its owner moves it, and so does a
            // `has_many` that names the column itself: one row at a time.
            return self.__in_delete_all(how, db).await;
        }
        self.moves.lose();
        crate::write::take_out::<R, E>(how, self.owner, db).await
    }

    /// Make the collection exactly `children` (`post.comments = [..]`): the current ones that
    /// are not in the list leave as `dependent` says, the others join. Answers the collection
    /// as it now is (Rails returns the target): the ones that stayed, in the order they had, then
    /// the ones that joined, in the order of `children`.
    pub async fn replace<E>(&self, children: &[R::Target], db: &E) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        Ok(self.replace_counting(children, true, db).await?.1)
    }

    /// [`replace`](Self::replace) for an owner that already holds the collection (`car.bulbs` loaded):
    /// `held` is that target, and the members are not read. The ones of `held` that are not in
    /// `children` leave, the ones that are not in `held` join, and with neither no statement is
    /// sent. Answers the collection as it now is, in the order `replace` gives; a member that
    /// stayed is the record given in `children`, as in Rails.
    pub async fn replace_over<E>(
        &self,
        held: &[R::Target],
        children: &[R::Target],
        db: &E,
    ) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let has = |rows: &[R::Target], row: &R::Target| rows.iter().any(|r| r.key() == row.key());
        let same = held.iter().all(|h| has(children, h)) && children.iter().all(|c| has(held, c));
        let mut now = if same {
            report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
            each_once(children.to_vec())
        } else {
            self.replace_counting_with(children, Vec::new(), Members::Held(held), true, db)
                .await?
                .1
        };
        let place = |row: &R::Target| held.iter().position(|h| h.key() == row.key());
        now.sort_by_key(|row| place(row).unwrap_or(held.len()));
        Ok(now)
    }

    /// [`replace`](Self::replace) with the number of children that were added; `read_back` reads the collection again.
    pub(super) async fn replace_counting<E>(
        &self,
        children: &[R::Target],
        read_back: bool,
        db: &E,
    ) -> Result<(u64, Vec<R::Target>)>
    where
        E: Executor,
    {
        self.replace_counting_with(children, Vec::new(), Members::Read, read_back, db)
            .await
    }

    /// `firm.accounts = [stored, .., Account.new(..)]` (Rails `replace` with new records among
    /// the members): the current members that are not in `children` leave as `dependent` says,
    /// the stored ones join, and each shape of `new` is inserted as the owner's child. A new
    /// member that cannot be saved (a failed validation, a stopping hook) is
    /// [`Error::ReplaceNotSaved`], and the whole replacement, the leavers included, is undone.
    /// A leaver that `dependent: :destroy` cannot destroy is [`Error::NotDestroyed`]. Answers the
    /// collection as it now is, in the order [`replace`](Self::replace) gives, then the new ones.
    pub async fn replace_with<E, N, I>(
        &self,
        children: &[R::Target],
        new: I,
        db: &E,
    ) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        let fresh = new
            .into_iter()
            .map(|row| self.build(row).into_values())
            .collect();
        let fresh = crate::password::settled_rows::<R::Target, _>(fresh).await?;
        let fresh = fresh.into_iter().map(Built::new).collect();
        Ok(self
            .replace_counting_with(children, fresh, Members::Read, true, db)
            .await?
            .1)
    }

    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    async fn replace_counting_with<E>(
        &self,
        children: &[R::Target],
        fresh: Vec<Built<R::Target>>,
        held: Members<'_, R::Target>,
        read_back: bool,
        db: &E,
    ) -> Result<(u64, Vec<R::Target>)>
    where
        E: Executor,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        /// Link the given children the owner does not hold yet. How many were linked.
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn link_new<R, E>(
            owner: &R::Source,
            key: &R::Key,
            hop: &Hop,
            children: &[R::Target],
            current: &[R::Target],
            db: &E,
        ) -> Result<u64>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let mut added = 0;
            for child in children {
                if !current.iter().any(|c| c.key() == child.key()) {
                    let sets = link_values::<R>(hop, key);
                    hooks!(before_add::<R>(
                        owner,
                        super::graph::Member::Stored(child),
                        db
                    ));
                    let saved =
                        write_columns::<R::Target, E>(child, sets, false, false, db).await?;
                    move_owner_counter::<R, E>(owner, 1, db).await?;
                    hooks!(after_add::<R>(
                        owner,
                        super::graph::Member::Stored(&saved),
                        db
                    ));
                    added += 1;
                }
            }
            Ok(added)
        }
        /// Insert the built children; their keys join `wanted`. How many were inserted.
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn insert_fresh<R, E>(
            owner: &R::Source,
            fresh: &[Built<R::Target>],
            wanted: &mut Vec<<R::Target as Keyed>::Key>,
            db: &E,
        ) -> Result<u64>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let mut added = 0;
            for built in fresh {
                let mut values = built.values().to_vec();
                super::scope_defaults::<R::Target>(&mut values);
                hooks!(before_add::<R>(
                    owner,
                    super::graph::Member::New(super::graph::NewValues::of(&values)),
                    db
                ));
                let made = match insert_in::<R::Target, E>(values, db).await {
                    Err(Error::Validation(_) | Error::Aborted { .. }) => {
                        return Err(Error::ReplaceNotSaved {
                            association: R::NAME,
                        });
                    }
                    other => other?,
                };
                move_owner_counter::<R, E>(owner, 1, db).await?;
                hooks!(after_add::<R>(
                    owner,
                    super::graph::Member::Stored(&made),
                    db
                ));
                wanted.push(made.key());
                added += 1;
            }
            Ok(added)
        }
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        #[allow(clippy::too_many_arguments, reason = "local helper, fixed facts")]
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            children: &[R::Target],
            fresh: &[Built<R::Target>],
            held: Members<'_, R::Target>,
            read_back: bool,
            db: &E,
        ) -> Result<(u64, Vec<R::Target>)>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let hop = one_hop::<R>();
            let wanted: Vec<_> = children.iter().map(Keyed::key).collect();
            let current = match held {
                Members::Held(rows) => rows.to_vec(),
                Members::Read => members::<R, E>(owner, key, None, db).await?,
            };
            let leaving: Vec<R::Target> = current
                .iter()
                .filter(|c| !wanted.contains(&c.key()))
                .cloned()
                .collect();
            leave::<R, E>(owner, key, &leaving, R::DEPENDENT, db).await?;
            #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
            move_owner_counter::<R, E>(owner, -(leaving.len() as i64), db).await?;
            let mut added = link_new::<R, E>(owner, key, &hop, children, &current, db).await?;
            let mut wanted = wanted;
            added += insert_fresh::<R, E>(owner, fresh, &mut wanted, db).await?;
            if !read_back {
                return Ok((added, Vec::new()));
            }
            // The collection holds what was assigned, whatever limit it is read with.
            let mut ast = member_query::<R>(owner, key, Some(&wanted));
            (ast.limit, ast.offset) = (None, None);
            let mut now = fetch_models::<R::Target, E>(ast, db).await?;
            // Rails takes the leavers out of its target and appends the ones that join.
            now.sort_by_key(|c| {
                let stayed = current.iter().position(|m| m.key() == c.key());
                let given = wanted.iter().position(|w| *w == c.key());
                (stayed.is_none(), stayed.or(given))
            });
            Ok((added, now))
        }
        let key = self.key();
        self.moves.lose();
        watch::seen::<R::Target, _>(
            with_owner::<R, _>(self.owner, async {
                in_tx_nested!(db, run::<R, _>; self.owner, &key, children, &fresh, held, read_back)
            }),
            |watch, (_, records)| records.iter_mut().for_each(|r| watch.refresh(r)),
        )
        .await
    }

    /// `post.comment_ids = [..]`: find the rows (`NotFound` when one is missing) and
    /// [`replace`](Self::replace) the collection with them.
    pub async fn set_ids<E, K>(
        &self,
        ids: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows =
            rows_for_ids::<R::Target, E>(ids.into_iter().map(Into::into).collect(), db).await?;
        Ok(self.replace_counting(&each_once(rows), false, db).await?.0)
    }

    /// [`set_ids`](Self::set_ids) on the executor a graph already holds (its transaction). A `fresh`
    /// owner had no children before the graph, so none leaves.
    pub(super) async fn set_ids_in<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> Result<u64> {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows = rows_for_ids::<R::Target, E>(ids, db).await?;
        let held = if fresh {
            Members::Held(&[])
        } else {
            Members::Read
        };
        Ok(self
            .replace_counting_with(&each_once(rows), Vec::new(), held, false, db)
            .await?
            .0)
    }
}

/// The members a `replace` compares with.
#[derive(Clone, Copy)]
enum Members<'a, T> {
    /// Read them first.
    Read,
    /// These, already in memory.
    Held(&'a [T]),
}

/// Take `found` out of `owner`'s collection as `how` says, each child between `before_remove`
/// and `after_remove`.
async fn leave<R, E>(
    owner: &R::Source,
    key: &R::Key,
    found: &[R::Target],
    how: Option<Dependent>,
    db: &E,
) -> Result<()>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
    E: Executor,
{
    for child in found {
        hooks!(before_remove::<R>(
            owner,
            super::graph::Member::Stored(child),
            db
        ));
    }
    let hop = one_hop::<R>();
    let one = match how {
        Some(Dependent::Delete) => None,
        Some(Dependent::DeleteAll) => counts_on_owner_alone::<R>().then_some(Dependent::DeleteAll),
        _ => Some(Dependent::Nullify),
    };
    if let (Some(how), false) = (one, found.is_empty()) {
        let keys: Vec<_> = found.iter().map(Keyed::key).collect();
        release_members::<R, E>(owner, key, Some(&keys), how, db).await?;
    }
    for child in found.iter().filter(|_| one.is_none()) {
        // A `before_destroy` that stops a `dependent: :destroy` leaver is Rails'
        // `RecordNotDestroyed`, which names the row.
        match remove_children::<R, E>(&hop, std::slice::from_ref(child), how, false, db).await {
            Err(Error::Aborted {
                operation: Op::Delete,
                ..
            }) if matches!(how, Some(Dependent::Delete)) => {
                return Err(Error::NotDestroyed {
                    model: <R::Target as Model>::NAME,
                    key: key_named(<R::Target as Keyed>::KEY_COLUMNS, &child.key().to_bind()),
                });
            }
            other => other?,
        }
    }
    for child in found {
        hooks!(after_remove::<R>(
            owner,
            super::graph::Member::Stored(child),
            db
        ));
    }
    Ok(())
}

// ---- has_one ----------------------------------------------------------------------------------

/// The error of an assignment whose new record its rules refuse.
fn not_saved<R: Relation>(error: Error) -> Error {
    match error {
        Error::Validation(errors) => Error::HasOneNotSaved {
            association: R::NAME,
            existing: false,
            errors: Box::new(errors),
        },
        error => error,
    }
}

/// What `record.assoc(Rel)` answers for a `has_one` over one link.
pub struct HasOneOf<'a, R: Relation> {
    owner: &'a R::Source,
    /// Whether the owner is strict-loading.
    strict: bool,
}

strictly!(HasOneOf);

impl<'a, R: Relation> HasOneOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
        }
    }
}

#[loco_orm_macros::terminals]
impl<R> HasOneOf<'_, R>
where
    R: Owns,
    R::Target: Keyed + Writable,
{
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// `firm.reload_account`: the owner's current target, read again (`None` when it has none).
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Reload)?;
        db.__dirty_cache();
        members_of::<R>(self.owner, &self.key())
            .__in_first(db)
            .await
    }

    /// `firm.reset_account`: forget the cached target. A read here is always a query and nothing
    /// is cached, so this only reports the use of a deprecated association (Rails reports
    /// `reset_account`), and the next read sees the database.
    pub fn reset<E: Executor>(&self, db: &E) -> Result<()> {
        report_method::<R, E>(db, crate::ast::MethodKind::Reset)
    }

    /// A create shape with this owner's key set; nothing is written and the current target
    /// stays. Rails' `build_account` also takes the current target out:
    /// [`build_replacing`](Self::build_replacing).
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        let mut values = new.__partial();
        values.extend(link_values::<R>(&one_hop::<R>(), &self.key()));
        let values = with_scope_defaults::<R>(values);
        run_after_build::<R::Target>(&values);
        Built::new(values).of(self.owner)
    }

    /// [`build`](Self::build) that reports the use of a deprecated association (`build_account`
    /// on a `deprecated: true` relation); `db` only receives the report, no statement is sent.
    ///
    /// # Errors
    ///
    /// The relation is deprecated and the handle is set to raise.
    pub fn build_on<E: Executor, N: PartialRow<R::Target>>(
        &self,
        new: N,
        db: &E,
    ) -> Result<Built<R::Target>> {
        report_method::<R, E>(db, crate::ast::MethodKind::Build)?;
        Ok(self.build(new))
    }

    /// [`build`](Self::build) that first takes the stored target out as `dependent` says, what
    /// Rails' `build_account` does on a stored owner. The old target is gone from the owner even
    /// when the new one is never saved; when it cannot leave, nothing changes and this fails with
    /// `Error::HasOneNotSaved`.
    pub async fn build_replacing<E, N>(&self, new: N, db: &E) -> Result<Built<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Build)?;
        let built = self.build(new);
        let old = held_one::<R, E>(self.owner, &self.key(), None, db).await?;
        if !old.is_empty() {
            in_tx_nested!(db, release_old_one::<R, _>; &one_hop::<R>(), &old)?;
        }
        Ok(built)
    }

    /// Insert the new target (`create_account`), then take the old one out as `dependent`
    /// says, as Rails does: the old target goes even when the new one fails to save. An old target
    /// that is only let go is saved without its key: when its rules refuse that, this fails with
    /// `Error::HasOneNotSaved`, as [`set`](Self::set) and [`clear`](Self::clear) do.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Create)?;
        let values = settled::<R::Target, _>(self.build(new).into_values()).await?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            mut values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<Result<R::Target>>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            super::mark_owner::<R::Target, _>(&mut values, owner);
            let created = insert_in::<R::Target, E>(values, db).await;
            // Rails `save` answers false for a failed validation or a halted callback (the old
            // target still goes), and raises for the database's own refusal: the error is the
            // caller's, and on Postgres the aborted transaction would answer any further read
            // with `TransactionAborted` instead.
            if let Err(e) = &created
                && !matches!(e, Error::Validation(_) | Error::Aborted { .. })
            {
                return created.map(Ok);
            }
            let keep = created.as_ref().ok().map(Keyed::key);
            let old = held_one::<R, E>(owner, key, keep.as_ref(), db).await?;
            release_old_one::<R, E>(&one_hop::<R>(), &old, db).await?;
            // The old target is gone also when the new one was not saved: the transaction commits.
            Ok(created)
        }
        let key = self.key();
        watch::one(with_owner::<R, _>(self.owner, async {
            in_tx!(db, run::<R, _>; self.owner, &key, values)?
        }))
        .await
    }

    /// Assign a new, unsaved target (`firm.account = Account.new(..)`): the current target leaves
    /// as `dependent` says, *then* the new row is inserted with this owner's key. Rails' `replace`
    /// removes the old target before it saves the new one (`has_one_association.rb`
    /// `replace`: `remove_target!` then `record.save`), so a unique index on the key does not
    /// refuse the swap, which [`create`](Self::create) (save first) would. When either cannot be
    /// saved the assignment is undone: `Error::HasOneNotSaved`.
    pub async fn set_new<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let values = settled::<R::Target, _>(self.build(new).into_values()).await?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            mut values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            super::mark_owner::<R::Target, _>(&mut values, owner);
            let old = held_one::<R, E>(owner, key, None, db).await?;
            release_old_one::<R, E>(&one_hop::<R>(), &old, db).await?;
            insert_in::<R::Target, E>(values, db)
                .await
                .map_err(not_saved::<R>)
        }
        let key = self.key();
        // Rails wraps the assignment in a transaction: a failed save restores the old target.
        watch::one(with_owner::<R, _>(self.owner, async {
            in_tx_nested!(db, run::<R, _>; self.owner, &key, values)
        }))
        .await
    }

    /// Make `target` this owner's one (`firm.account = account`): the current target, when
    /// it is another row, leaves as `dependent` says; then the key is set on `target` and it
    /// is saved. Answers `target` as stored. A record that its rules keep from being saved, the one
    /// that leaves or `target`, undoes the assignment: `Error::HasOneNotSaved` says which and why.
    pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.set_linked(target, db).await.map(|(stored, _)| stored)
    }

    /// `pirate.ship = ship` for a `ship` changed in place (Rails saves the dirty record with the assignment): the changed
    /// attributes are written in one `UPDATE`. A target already linked to this owner needs nothing else, so its foreign key is
    /// not written again and no member is read; any other target is linked as [`set`](Self::set) does, after its own changes.
    pub async fn set_tracked<E>(
        &self,
        target: &mut super::tracked::Tracked<R::Target>,
        db: &E,
    ) -> Result<()>
    where
        R::Target: Model + Clone,
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let links = link_values::<R>(&one_hop::<R>(), &self.key());
        let already = links.iter().all(|(column, bind)| {
            super::tracked::read_attribute::<R::Target>(target, column).as_ref() == Some(bind)
        });
        let sets: Vec<(&'static str, Bind)> = target
            .changes()
            .into_iter()
            .map(|(name, _, new)| (name, new))
            .collect();
        if !sets.is_empty() {
            // Rails assigns the key of a target it is going to save.
            crate::facts::facts::<R::Target>().writable(links.iter().map(|(name, _)| *name))?;
        }
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            record: &R::Target,
            sets: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            if sets.is_empty() {
                Ok(record.clone())
            } else {
                write_columns::<R::Target, E>(record, sets, false, false, db)
                    .await
                    .map_err(not_saved::<R>)
            }
        }
        // The changes are written against the record as it was read, so the `UPDATE` sees them as changes.
        let record: R::Target = target.original().clone();
        let written = watch::one(async { in_tx!(db, run::<R, _>; &record, sets) }).await?;
        if !already {
            self.__in_set(&written, db).await?;
        }
        target.changes_applied();
        Ok(())
    }

    /// [`set`](Self::set) that also answers the owner as Rails holds it afterwards: the count
    /// columns the target's `belongs_to(.., counter_cache = col)` keeps on this owner's table
    /// move in memory by the one the new link adds (`posts(:thinking).tagging = tagging` leaves
    /// the held `thinking` one `tags_count` up; its stored row nets out against the old
    /// target's decrement). A target that was already this owner's moves nothing.
    pub async fn set_counted<E>(&self, target: &R::Target, db: &E) -> Result<(R::Target, R::Source)>
    where
        R::Source: Model,
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let (stored, was_linked) = self.set_linked(target, db).await?;
        let mut owner: R::Source = self.owner.clone();
        if !was_linked {
            let binds = owner.__binds();
            let sets: Vec<(&'static str, Bind)> = <R::Target as Model>::__counted_parents()
                .into_iter()
                .filter(|counted| {
                    counted.table == <R::Source as Model>::TABLE
                        && counted.link == one_hop::<R>().to_cols()
                })
                .map(|counted| counted.column)
                .filter_map(|column| {
                    let at = <R::Source as Model>::COLUMNS
                        .iter()
                        .position(|c| c.name == column)?;
                    let moved = match binds.get(at)? {
                        Bind::I64(n) => Bind::I64(n + 1),
                        Bind::I32(n) => Bind::I32(n + 1),
                        Bind::Null(LogicalType::BigInt) => Bind::I64(1),
                        Bind::Null(_) => Bind::I32(1),
                        _ => return None,
                    };
                    Some((column, moved))
                })
                .collect();
            owner = owner.__with_binds(&sets);
        }
        Ok((stored, owner))
    }

    async fn set_linked<E>(&self, target: &R::Target, db: &E) -> Result<(R::Target, bool)>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.may_load(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner: &R::Source,
            key: &R::Key,
            target: &R::Target,
            db: &E,
        ) -> Result<(R::Target, bool)>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let hop = one_hop::<R>();
            let mut old = held_one::<R, E>(owner, key, None, db).await?;
            let links = link_values::<R>(&hop, key);
            let was_linked = links.iter().all(|(column, bind)| {
                super::tracked::read_attribute::<R::Target>(target, column).as_ref() == Some(bind)
            });
            old.retain(|c| c.key() != target.key());
            release_old_one::<R, E>(&hop, &old, db).await?;
            let mut link = links;
            if was_linked {
                // The target it has already is not assigned again.
                let model = crate::facts::facts::<R::Target>();
                link.retain(|(column, _)| !model.is_readonly(column));
            }
            write_columns::<R::Target, E>(target, link, false, false, db)
                .await
                .map_err(not_saved::<R>)
                .map(|stored| (stored, was_linked))
        }
        let key = self.key();
        watch::seen::<R::Target, _>(
            with_owner::<R, _>(self.owner, async {
                in_tx_nested!(db, run::<R, _>; self.owner, &key, target)
            }),
            |watch, (record, _)| watch.refresh(record),
        )
        .await
    }

    /// [`set`](Self::set) for an owner that already holds its target (`firm.account` loaded):
    /// `held` is that target (`None`: loaded, and there is none). No read of the current target
    /// is sent: the same row is a no-op that sends nothing, another row replaces `held` as
    /// `dependent` says and is then saved (Rails `replace` over a loaded target).
    pub async fn set_over<E>(
        &self,
        held: Option<&R::Target>,
        target: &R::Target,
        db: &E,
    ) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        if held.is_some_and(|h| h.key() == target.key()) {
            return Ok(target.clone());
        }
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            key: &R::Key,
            held: Option<&R::Target>,
            target: &R::Target,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let hop = one_hop::<R>();
            let old: Vec<R::Target> = held.into_iter().cloned().collect();
            release_old_one::<R, E>(&hop, &old, db).await?;
            write_columns::<R::Target, E>(target, link_values::<R>(&hop, key), false, false, db)
                .await
                .map_err(not_saved::<R>)
        }
        let key = self.key();
        watch::one(async { in_tx!(db, run::<R, _>; &key, held, target) }).await
    }

    /// `firm.account = nil`: the current target leaves as `dependent` says. Answers whether
    /// there was one.
    pub async fn clear<E>(&self, db: &E) -> Result<bool>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(owner: &R::Source, key: &R::Key, db: &E) -> Result<bool>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let old = held_one::<R, E>(owner, key, None, db).await?;
            release_old_one::<R, E>(&one_hop::<R>(), &old, db).await?;
            Ok(!old.is_empty())
        }
        self.may_load(db)?;
        let key = self.key();
        in_tx!(db, run::<R, _>; self.owner, &key)
    }

    /// [`clear`](Self::clear) for an owner that already holds its target (`firm.account`
    /// loaded): `held` is that target (`None`: loaded, and there is none). No read of the
    /// current target is sent; with none held nothing is sent at all (Rails `replace(nil)`
    /// over a loaded target). Answers whether there was one.
    pub async fn clear_over<E>(&self, held: Option<&R::Target>, db: &E) -> Result<bool>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let Some(held) = held else {
            return Ok(false);
        };
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(held: &R::Target, db: &E) -> Result<bool>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            release_old_one::<R, E>(&one_hop::<R>(), std::slice::from_ref(held), db).await?;
            Ok(true)
        }
        in_tx!(db, run::<R, _>; held)
    }
}

// ---- belongs_to -------------------------------------------------------------------------------

/// The value a `belongs_to` owner stores for `target`: the target's `primary_key` column
/// (its key unless the relation names another column).
fn linked_bind<R: Relation>(to_col: &str, target: &R::Target) -> Bind
where
    R::Target: Keyed,
{
    crate::model::bind_of(target, to_col).unwrap_or_else(|| target.key().to_bind())
}

/// `(owner column, value)` for each column of a `belongs_to` link that points at `target`:
/// the target's `primary_key` column, component by component for a composite link.
pub(super) fn linked_sets<R: Relation>(hop: &Hop, target: &R::Target) -> Vec<(&'static str, Bind)>
where
    R::Target: Keyed,
{
    if !hop.is_composite() {
        return vec![(hop.from_col, linked_bind::<R>(hop.to_col, target))];
    }
    let key = crate::load::split_bind(target.key().to_bind());
    let mut sets = Vec::new();
    for (i, (from, to)) in hop.source_cols().into_iter().zip(hop.to_cols()).enumerate() {
        let bind = crate::model::bind_of(target, to).unwrap_or_else(|| key[i].clone());
        sets.push((from, bind));
    }
    sets
}

/// The value a join row stores for `target`: the column the through link's source hop
/// references (the target's key, or its `primary_key` column: `belongs_to :named_category,
/// primary_key: :name`).
fn join_target_bind<R: Relation>(to_target: &Hop, target: &R::Target) -> Result<Bind>
where
    R::Target: Keyed,
{
    if !to_target.is_composite() {
        return Ok(linked_bind::<R>(to_target.to_col, target));
    }
    // A composite source hop: the target's columns the link names, in key order; a
    // column that is not a field of the target is the same position of its key.
    let key = crate::load::split_bind(target.key().to_bind());
    let mut parts = Vec::new();
    for (i, col) in to_target.to_cols().into_iter().enumerate() {
        let bind = match crate::model::bind_of(target, col) {
            Some(bind) => bind,
            None => key.get(i).cloned().ok_or_else(|| {
                Error::Configuration(format!(
                    "the link to `{}` names column `{col}`, which `{}` has neither as a field nor as a key component",
                    to_target.to_table,
                    <R::Target as Model>::NAME
                ))
            })?,
        };
        parts.push(bind);
    }
    Ok(Bind::Row(parts))
}

/// What `record.assoc(Rel)` answers for a `belongs_to`.
pub struct BelongsToOf<'a, R: Relation> {
    owner: &'a R::Source,
    /// Whether the owner is strict-loading.
    strict: bool,
}

strictly!(BelongsToOf);

impl<'a, R: Relation> BelongsToOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
        }
    }
}

#[loco_orm_macros::terminals]
impl<R> BelongsToOf<'_, R>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed,
{
    /// `comment.build_post(..)`: a create shape for the target. Nothing is written and the
    /// owner keeps pointing where it did; `.create().on(&db)` stores the target, and
    /// [`set`](Self::set) then points the owner at it.
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        Built::new(with_scope_defaults::<R>(new.__partial()))
    }

    /// [`build`](Self::build) that reports the use of a deprecated association
    /// (`build_deprecated_car`); `db` only receives the report, no statement is sent.
    ///
    /// # Errors
    ///
    /// The relation is deprecated and the handle is set to raise.
    pub fn build_on<E: Executor, N: PartialRow<R::Target>>(
        &self,
        new: N,
        db: &E,
    ) -> Result<Built<R::Target>> {
        report_method::<R, E>(db, crate::ast::MethodKind::Build)?;
        Ok(self.build(new))
    }

    /// `comment.reload_post`: the owner's current target, read again (`None` when the key is
    /// null or points at no row).
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        report_method::<R, E>(db, crate::ast::MethodKind::Reload)?;
        match R::source_key(self.owner) {
            Some(key) => {
                self.may_load(db)?;
                db.__dirty_cache();
                crate::query::related_query::<R>(&key).__in_first(db).await
            }
            None => Ok(None),
        }
    }

    /// `comment.reset_post`: forget the cached target. Nothing is cached (a read is a query), so
    /// this reports the use of a deprecated association and the next read sees the database.
    pub fn reset<E: Executor>(&self, db: &E) -> Result<()> {
        report_method::<R, E>(db, crate::ast::MethodKind::Reset)
    }

    /// `comment.post = post; comment.save`: set the foreign key to `target`'s key and save the
    /// owner, with its callbacks, counter caches and `touch`. Answers the owner as stored.
    pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Source>
    where
        E: Executor + Suits<<R::Source as Model>::Write>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let hop = one_hop::<R>();
        let sets = linked_sets::<R>(&hop, target);
        match db.__pool() {
            Some(pool) => {
                watch::one(pool.transaction(async |tx| {
                    write_columns(self.owner, sets, false, false, tx).await
                }))
                .await
            }
            None => write_columns(self.owner, sets, false, false, db).await,
        }
    }

    /// [`set`](Self::set), and the result also says what the write changed (Rails
    /// `saved_changes`, `parent_previously_changed?`).
    pub async fn set_saved<E>(
        &self,
        target: &R::Target,
        db: &E,
    ) -> Result<crate::write::dirty::Saved<R::Source>>
    where
        E: Executor + Suits<<R::Source as Model>::Write>,
    {
        let stored = self.__in_set(target, db).await?;
        let changes = crate::write::dirty::diff::<R::Source>(
            &self.owner.__binds(),
            <R::Source as Model>::COLUMNS
                .iter()
                .map(|c| c.name)
                .zip(stored.__binds().into_iter().map(Some)),
        );
        let wrote = crate::write::dirty::Wrote::Updated;
        Ok(crate::write::dirty::Saved::new(stored, changes, wrote).on(db))
    }

    /// `comment.create_post(..)`: insert `new`, point the owner at it and save the owner.
    /// Answers the owner as stored and the new target.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<(R::Source, R::Target)>
    where
        R::Target: Writable,
        E: Executor + Suits<<R::Source as Model>::Write> + Suits<<R::Target as Model>::Write>,
        N: NewRow<R::Target>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::Create)?;
        let hop = one_hop::<R>();
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            hop: &Hop,
            owner: &R::Source,
            values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<(R::Source, R::Target)>
        where
            R: Relation,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let target = insert_in::<R::Target, E>(values, db).await?;
            let sets = linked_sets::<R>(hop, &target);
            let owner = write_columns::<R::Source, E>(owner, sets, false, false, db).await?;
            Ok((owner, target))
        }
        let values = with_scope_defaults::<R>(new.__values());
        let values = settled::<R::Target, _>(values).await?;
        let both = watch::seen::<R::Target, _>(
            async { in_tx!(db, run::<R, _>; &hop, self.owner, values) },
            |watch, (_, target)| watch.refresh(target),
        );
        watch::seen::<R::Source, _>(both, |watch, (owner, _)| watch.refresh(owner)).await
    }
}

#[loco_orm_macros::terminals]
impl<R> BelongsToOf<'_, R>
where
    R: Relation<Card = crate::load::OptionalOne>,
    R::Source: Keyed + Writable,
    R::Target: Keyed,
{
    /// `comment.post = nil; comment.save`: clear the foreign key (an optional `belongs_to`
    /// only). Answers the owner as stored.
    pub async fn clear<E>(&self, db: &E) -> Result<R::Source>
    where
        E: Executor + Suits<<R::Source as Model>::Write>,
    {
        let hop = one_hop::<R>();
        // A column the owner's own key shares with the link stays (Rails `replace_keys` skips
        // the owner's primary key when the target is nil): a chapter keyed `(author_id, id)` that
        // belongs to a book over `(author_id, book_id)` keeps `author_id`.
        let sets = hop
            .source_cols()
            .into_iter()
            .filter(|c| !hop.is_composite() || !<R::Source as Keyed>::KEY_COLUMNS.contains(c))
            .map(|c| (c, null_bind(crate::facts::facts::<R::Source>(), c)))
            .collect::<Vec<_>>();
        match db.__pool() {
            Some(pool) => {
                watch::one(pool.transaction(async |tx| {
                    write_columns(self.owner, sets, false, false, tx).await
                }))
                .await
            }
            None => write_columns(self.owner, sets, false, false, db).await,
        }
    }
}

// ---- has_many / has_one through ---------------------------------------------------------------

/// The two links of a `through` over one plain link: owner to join row, join row to target.
pub(super) fn through_hops<R: Relation>(dialect: crate::error::Dialect) -> Result<(Hop, Hop)> {
    let mut hops = R::hops().into_iter();
    match (hops.next(), hops.next(), hops.next()) {
        (Some(to_join), Some(to_target), None) => Ok((to_join, to_target)),
        _ => Err(Error::Unsupported {
            feature: "an association writer on a nested `through`",
            dialect,
        }),
    }
}

/// The target a join row points at: the join's column of the source hop, a row of them for a
/// composite link.
fn join_row_target<J: Joined>(row: &J, to_target: &Hop) -> Option<Bind> {
    let mut parts = to_target
        .source_cols()
        .into_iter()
        .map(|col| crate::model::bind_of::<J>(row, col))
        .collect::<Option<Vec<Bind>>>()?;
    Some(if parts.len() == 1 {
        parts.remove(0)
    } else {
        Bind::Row(parts)
    })
}

/// Append the `extra` columns that `values` does not set yet.
fn extend_missing(values: &mut Vec<(&'static str, Bind)>, extra: Vec<(&'static str, Bind)>) {
    for (column, bind) in extra {
        if !values.iter().any(|(name, _)| *name == column) {
            values.push((column, bind));
        }
    }
}

/// The join row of one link: the two keys, then the equality conditions of the through link's
/// scope (`-> { where(favorite: true) }`) for the columns still unset, as Rails writes them.
fn join_values<R: ThroughJoin>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    target: Bind,
) -> Vec<(&'static str, Bind)> {
    let mut values = link_values::<R>(to_join, owner);
    // A column both links name (`blog_id` of a sharded join row) is set once.
    extend_missing(&mut values, to_target.source_sets(target));
    // A polymorphic source (`source_type = Post`) is a join row that also stores the target's
    // type next to its id (`taggable_type = 'Post'`).
    if let Some((table, type_column, stored)) = to_target.extra
        && table == to_join.to_table
    {
        extend_missing(
            &mut values,
            vec![(type_column, Bind::Text(stored.to_owned()))],
        );
    }
    if let Some(filter) = to_join.scope.filter.clone() {
        extend_missing(&mut values, super::equalities::<R::Join>(filter));
    }
    values
}

/// A writer reads and writes the link rows by their own table and condition: a link whose scope
/// joins another table (`-> { joins(:shop).where(..) }`) is not one a write can reproduce, so it is
/// refused rather than written without the join.
use crate::load::WRITE_SCOPE_JOINS;

fn refuse_scope_joins<'a, E: Executor>(
    hops: impl IntoIterator<Item = &'a Hop>,
    db: &E,
) -> Result<()> {
    if hops.into_iter().any(|hop| !hop.scope.joins.is_empty()) {
        return Err(Error::Unsupported {
            feature: WRITE_SCOPE_JOINS,
            dialect: db.dialect(),
        });
    }
    Ok(())
}

/// Which join rows of an owner a statement means.
enum Links {
    /// Every row the through link reaches.
    All,
    /// The rows whose target the association reads, as a condition on the join row.
    Members(Node),
    /// The rows of these targets.
    Targets(Vec<Bind>),
}

/// The join rows behind the members of `R`, what Rails' `load_target` finds: a condition on the
/// join row when the target's scopes can be one, else the members' keys, read as `related` reads
/// them (a limit, a group or a scope that takes the owner; one statement more).
async fn member_links<R, E>(
    owner_row: &R::Source,
    to_target: &Hop,
    owner: &R::Key,
    db: &E,
) -> Result<Links>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    let scope = &to_target.scope;
    let reads_one_owner = R::DISABLE_JOINS
        || R::OWNER_SCOPE.is_some()
        || scope.limit.is_some()
        || scope.offset.is_some()
        || !scope.group_by.is_empty()
        || scope.having.is_some()
        || scope.pending.is_some();
    if reads_one_owner {
        return loaded_keys::<R, E>(owner_row, owner, to_target, db)
            .await
            .map(Links::Targets);
    }
    Ok(Links::Members(crate::load::reaches(
        std::slice::from_ref(to_target),
        <R::Target as Model>::TABLE,
    )))
}

/// Rails' `difference(a, b)`: the indices of `a` left once each occurrence in `b` cancels one
/// equal entry of `a`.
fn difference<'a>(a: &[Bind], b: impl Iterator<Item = &'a Bind>) -> Vec<usize> {
    let mut spare: HashMap<BindKey, usize> = HashMap::new();
    for key in b {
        *spare.entry(bkey(key)).or_default() += 1;
    }
    (0..a.len())
        .filter(|&i| match spare.get_mut(&bkey(&a[i])) {
            Some(n) if *n > 0 => {
                *n -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

/// What Rails' `replace` changes in a collection linked to `had` (a target linked twice is in it
/// twice): the indices of `had` that leave, their distinct keys (`delete` takes every join row of
/// a leaving target), and the indices of `wanted` to link.
fn replaced(had: &[Bind], wanted: &[Bind]) -> (Vec<usize>, Vec<Bind>, Vec<usize>) {
    let leaving = difference(had, wanted.iter());
    let mut left = HashSet::new();
    let keys = leaving
        .iter()
        .filter(|&&i| left.insert(bkey(&had[i])))
        .map(|&i| had[i].clone())
        .collect();
    let joining = difference(wanted, had.iter().filter(|key| !left.contains(&bkey(key))));
    (leaving, keys, joining)
}

/// The members `keys` name: a `distinct` association holds a target once.
fn loaded_once(to_target: &Hop, mut keys: Vec<Bind>) -> Vec<Bind> {
    if to_target.scope.distinct {
        let mut seen = HashSet::new();
        keys.retain(|key| seen.insert(bkey(key)));
    }
    keys
}

/// The targets of `keys`, one per occurrence, read only when something watches a removal.
async fn leaving_targets<R, E>(to_target: &Hop, keys: &[Bind], db: &E) -> Result<Vec<R::Target>>
where
    R: Relation,
    R::Target: Keyed + Writable,
    E: Executor,
{
    if keys.is_empty() || super::graph::removes_plainly::<R>() {
        return Ok(Vec::new());
    }
    // The members were found through every scope: they are read by key alone.
    let mut ast = Query::<R::Target>::raw().into_ast();
    ast.and_filter(crate::load::in_keys(
        to_target.to_node(to_target.to_table),
        keys.iter().cloned(),
    ));
    let rows = fetch_models::<R::Target, E>(ast, db).await?;
    let mut found = HashMap::with_capacity(rows.len());
    for row in &rows {
        found.insert(bkey(&join_target_bind::<R>(to_target, row)?), row);
    }
    let of = |key| found.get(&bkey(key)).copied().cloned();
    Ok(keys.iter().filter_map(of).collect())
}

/// What the through link of `R` adds for one owner (`has_many :jobs, ->(owner) { where(..) }`):
/// its condition on the join rows.
fn link_of_owner<R: ThroughJoin>(owner: &R::Source, to_join: &mut Hop) {
    let Some(scope) = <R::JoinRel as Relation>::OWNER_SCOPE else {
        return;
    };
    let scoped = scope(Query::<R::Join>::raw(), owner).into_ast();
    let link = &mut to_join.scope;
    if link.pending == Some(crate::load::OWNER_ONLY) {
        link.pending = None;
    }
    if let Some(filter) = scoped.filter {
        link.filter = Some(match link.filter.take() {
            Some(own) => own.and(filter),
            None => filter,
        });
    }
    link.order.extend(scoped.order);
    link.limit = scoped.limit.or(link.limit);
    link.offset = scoped.offset.or(link.offset);
    link.joins.extend(scoped.joins);
    link.raw_joins.extend(scoped.raw_joins);
    link.group_by.extend(scoped.group_by);
    link.having = link.having.take().or(scoped.having);
    link.pending = link.pending.or(scoped.pending);
}

/// The join rows of `owner` that `links` names, as a query over the join model: the through link
/// with its condition, order and limit (Rails reads and writes them through its scope).
fn join_query<R>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    links: &Links,
    dialect: crate::error::Dialect,
) -> Result<SelectAst>
where
    R: ThroughJoin,
{
    let link = &to_join.scope;
    if !link.raw_joins.is_empty()
        || !link.group_by.is_empty()
        || link.having.is_some()
        || link.pending.is_some_and(|why| {
            why != crate::load::OWNER_ONLY || <R::JoinRel as Relation>::OWNER_SCOPED
        })
    {
        return Err(Error::Unsupported {
            feature: link.pending.unwrap_or(WRITE_SCOPE_JOINS),
            dialect,
        });
    }
    let mut ast = crate::query::Query::<R::Join>::new().into_ast();
    ast.order.extend(link.order.iter().cloned());
    ast.limit = link.limit.or(ast.limit);
    ast.offset = link.offset.or(ast.offset);
    ast.and_filter(to_join.to_eq(to_join.to_table, owner.to_bind()));
    if let Some((table, column, stored)) = to_join.extra {
        ast.and_filter(
            Node::column(table, column)
                .binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned()))),
        );
    }
    match links {
        Links::All => {}
        Links::Members(members) => ast.and_filter(members.clone()),
        // Rails' `where(person_id: ..)`: `=` for one target, `IN` for several, `1=0` for none.
        Links::Targets(targets) => ast.and_filter(match targets.as_slice() {
            [one] => to_target.source_eq(to_join.to_table, one.clone()),
            many => crate::load::in_keys(
                to_target.source_node(to_join.to_table),
                many.iter().cloned(),
            ),
        }),
    }
    // A polymorphic source reaches the join rows of its own type only.
    if let Some((table, column, stored)) = to_target.extra
        && table == to_join.to_table
    {
        ast.and_filter(
            Node::column(table, column)
                .binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned()))),
        );
    }
    // Rails reads the through link with its scope (`has_one :current_membership` is
    // `type = 1`): a writer only touches the join rows the link itself reaches.
    if let Some(filter) = link.filter.clone() {
        ast.and_filter(filter);
    }
    Ok(ast)
}

/// The `WHERE` of a statement that writes the join rows of `ast`: a limited link names its rows
/// by key, as every bulk write does.
fn written_rows<J: Model>(
    mut ast: SelectAst,
    dialect: crate::error::Dialect,
) -> Result<Option<Node>> {
    if ast.limit.is_none() && ast.offset.is_none() {
        ast.order.clear();
        return Ok(ast.filter);
    }
    super::bulk_filter(crate::facts::facts::<J>(), ast, "delete_all", dialect)
}

async fn join_rows<R, E>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    links: &Links,
    db: &E,
) -> Result<Vec<<R as ThroughJoin>::Join>>
where
    R: ThroughJoin,
    E: Executor,
{
    refuse_scope_joins([to_join, to_target], db)?;
    let ast = join_query::<R>(to_join, to_target, owner, links, db.dialect())?;
    fetch_models::<R::Join, E>(ast, db).await
}

/// `delete_all` of join rows nothing watches: one statement, no read (Rails `delete_records`).
const fn unwatched<R: ThroughJoin>(how: Option<Dependent>) -> bool {
    matches!(how, None | Some(Dependent::DeleteAll))
        && !<R::Join as Model>::COUNTS
        && super::graph::removes_plainly::<R>()
}

/// Rails' `delete_all` of the join rows (`collection.delete` / `clear` of a `through` with no
/// `dependent: :destroy`): one `DELETE`, no read of the rows first, by the targets' keys
/// (`delete_records`, see [`records_query`]) or by the condition the members are read with.
/// Answers how many went.
async fn delete_join_rows<R, E>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    links: &Links,
    db: &E,
) -> Result<u64>
where
    R: ThroughJoin,
    E: Executor,
{
    refuse_scope_joins([to_join, to_target], db)?;
    let ast = match links {
        Links::Targets(_) => records_query::<R>(to_join, to_target, owner, links, db.dialect())?,
        _ => join_query::<R>(to_join, to_target, owner, links, db.dialect())?,
    };
    let statement = crate::render::delete(
        &DeleteAst {
            table: <R::Join as Model>::TABLE,
            filter: written_rows::<R::Join>(ast, db.dialect())?,
        },
        db.dialect(),
    )?
    .labelled(<R::Join as Model>::NAME, crate::ast::StatementKind::Destroy);
    db.__execute(statement).await
}

/// Rails' `delete_records(records, :nullify)` (`has_many_through_association.rb`): the targets
/// name the join rows, which lose their target key in one `scope.update_all(fk => nil)`; no join
/// row is read and no join-row callback runs. `delete(target)` names the target in hand and fires
/// the remove callbacks on it; `clear` (`delete_or_nullify_all_records`) first loads the
/// collection (`load_target`), and an empty one still sends the `UPDATE` (`AND 1=0`). The owner's
/// own counter then moves by the rows written, `0` included (`update_counter(-count)`).
#[allow(clippy::too_many_arguments, reason = "fixed facts of one unlink")]
async fn nullify_through<R, E>(
    owner_row: &R::Source,
    hops: &(Hop, Hop),
    owner: &R::Key,
    counted: &<R::Source as Keyed>::Key,
    target: Option<Bind>,
    named: Option<&R::Target>,
    db: &E,
) -> Result<u64>
where
    R: ThroughJoin,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
    E: Executor,
{
    let keys: Vec<Bind> = match target {
        Some(bind) => vec![bind],
        None => loaded_keys::<R, E>(owner_row, owner, &hops.1, db).await?,
    };
    if let Some(gone) = named {
        hooks!(before_remove::<R>(
            owner_row,
            super::graph::Member::Stored(gone),
            db
        ));
    }
    let n = nullify_links::<R, E>(hops, owner, counted, keys, db).await?;
    if let Some(gone) = named {
        hooks!(after_remove::<R>(
            owner_row,
            super::graph::Member::Stored(gone),
            db
        ));
    }
    Ok(n)
}

/// Clear the links to the targets with these keys, and move the counts as Rails' `delete_records` does: the one a join
/// row's `belongs_to` keeps on each target, then the owner's own.
async fn nullify_links<R, E>(
    hops: &(Hop, Hop),
    owner: &R::Key,
    counted: &<R::Source as Keyed>::Key,
    targets: Vec<Bind>,
    db: &E,
) -> Result<u64>
where
    R: ThroughJoin,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
    E: Executor,
{
    let link = hops.1.source_cols();
    let on_target = R::Join::__counted_parents()
        .into_iter()
        .find(|c| c.table == <R::Target as Model>::TABLE && c.link == link);
    let links = Links::Targets(targets.clone());
    let n = nullify_join_rows::<R, E>(&hops.0, &hops.1, owner, &links, db).await?;
    if let Some(count) = on_target.filter(|_| !targets.is_empty()) {
        let table = <R::Target as Model>::TABLE;
        let named = crate::load::in_keys(hops.1.to_node(table), targets.into_iter());
        super::counters::write_unchecked::<R::Target, E>(
            &[(count.column, -1)],
            &[],
            None,
            db.now(),
            Some(named),
            db,
        )
        .await?;
    }
    if let Some(column) = R::counter() {
        let by = -i64::try_from(n).unwrap_or(i64::MAX);
        super::counters::bump::<R::Source, E>(column, by, counted, db).await?;
    }
    Ok(n)
}

/// The `UPDATE` of [`nullify_through`]: `SET fk = NULL` (each component of a composite link the
/// owner side does not also name), a locked join model's version moved up by one as
/// `update_all` does, `WHERE` the join scope, the target keys (`=` for one, `IN` for several,
/// `1=0` for none) and then the through scope's own attributes again (`through_scope_attributes`:
/// the polymorphic type of an `as:` link).
async fn nullify_join_rows<R, E>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    links: &Links,
    db: &E,
) -> Result<u64>
where
    R: ThroughJoin,
    E: Executor,
{
    refuse_scope_joins([to_join, to_target], db)?;
    let ast = records_query::<R>(to_join, to_target, owner, links, db.dialect())?;
    let mut sets: Vec<(&'static str, Node)> = nullified_link_columns(to_join, to_target, true)
        .into_iter()
        .map(|column| {
            (
                column,
                Node::Bind(null_bind(crate::facts::facts::<R::Join>(), column)),
            )
        })
        .collect();
    sets.extend(super::lock_moved(crate::facts::facts::<R::Join>()));
    let statement = crate::render::update(
        &UpdateAst {
            table: <R::Join as Model>::TABLE,
            sets,
            filter: written_rows::<R::Join>(ast, db.dialect())?,
            returning: Vec::new(),
        },
        db.dialect(),
    )?
    .labelled(
        <R::Join as Model>::NAME,
        crate::ast::StatementKind::UpdateAll,
    );
    db.__execute(statement).await
}

/// The join rows Rails' `delete_records(records, ..)` writes: the through link's scope, the
/// target keys (`=` for one, `IN` for several, `1=0` for none), then the through scope's own
/// attributes again (`where(through_scope_attributes)`: the polymorphic type of an `as:` link).
fn records_query<R>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    links: &Links,
    dialect: crate::error::Dialect,
) -> Result<SelectAst>
where
    R: ThroughJoin,
{
    let mut ast = join_query::<R>(to_join, to_target, owner, links, dialect)?;
    if let Some((table, column, stored)) = to_join.extra {
        ast.and_filter(
            Node::column(table, column)
                .binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned()))),
        );
    }
    Ok(ast)
}

/// The keys `clear` names its join rows by: Rails' `delete_or_nullify_all_records` loads the
/// collection (`load_target`) and passes it to `delete_records`.
async fn loaded_keys<R, E>(
    owner_row: &R::Source,
    owner: &R::Key,
    to_target: &Hop,
    db: &E,
) -> Result<Vec<Bind>>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    crate::query::related_query_of::<R>(owner_row, owner)
        .__in_all(db)
        .await?
        .iter()
        .map(|t| join_target_bind::<R>(to_target, t))
        .collect()
}

/// The join-row columns that link to the target: every component of a composite link, except one
/// the link to the owner also names when `nullify` clears them (`blog_id` of a sharded join row
/// keeps the row attached to its owner).
fn nullified_link_columns(to_join: &Hop, to_target: &Hop, nullify: bool) -> Vec<&'static str> {
    if nullify && to_target.is_composite() {
        let owner_side = to_join.to_cols();
        to_target
            .source_cols()
            .into_iter()
            .filter(|column| !owner_side.contains(column))
            .collect()
    } else {
        vec![to_target.from_col]
    }
}

/// The owner's own counter of a `through` (`counter_cache = col`): Rails moves it when the join
/// rows go by `destroy` (`dependent: :destroy`) or `nullify`.
#[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
async fn move_counter<R, E>(
    owner: &<R::Source as Keyed>::Key,
    removed: usize,
    how: Option<Dependent>,
    db: &E,
) -> Result<()>
where
    R: ThroughJoin,
    R::Source: Keyed + Writable,
    E: Executor,
{
    if let (Some(column), Some(Dependent::Delete | Dependent::Nullify), true) =
        (R::counter(), how, removed > 0)
    {
        super::counters::bump::<R::Source, E>(column, -(removed as i64), owner, db).await?;
    }
    Ok(())
}

/// Insert a join row between the add callbacks of the relation that leads to it (Rails builds it
/// with `through_association.build`).
async fn insert_join<R, E>(
    owner: &R::Source,
    values: Vec<(&'static str, Bind)>,
    db: &E,
) -> Result<R::Join>
where
    R: ThroughJoin,
    E: Executor,
{
    if super::graph::adds_plainly::<R::JoinRel>() {
        return insert_in::<R::Join, E>(values, db).await;
    }
    let new = |values| super::graph::Member::New(super::graph::NewValues::of(values));
    hooks!(before_add::<R::JoinRel>(owner, new(&values), db));
    let joined = insert_in::<R::Join, E>(values.clone(), db).await?;
    hooks!(after_add::<R::JoinRel>(owner, new(&values), db));
    Ok(joined)
}

async fn remove_join_rows<J: Joined, E: Executor>(
    rows: &[J],
    to_join: &Hop,
    to_target: &Hop,
    how: Option<Dependent>,
    db: &E,
) -> Result<()> {
    // `nullify` sets the join row's foreign-key columns NULL: every component of the link to the
    // target, except one the link to the owner also names (`blog_id` of a sharded join row), which
    // keeps the row attached to its owner.
    let columns = nullified_link_columns(to_join, to_target, how == Some(Dependent::Nullify));
    J::Rows::remove(rows, &columns, how, db).await
}

/// [`JoinRows::remove`] for a keyed join.
async fn remove_keyed_rows<J: Keyed + Writable, E: Executor>(
    rows: &[J],
    columns: &[&'static str],
    how: Option<Dependent>,
    db: &E,
) -> Result<()> {
    for row in rows {
        match how {
            Some(Dependent::Delete) => delete_record::<J, E>(row, db).await?,
            Some(Dependent::Nullify) => {
                let sets = columns
                    .iter()
                    .map(|&column| (column, null_bind(crate::facts::facts::<J>(), column)))
                    .collect::<Vec<_>>();
                if !sets.is_empty() {
                    write_columns::<J, E>(row, sets, true, true, db).await?;
                }
            }
            _ => {
                let gone = delete_by_key::<J, E>(row, db).await?;
                // Rails' `delete_all` of join rows moves the counter the join keeps on the owner.
                if J::COUNTS && gone > 0 {
                    row.__count_parents(None, -1, false, db).await?;
                }
            }
        }
    }
    Ok(())
}

/// What `record.assoc(Rel)` answers for a `has_many … through` over one plain link. Its size comes
/// from a `counter_cache` as [`HasManyOf`]'s does.
pub struct ThroughManyOf<'a, R: Relation> {
    owner: &'a R::Source,
    /// Whether the owner is strict-loading.
    strict: bool,
    moves: Moves,
}

strictly!(ThroughManyOf);

impl<R: Relation> Clone for ThroughManyOf<'_, R> {
    fn clone(&self) -> Self {
        Self {
            owner: self.owner,
            strict: self.strict,
            moves: self.moves.clone(),
        }
    }
}

/// Rails compares two association objects by identity: the same association of the same owner.
impl<R: Relation> PartialEq for ThroughManyOf<'_, R> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.owner, other.owner)
    }
}

impl<'a, R: Relation> ThroughManyOf<'a, R> {
    #[doc(hidden)]
    pub fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
            moves: Moves::of::<R>(),
        }
    }

    /// Rails `proxy_association`: the association itself.
    #[must_use]
    pub fn proxy_association(&self) -> Self {
        self.clone()
    }

    /// Rails `proxy_association.owner`: the record this collection belongs to.
    #[must_use]
    pub const fn owner(&self) -> &'a R::Source {
        self.owner
    }
}

#[loco_orm_macros::terminals]
impl<R> ThroughManyOf<'_, R>
where
    R: ThroughJoin,
    R::Via: ThroughSource,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// A create shape for the target (`post.people.build`) with the relation's `before_add` /
    /// `after_add` callbacks run on it as a new record; nothing is written.
    pub fn build_added<N: PartialRow<R::Target>>(&self, new: N) -> Result<Built<R::Target>> {
        let values = new.__partial();
        super::graph::added_new::<R>(self.owner, &values)?;
        Ok(Built::new(values))
    }

    /// Drop a record [`build_added`](Self::build_added) shaped (`post.people = [..]` replacing
    /// an unsaved member): the relation's `before_remove` / `after_remove` run on it as a new
    /// record; nothing is written.
    pub fn discard_built(&self, built: &Built<R::Target>) -> Result<()> {
        super::graph::removed_new::<R>(self.owner, built.values())
    }

    /// Insert the target (`post.tags.create(..)`), then the join row that links it. Answers
    /// the target.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>,
        N: NewRow<R::Target>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            owner: &R::Key,
            values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: ThroughJoin,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            hooks!(before_add::<R>(
                owner_row,
                super::graph::Member::New(super::graph::NewValues::of(&values)),
                db
            ));
            let target = insert_in::<R::Target, E>(values, db).await?;
            let join = join_values::<R>(
                &hops.0,
                &hops.1,
                owner,
                join_target_bind::<R>(&hops.1, &target)?,
            );
            insert_join::<R, E>(owner_row, join, db).await?;
            hooks!(after_add::<R>(
                owner_row,
                super::graph::Member::Stored(&target),
                db
            ));
            Ok(target)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let mut values = new.__values();
        // The equalities of the through relation's scope fill what `new` leaves out
        // (`has_many :vips, -> { where(vip: true) }, through: ..` builds a vip), as `build` does.
        crate::write::apply_scope::<R::Target>(
            &mut values,
            &related_query::<R>(&key).scope_for_create().into_values(),
        );
        let values = settled::<R::Target, _>(values).await?;
        self.moves.note(1);
        watch::one(async { in_tx!(db, run::<R, _>; self.owner, &hops, &key, values) }).await
    }

    /// Link `target` to this owner (`post.tags << tag`): insert the join row and answer it.
    /// The join model's other required columns need defaults.
    pub async fn push<E>(&self, target: &R::Target, db: &E) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        let join = join_values::<R>(
            &to_join,
            &to_target,
            &self.key(),
            join_target_bind::<R>(&to_target, target)?,
        );
        self.linked(target, join, db).await
    }

    /// Link every target (`post.tags.concat(a, b)`): a join row each, in one transaction, and answer the join rows.
    pub async fn push_all<E>(&self, targets: &[R::Target], db: &E) -> Result<Vec<R::Join>>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        async fn run<R, E>(
            owner: &R::Source,
            targets: &[R::Target],
            rows: Vec<Vec<(&'static str, Bind)>>,
            db: &E,
        ) -> Result<Vec<R::Join>>
        where
            R: ThroughJoin,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let mut joined = Vec::with_capacity(rows.len());
            for (target, mut values) in targets.iter().zip(rows) {
                hooks!(before_add::<R>(
                    owner,
                    super::graph::Member::Stored(target),
                    db
                ));
                super::scope_defaults::<R::Join>(&mut values);
                joined.push(insert_join::<R, E>(owner, values, db).await?);
                hooks!(after_add::<R>(
                    owner,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            Ok(joined)
        }
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        let key = self.key();
        let mut rows = Vec::with_capacity(targets.len());
        for target in targets {
            let bind = join_target_bind::<R>(&to_target, target)?;
            let values = join_values::<R>(&to_join, &to_target, &key, bind);
            rows.push(settled::<R::Join, _>(values).await?);
        }
        self.moves.note(targets.len());
        in_tx!(db, run::<R, _>; self.owner, targets, rows)
    }

    /// Insert the join row of `target` between the add callbacks; one transaction when an
    /// `after_add` may undo it.
    async fn linked<E>(
        &self,
        target: &R::Target,
        values: Vec<(&'static str, Bind)>,
        db: &E,
    ) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        async fn run<R, E>(
            owner: &R::Source,
            target: &R::Target,
            mut values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Join>
        where
            R: ThroughJoin,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            hooks!(before_add::<R>(
                owner,
                super::graph::Member::Stored(target),
                db
            ));
            super::scope_defaults::<R::Join>(&mut values);
            let joined = insert_join::<R, E>(owner, values, db).await?;
            hooks!(after_add::<R>(
                owner,
                super::graph::Member::Stored(target),
                db
            ));
            Ok(joined)
        }
        self.moves.note(1);
        if one_statement::<R::Join>()
            && super::graph::one_add::<R>()
            && super::graph::one_add::<R::JoinRel>()
        {
            return run::<R, E>(self.owner, target, values, db).await;
        }
        let values = settled::<R::Join, _>(values).await?;
        watch::one(async { in_tx!(db, run::<R, _>; self.owner, target, values) }).await
    }

    /// [`push`](Self::push) with attributes on the join row
    /// (`post.people.where(readers: { skimmer: true }).create(..)` writes `skimmer` on the
    /// join): `joins` is the join model's shape, completed with the two keys.
    pub async fn push_with<E, N>(&self, target: &R::Target, join: N, db: &E) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
        N: PartialRow<R::Join>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        let mut values = join.__partial();
        extend_missing(
            &mut values,
            join_values::<R>(
                &to_join,
                &to_target,
                &self.key(),
                join_target_bind::<R>(&to_target, target)?,
            ),
        );
        self.linked(target, values, db).await
    }

    /// [`create`](Self::create) with attributes on the join row.
    pub async fn create_with<E, N, J>(&self, new: N, join: J, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>,
        N: NewRow<R::Target>,
        J: PartialRow<R::Join>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            owner: &R::Key,
            values: Vec<(&'static str, Bind)>,
            mut join: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: ThroughJoin,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            hooks!(before_add::<R>(
                owner_row,
                super::graph::Member::New(super::graph::NewValues::of(&values)),
                db
            ));
            let target = insert_in::<R::Target, E>(values, db).await?;
            extend_missing(
                &mut join,
                join_values::<R>(
                    &hops.0,
                    &hops.1,
                    owner,
                    join_target_bind::<R>(&hops.1, &target)?,
                ),
            );
            insert_join::<R, E>(owner_row, join, db).await?;
            hooks!(after_add::<R>(
                owner_row,
                super::graph::Member::Stored(&target),
                db
            ));
            Ok(target)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let values = settled::<R::Target, _>(new.__values()).await?;
        let join = settled::<R::Join, _>(join.__partial()).await?;
        self.moves.note(1);
        watch::one(async { in_tx!(db, run::<R, _>; self.owner, &hops, &key, values, join) }).await
    }

    /// Unlink `target` (`post.tags.delete(tag)`): the join rows between the two are taken
    /// out as `dependent` says: `delete` destroys each, `nullify` clears the target key on
    /// them, otherwise they are deleted. The target row stays. Answers how many join rows.
    pub async fn delete<E>(&self, target: &R::Target, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        self.unlink(db, Some(target), <R as ThroughJoin>::DEPENDENT)
            .await
    }

    /// Unlink `target` by destroying each join row through its own delete, whatever
    /// `dependent` says (`collection.destroy`).
    pub async fn destroy<E>(&self, target: &R::Target, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        self.unlink(db, Some(target), Some(Dependent::Delete)).await
    }

    /// Unlink every target the association reads by destroying each join row through its own delete
    /// (`collection.destroy_all`). The targets stay; each one runs the remove callbacks. Answers how many join rows.
    pub async fn destroy_all<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        async fn run<R, E>(owner: &R::Source, db: &E) -> Result<u64>
        where
            R: ThroughJoin,
            R::Via: ThroughSource,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            use super::graph::Member;
            let targets = ThroughManyOf::<R>::__new(owner);
            // Rails' `destroy(load_target)`. Without a callback nothing asks for the targets.
            let gone = if super::graph::removes_plainly::<R>() {
                Vec::new()
            } else {
                targets.related().__in_all(db).await?
            };
            for target in &gone {
                hooks!(before_remove::<R>(owner, Member::Stored(target), db));
            }
            let rows = targets.unlink(db, None, Some(Dependent::Delete)).await?;
            for target in &gone {
                hooks!(after_remove::<R>(owner, Member::Stored(target), db));
            }
            Ok(rows)
        }
        in_tx!(db, run::<R, _>; self.owner)
    }

    /// Unlink every target the association reads (`collection.clear`): their join rows are
    /// deleted. A scoped association leaves the join rows of targets outside its scope.
    pub async fn clear<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        let how = match <R as ThroughJoin>::DEPENDENT {
            Some(Dependent::Nullify) => Some(Dependent::Nullify),
            _ => Some(Dependent::DeleteAll),
        };
        self.unlink(db, None, how).await
    }

    /// Unlink the targets with these keys (Rails `post.tags.delete(1, 2)`) as
    /// [`delete`](Self::delete) does, without reading them: they are read only when the relation has
    /// remove callbacks, or links to another column than their key. A key that is not in the
    /// collection is left alone, where Rails raises `RecordNotFound`. Answers how many join rows.
    pub async fn delete_ids<E, K>(
        &self,
        keys: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        let keys: Vec<<R::Target as Keyed>::Key> = keys.into_iter().map(Into::into).collect();
        match db.__pool() {
            Some(pool) => {
                pool.transaction(async |tx| self.unlink_keys(&keys, tx).await)
                    .await
            }
            None => self.unlink_keys(&keys, db).await,
        }
    }

    async fn unlink_keys<E: Executor>(
        &self,
        keys: &[<R::Target as Keyed>::Key],
        db: &E,
    ) -> Result<u64> {
        let how = <R as ThroughJoin>::DEPENDENT;
        let (_, to_target) = through_hops::<R>(db.dialect())?;
        let mut gone = 0;
        if super::graph::removes_plainly::<R>()
            && to_target.to_cols() == <R::Target as Keyed>::KEY_COLUMNS
        {
            for key in keys {
                gone += self.unlink_bind(db, Some(key.to_bind()), None, how).await?;
            }
        } else {
            for target in members::<R, E>(self.owner, &self.key(), Some(keys), db).await? {
                gone += self.unlink(db, Some(&target), how).await?;
            }
        }
        Ok(gone)
    }

    async fn unlink<E>(
        &self,
        db: &E,
        target: Option<&R::Target>,
        how: Option<Dependent>,
    ) -> Result<u64>
    where
        E: Executor,
    {
        let bind = match target {
            Some(row) => {
                let (_, to_target) = through_hops::<R>(db.dialect())?;
                Some(join_target_bind::<R>(&to_target, row)?)
            }
            None => None,
        };
        self.unlink_bind(db, bind, target, how).await
    }

    /// Take the join rows of `target` out, or every join row; `named` is the target itself, for the
    /// remove callbacks.
    async fn unlink_bind<E>(
        &self,
        db: &E,
        target: Option<Bind>,
        named: Option<&R::Target>,
        how: Option<Dependent>,
    ) -> Result<u64>
    where
        E: Executor,
    {
        let (mut to_join, to_target) = through_hops::<R>(db.dialect())?;
        link_of_owner::<R>(self.owner, &mut to_join);
        #[allow(clippy::too_many_arguments, reason = "local helper, fixed facts")]
        #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            owner: &R::Key,
            counted: &<R::Source as Keyed>::Key,
            target: Option<Bind>,
            how: Option<Dependent>,
            named: Option<&R::Target>,
            db: &E,
        ) -> Result<u64>
        where
            R: ThroughJoin,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            if how == Some(Dependent::Nullify) {
                return Box::pin(nullify_through::<R, E>(
                    owner_row, hops, owner, counted, target, named, db,
                ))
                .await;
            }
            // `clear` names no target: the join rows of the members go (Rails' `load_target`).
            let links = match target {
                Some(bind) => Links::Targets(vec![bind]),
                None => member_links::<R, E>(owner_row, &hops.1, owner, db).await?,
            };
            if unwatched::<R>(how) {
                let n = Box::pin(delete_join_rows::<R, E>(
                    &hops.0, &hops.1, owner, &links, db,
                ))
                .await?;
                Box::pin(move_counter::<R, E>(counted, n as usize, how, db)).await?;
                return Ok(n);
            }
            let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, &links, db).await?;
            // The record named runs its remove callbacks, linked or not. `clear` is Rails' `delete_all`: it fires
            // none.
            if let Some(gone) = named {
                hooks!(before_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(gone),
                    db
                ));
            }
            remove_join_rows::<R::Join, E>(&rows, &hops.0, &hops.1, how, db).await?;
            move_counter::<R, E>(counted, rows.len(), how, db).await?;
            if let Some(gone) = named {
                hooks!(after_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(gone),
                    db
                ));
            }
            Ok(rows.len() as u64)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let counted = Keyed::key(self.owner);
        if target.is_some() {
            self.moves.note(1);
        } else {
            self.moves.lose();
        }
        in_tx!(db, run::<R, _>; self.owner, &hops, &key, &counted, target, how, named)
    }

    /// Make the collection exactly `targets` (`post.tags = [..]`): join rows of targets that
    /// are not in the list go (as in [`delete`](Self::delete)), the missing ones are
    /// inserted. Answers how many join rows were added.
    pub async fn replace<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        self.replace_in(None, targets, db).await
    }

    /// [`replace`](Self::replace) for an owner that already holds the collection (`post.people`
    /// loaded): `held` is that target. No read of the join rows is sent: the targets of `held`
    /// that leave (Rails' `difference`, occurrence by occurrence) are unlinked as
    /// [`delete`](Self::delete) does, by key, and the missing ones are inserted (Rails `replace`
    /// over a loaded target).
    pub async fn replace_over<E>(
        &self,
        held: &[R::Target],
        targets: &[R::Target],
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
    {
        self.replace_in(Some(held), targets, db).await
    }

    /// [`set_ids`](Self::set_ids) on the executor a graph already holds (its transaction).
    pub(super) async fn set_ids_in<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> Result<u64> {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows = rows_for_ids::<R::Target, E>(ids, db).await?;
        // A new owner holds none, so none of the links another relation wrote leaves.
        let held: Option<&[R::Target]> = if fresh { Some(&[]) } else { None };
        self.replace_in(held, &rows, db).await
    }

    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    async fn replace_in<E: Executor>(
        &self,
        held: Option<&[R::Target]>,
        targets: &[R::Target],
        db: &E,
    ) -> Result<u64> {
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let (mut to_join, to_target) = through_hops::<R>(db.dialect())?;
        link_of_owner::<R>(self.owner, &mut to_join);
        /// Link the targets at `joining`, one join row each.
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn link_missing<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            owner: &R::Key,
            targets: &[R::Target],
            wanted: &[Bind],
            joining: &[usize],
            db: &E,
        ) -> Result<()>
        where
            R: ThroughJoin,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            for &at in joining {
                let target = super::graph::Member::Stored(&targets[at]);
                hooks!(before_add::<R>(owner_row, target, db));
                let join = join_values::<R>(&hops.0, &hops.1, owner, wanted[at].clone());
                insert_join::<R, E>(owner_row, join, db).await?;
                let target = super::graph::Member::Stored(&targets[at]);
                hooks!(after_add::<R>(owner_row, target, db));
            }
            Ok(())
        }
        #[allow(clippy::too_many_arguments, reason = "local helper, fixed facts")]
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            owner: &R::Key,
            counted: &<R::Source as Keyed>::Key,
            held: Option<&[R::Target]>,
            targets: &[R::Target],
            db: &E,
        ) -> Result<u64>
        where
            R: ThroughJoin,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let how = <R as ThroughJoin>::DEPENDENT;
            let wanted: Vec<Bind> = targets
                .iter()
                .map(|t| join_target_bind::<R>(&hops.1, t))
                .collect::<Result<_>>()?;
            // The members, one per join row, and the join rows when they were read as such.
            let (had, current) = if let Some(held) = held {
                let had = held
                    .iter()
                    .map(|t| join_target_bind::<R>(&hops.1, t))
                    .collect::<Result<Vec<Bind>>>()?;
                (had, None)
            } else {
                match member_links::<R, E>(owner_row, &hops.1, owner, db).await? {
                    Links::Targets(had) => (had, None),
                    links => {
                        let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, &links, db).await?;
                        let had = rows
                            .iter()
                            .filter_map(|row| join_row_target::<R::Join>(row, &hops.1));
                        let had = loaded_once(&hops.1, had.collect());
                        (had, Some(rows))
                    }
                }
            };
            let (leaving, keys, joining) = replaced(&had, &wanted);
            let gone: Vec<R::Target> = if let Some(held) = held {
                leaving.iter().map(|&i| held[i].clone()).collect()
            } else {
                let keys: Vec<Bind> = leaving.iter().map(|&i| had[i].clone()).collect();
                leaving_targets::<R, E>(&hops.1, &keys, db).await?
            };
            for target in &gone {
                hooks!(before_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            if !keys.is_empty() && how == Some(Dependent::Nullify) {
                Box::pin(nullify_links::<R, E>(hops, owner, counted, keys, db)).await?;
            } else if !keys.is_empty() {
                // Rails' `delete_records`: the leaving links go in one `DELETE` by key, unless
                // something watches the join rows.
                let watched = !unwatched::<R>(how);
                let gone: HashSet<BindKey> = keys.iter().map(bkey).collect();
                let rows = match current {
                    Some(rows) if watched => Some(
                        rows.into_iter()
                            .filter(|row| {
                                join_row_target::<R::Join>(row, &hops.1)
                                    .is_some_and(|key| gone.contains(&bkey(&key)))
                            })
                            .collect(),
                    ),
                    _ => None,
                };
                let links = Links::Targets(keys);
                if watched {
                    let rows = match rows {
                        Some(rows) => rows,
                        None => join_rows::<R, E>(&hops.0, &hops.1, owner, &links, db).await?,
                    };
                    remove_join_rows::<R::Join, E>(&rows, &hops.0, &hops.1, how, db).await?;
                    move_counter::<R, E>(counted, rows.len(), how, db).await?;
                } else {
                    Box::pin(delete_join_rows::<R, E>(
                        &hops.0, &hops.1, owner, &links, db,
                    ))
                    .await?;
                }
            }
            for target in &gone {
                hooks!(after_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            link_missing::<R, E>(owner_row, hops, owner, targets, &wanted, &joining, db).await?;
            Ok(joining.len() as u64)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let counted = Keyed::key(self.owner);
        self.moves.lose();
        in_tx_nested!(db, run::<R, _>; self.owner, &hops, &key, &counted, held, targets)
    }

    /// `author.essay_category_ids = [..]` over a source `belongs_to(.., primary_key = column)`: the
    /// ids are values of that `column` (Rails reads the source's association primary key), found
    /// in one statement, `NotFound` when one has no row, then [`replace`](Self::replace)d in.
    pub async fn set_ids_by<E, C, V>(
        &self,
        column: C,
        ids: impl IntoIterator<Item = V> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
        C: crate::model::Column<Model = R::Target> + crate::expr::IntoExpr,
        V: crate::expr::Value<C, <C as crate::expr::IntoExpr>::Type>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let mut binds: Vec<Bind> = Vec::new();
        for id in ids {
            let bind = id.into_bind();
            if !binds.contains(&bind) {
                binds.push(bind);
            }
        }
        if binds.is_empty() {
            return self.__in_replace(&[], db).await;
        }
        let mut ast = crate::query::Query::<R::Target>::new().into_ast();
        ast.and_filter(Node::In {
            expr: Box::new(crate::expr::IntoExpr::into_node(column)),
            list: binds.iter().cloned().map(Node::Bind).collect(),
            negated: false,
        });
        let rows = fetch_models::<R::Target, E>(ast, db).await?;
        if rows.len() != binds.len() {
            let found: Vec<Bind> = rows
                .iter()
                .filter_map(|row| crate::model::bind_of(row, C::NAME))
                .collect();
            let missing: Vec<Bind> = binds
                .iter()
                .filter(|bind| !found.contains(bind))
                .cloned()
                .collect();
            return Err(crate::model::values_missing(
                <R::Target as Model>::NAME,
                vec![C::NAME],
                &binds,
                rows.len(),
                &missing,
                None,
            ));
        }
        self.__in_replace(&rows, db).await
    }

    /// `post.tag_ids = [..]`: find the rows (`NotFound` when one is missing) and
    /// [`replace`](Self::replace) the collection with them.
    pub async fn set_ids<E, K>(
        &self,
        ids: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write> + Suits<<R::Source as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows =
            rows_for_ids::<R::Target, E>(ids.into_iter().map(Into::into).collect(), db).await?;
        self.__in_replace(&rows, db).await
    }
}

/// What `record.assoc(Rel)` answers for a `has_one … through` over one plain link.
pub struct ThroughOneOf<'a, R: Relation> {
    owner: &'a R::Source,
    /// Whether the owner is strict-loading.
    strict: bool,
}

strictly!(ThroughOneOf);

impl<'a, R: Relation> ThroughOneOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
        }
    }
}

#[loco_orm_macros::terminals]
impl<R> ThroughOneOf<'_, R>
where
    R: ThroughJoin,
    R::Target: Keyed + Writable,
{
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// `member.reload_club`: the owner's current target through its join row, read again.
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        self.may_load(db)?;
        db.__dirty_cache();
        crate::query::related_query::<R>(&self.key())
            .__in_first(db)
            .await
    }
}

#[loco_orm_macros::terminals]
impl<R> ThroughOneOf<'_, R>
where
    R: ThroughJoin,
    R::Via: ThroughSource,
    R::Target: Keyed + Writable,
{
    /// Rails `HasOneThroughAssociation#create_through_record` loads the join row, so that is what a strict
    /// owner refuses.
    fn may_link<E: Executor>(&self, db: &E) -> Result<()> {
        refuse_lazy::<R::JoinRel, E>(crate::model::refuses_lazy::<R::JoinRel>(self.strict), db)
    }

    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    fn writer_key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// Point the owner's join row at `target` (`member.club = club`): an existing join row is
    /// updated (so a join row with extra columns is kept), else one is inserted. Answers the
    /// join row.
    pub async fn set<E>(&self, target: &R::Target, db: &E) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        self.may_link(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let (mut to_join, to_target) = through_hops::<R>(db.dialect())?;
        link_of_owner::<R>(self.owner, &mut to_join);
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            hops: &(Hop, Hop),
            owner: &R::Key,
            target: Bind,
            db: &E,
        ) -> Result<R::Join>
        where
            R: ThroughJoin,
            E: Executor,
        {
            let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, &Links::All, db).await?;
            if let Some(row) = rows.first() {
                <R::Join as Joined>::Rows::retarget(row, retarget_sets(hops, target), db).await
            } else {
                let join = join_values::<R>(&hops.0, &hops.1, owner, target);
                insert_in::<R::Join, E>(join, db).await
            }
        }
        let target = join_target_bind::<R>(&to_target, target)?;
        let hops = (to_join, to_target);
        let key = self.writer_key();
        watch::one(async { in_tx!(db, run::<R, _>; &hops, &key, target) }).await
    }

    /// Insert the target, then link it (`member.create_club(..)`). Answers the target.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>,
        N: NewRow<R::Target>,
    {
        self.may_link(db)?;
        report_method::<R, E>(db, crate::ast::MethodKind::Create)?;
        let target = super::insert::<R::Target, E>(new.__values(), db).await?;
        self.__in_set(&target, db).await?;
        Ok(target)
    }

    /// `member.club = nil`: the join row is destroyed (Rails). Answers whether there was one.
    pub async fn clear<E>(&self, db: &E) -> Result<bool>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        self.may_link(db)?;
        let (mut to_join, to_target) = through_hops::<R>(db.dialect())?;
        link_of_owner::<R>(self.owner, &mut to_join);
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(hops: &(Hop, Hop), owner: &R::Key, db: &E) -> Result<bool>
        where
            R: ThroughJoin,
            E: Executor,
        {
            let mut rows = join_rows::<R, E>(&hops.0, &hops.1, owner, &Links::All, db).await?;
            // The record the link reads, not every row that matches it.
            rows.truncate(1);
            remove_join_rows::<R::Join, E>(&rows, &hops.0, &hops.1, Some(Dependent::Delete), db)
                .await?;
            Ok(!rows.is_empty())
        }
        let hops = (to_join, to_target);
        let key = self.writer_key();
        in_tx!(db, run::<R, _>; &hops, &key)
    }
}

// ---- collection reads and the loaded collection --------------------------------

/// One member of a collection's target: a stored row, or a new record built with
/// [`Collection::build`] and not saved (Rails' target holds both).
pub enum Entry<T: Model> {
    /// A row the database holds.
    Stored(T),
    /// A shape that was built and not saved.
    Built(Built<T>),
}

impl<T: Model> Entry<T> {
    /// The stored row, if this is one.
    #[must_use]
    pub const fn stored(&self) -> Option<&T> {
        match self {
            Self::Stored(row) => Some(row),
            Self::Built(_) => None,
        }
    }
}

/// A collection read into memory on purpose: `post.assoc(Post::comments).load().await?`.
/// It is a plain value, not a hidden proxy state: nothing loads it behind your back, and
/// `size` answers from the rows when they are loaded, and from the owner's `counter_cache` when
/// the relation declares one. `reset` forgets the rows; `reload` reads them again (Rails `reset`,
/// `reload`, `loaded?`, `size`).
pub struct Collection<R: Relation> {
    key: R::Key,
    rows: Option<Vec<R::Target>>,
    /// The owner's count of its children when this value was made, moved by `append` and `remove`;
    /// `None` without an active `counter_cache`.
    counter: Option<i64>,
    /// The writes sent through the proxy this value came from and through this value.
    moves: Moves,
    /// How many of `moves` the counter follows.
    followed: u64,
    /// The rows as a query, when the relation's scope takes one owner.
    owned: Option<Query<R::Target>>,
    /// Shapes built through `build` and not saved yet: Rails' new records in the target.
    built: Vec<Built<R::Target>>,
    /// The owner of what is built, a [`Bind::Held`]; `None` over more than one link.
    owner: Option<Bind>,
    /// Whether the owner is strict-loading.
    strict: bool,
}

#[loco_orm_macros::terminals]
impl<R> Collection<R>
where
    R: Relation,
    R::Target: Keyed,
{
    fn new(
        owner: &R::Source,
        key: R::Key,
        moves: Moves,
        rows: Option<Vec<R::Target>>,
        strict: bool,
    ) -> Self {
        let query = related_query::<R>(&key)
            .is_owner_only()
            .then(|| owned_query::<R>(owner, &key));
        Self {
            key,
            rows,
            counter: cached_count::<R>(owner).filter(|_| moves.seen() == 0),
            moves,
            followed: 0,
            owned: query,
            built: Vec::new(),
            owner: (R::hops().len() == 1).then(|| super::owner_bind(owner)),
            strict,
        }
    }

    /// The collection as a query.
    fn stored(&self) -> Query<R::Target> {
        match &self.owned {
            Some(query) => query.clone(),
            None => related_query::<R>(&self.key),
        }
    }

    /// The count without a statement: the counter while it follows every write it was told of.
    fn counted(&self) -> Option<i64> {
        let count = self
            .counter
            .filter(|_| self.moves.seen() <= self.followed)?;
        let limit = self.owned.as_ref().and_then(Query::limit_value);
        Some(within_limit(count.max(0), limit))
    }

    /// Move the counter by the row a write of this collection added or took out.
    fn follow(&mut self, by: i64) {
        self.counter = self.counter.map(|n| n.saturating_add(by));
        self.followed = self.moves.seen().min(self.followed.saturating_add(1));
    }

    /// Add a row you have just written to the rows in memory (Rails keeps its target in step
    /// with `<<` and `create`), and to the count of a `counter_cache`. No row is added when the
    /// collection is not loaded.
    pub fn append(&mut self, child: R::Target) {
        self.follow(1);
        if let Some(rows) = &mut self.rows {
            rows.push(child);
        }
    }

    /// Drop the row with `child`'s key from the rows in memory (after `delete`), and from the
    /// count of a `counter_cache`.
    pub fn remove(&mut self, child: &R::Target) {
        let key = child.key();
        let held = self.rows.as_mut().is_none_or(|rows| {
            let before = rows.len();
            rows.retain(|c| c.key() != key);
            rows.len() < before
        });
        if held {
            self.follow(-1);
        }
    }

    /// Rails' in-memory `replace` (`car.bulbs = [..]` on a loaded target whose rows are the
    /// same records): no statement is sent. A row whose key is in `incoming` stays where it was
    /// but becomes the incoming object; a row not in `incoming` leaves; an incoming row not in
    /// the target is appended.
    pub fn replace_in_memory(&mut self, incoming: Vec<R::Target>) {
        let current = self.rows.take().unwrap_or_default();
        let mut rest = incoming;
        let mut out = Vec::with_capacity(current.len());
        for old in current {
            let key = old.key();
            if let Some(at) = rest.iter().position(|n| n.key() == key) {
                out.push(rest.remove(at));
            }
        }
        out.extend(rest);
        self.counter = self.counter.and_then(|_| i64::try_from(out.len()).ok());
        self.rows = Some(out);
    }

    /// Rails `stale_target?` of a collection through a `belongs_to`: the target was loaded for an owner whose link key has
    /// since changed (`book.order = Order.new`), so what is held no longer belongs to the owner as it is now.
    #[must_use]
    pub fn stale_target(&self, owner: &R::Source) -> bool {
        self.loaded() && R::source_key(owner).as_ref() != Some(&self.key)
    }

    /// Whether the rows are in memory (`loaded?`).
    #[must_use]
    pub const fn loaded(&self) -> bool {
        self.rows.is_some()
    }

    /// The rows in memory; empty when not loaded.
    #[must_use]
    pub fn as_slice(&self) -> &[R::Target] {
        self.rows.as_deref().unwrap_or(&[])
    }

    /// How many rows are in memory (Rails `length`); 0 when not loaded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Whether no row is in memory.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// The rows in memory.
    pub fn iter(&self) -> std::slice::Iter<'_, R::Target> {
        self.as_slice().iter()
    }

    /// The first row in memory.
    #[must_use]
    pub fn first(&self) -> Option<&R::Target> {
        self.as_slice().first()
    }

    /// The last row in memory.
    #[must_use]
    pub fn last(&self) -> Option<&R::Target> {
        self.as_slice().last()
    }

    /// Whether the row with `child`'s key is in memory (`include?` on a loaded collection).
    #[must_use]
    pub fn contains(&self, child: &R::Target) -> bool {
        let key = child.key();
        self.as_slice().iter().any(|c| c.key() == key)
    }

    /// The keys of the rows in memory (`ids` on a loaded collection).
    #[must_use]
    pub fn ids(&self) -> Vec<<R::Target as Keyed>::Key> {
        self.as_slice().iter().map(Keyed::key).collect()
    }

    /// The rows, handed over.
    #[must_use]
    pub fn into_vec(self) -> Vec<R::Target> {
        self.rows.unwrap_or_default()
    }

    /// Forget the rows (Rails `reset`): the collection is not loaded until `load`.
    pub fn reset(&mut self) {
        self.rows = None;
    }

    fn may_load<E: Executor>(&self, db: &E) -> Result<()> {
        refuse_lazy::<R, E>(crate::model::refuses_lazy::<R>(self.strict), db)
    }

    /// Read the rows if they are not in memory yet (Rails `load_target`).
    pub async fn load<E: Executor>(&mut self, db: &E) -> Result<&[R::Target]> {
        if self.rows.is_none() {
            self.may_load(db)?;
            self.rows = Some(self.stored().__in_all(db).await?);
        }
        Ok(self.as_slice())
    }

    /// Read the rows again, whether loaded or not (Rails `reload`).
    pub async fn reload<E: Executor>(&mut self, db: &E) -> Result<&[R::Target]> {
        self.may_load(db)?;
        db.__dirty_cache();
        self.rows = Some(self.stored().__in_all(db).await?);
        Ok(self.as_slice())
    }

    /// Rails' `find_nth_or_last` (`second`, `third`, `first(n)` ..): when the collection is loaded
    /// or holds new records (see [`Collection::build`]) the target is loaded (one read, the collection
    /// becomes loaded) and indexed, stored rows first and the new records after them; otherwise one
    /// row is read, in the order [`Query::nth`] gives it, and the collection stays unloaded. `n`
    /// counts from 0.
    pub async fn nth<E: Executor>(&mut self, n: usize, db: &E) -> Result<Option<Entry<R::Target>>>
    where
        R::Target: Clone,
    {
        if self.find_from_target() {
            let stored = self.__in_load(db).await?;
            return Ok(if let Some(row) = stored.get(n) {
                Some(Entry::Stored(row.clone()))
            } else {
                let built = n - stored.len();
                self.built.get(built).cloned().map(Entry::Built)
            });
        }
        self.may_load(db)?;
        let row = self.stored().nth_unchecked(n as u64, db);
        Ok(row.await?.map(Entry::Stored))
    }

    /// The last member of the target (Rails `last`); see [`Collection::nth`].
    pub async fn last_entry<E: Executor>(&mut self, db: &E) -> Result<Option<Entry<R::Target>>>
    where
        R::Target: Clone,
    {
        if self.find_from_target() {
            self.__in_load(db).await?;
            return Ok(match self.built.last() {
                Some(new) => Some(Entry::Built(new.clone())),
                None => self.last().cloned().map(Entry::Stored),
            });
        }
        self.may_load(db)?;
        let row = self.stored().last_unchecked(db);
        Ok(row.await?.map(Entry::Stored))
    }

    /// The last `n` members of the target, in its order (Rails `last(n)`); see [`Collection::nth`].
    pub async fn last_n<E: Executor>(&mut self, n: usize, db: &E) -> Result<Vec<Entry<R::Target>>>
    where
        R::Target: Clone,
    {
        if self.find_from_target() {
            self.__in_load(db).await?;
            let stored = self.iter().cloned().map(Entry::Stored);
            let built = self.built.iter().cloned().map(Entry::Built);
            let before = (self.len() + self.built.len()).saturating_sub(n);
            return Ok(stored.chain(built).skip(before).collect());
        }
        self.may_load(db)?;
        let rows = self.stored().last_n_unchecked(n as u64, db);
        Ok(rows.await?.into_iter().map(Entry::Stored).collect())
    }

    /// The first `n` members of the target (Rails `take(n)`), in no order of its own when they are
    /// read ([`Query::take_n`]); see [`Collection::nth`].
    pub async fn take<E: Executor>(&mut self, n: usize, db: &E) -> Result<Vec<Entry<R::Target>>>
    where
        R::Target: Clone,
    {
        if self.find_from_target() {
            self.__in_load(db).await?;
            let stored = self.iter().cloned().map(Entry::Stored);
            let built = self.built.iter().cloned().map(Entry::Built);
            return Ok(stored.chain(built).take(n).collect());
        }
        self.may_load(db)?;
        let rows = self.stored().__in_take_n(n as u64, db);
        Ok(rows.await?.into_iter().map(Entry::Stored).collect())
    }

    /// Rails `find_from_target?`: a member is taken from the target, loaded first if it is not.
    const fn find_from_target(&self) -> bool {
        self.rows.is_some() || !self.built.is_empty()
    }

    /// How many children there are (Rails `size`), new records in the target included: the rows in
    /// memory when loaded, else the owner's counter when the relation has an active
    /// `counter_cache` (no statement), else a `COUNT`. The counter is the one the owner held when
    /// this value was made, moved by [`append`](Self::append) and [`remove`](Self::remove). After a
    /// write through this value or its proxy that neither was told of, the rows are counted.
    #[allow(clippy::cast_possible_truncation, reason = "bounded by prior checks")]
    pub async fn size<E: Executor>(&self, db: &E) -> Result<usize> {
        let stored = match (&self.rows, self.counted()) {
            (Some(rows), _) => rows.len(),
            (None, Some(n)) => n.unsigned_abs() as usize,
            (None, None) => self.stored().__in_count(db).await?.unsigned_abs() as usize,
        };
        // Rails `size`: the rows the database has plus the new records in the target.
        Ok(stored + self.built.len())
    }

    /// Rails `empty?`: no stored row and no new record in the target. Without rows in memory, new
    /// records or a `counter_cache` (see [`size`](Self::size)) it is one `SELECT 1 .. LIMIT 1`.
    pub async fn empty<E: Executor>(&self, db: &E) -> Result<bool> {
        if !self.built.is_empty() {
            return Ok(false);
        }
        if self.rows.is_some() || self.counted().is_some() {
            return Ok(self.__in_size(db).await? == 0);
        }
        Ok(!self.stored().__in_exists(db).await?)
    }

    /// Rails `any?`: the opposite of [`empty`](Self::empty).
    pub async fn any<E: Executor>(&self, db: &E) -> Result<bool> {
        Ok(!self.__in_empty(db).await?)
    }

    /// Rails `none?`: [`empty`](Self::empty) under its other name.
    pub async fn has_none<E: Executor>(&self, db: &E) -> Result<bool> {
        self.__in_empty(db).await
    }

    /// Rails `many?`: more than one member, new records in the target included. Without rows in
    /// memory or a `counter_cache` (see [`size`](Self::size)) it is one `COUNT` of at most two rows.
    pub async fn many<E: Executor>(&self, db: &E) -> Result<bool> {
        if self.rows.is_some() || self.counted().is_some() {
            return Ok(self.__in_size(db).await? > 1);
        }
        match self.built.len() {
            0 => self.stored().__in_many(db).await,
            1 => self.stored().__in_exists(db).await,
            _ => Ok(true),
        }
    }

    /// Rails `one?`: exactly one member, counted as [`many`](Self::many) does.
    pub async fn exactly_one<E: Executor>(&self, db: &E) -> Result<bool> {
        if self.rows.is_some() || self.counted().is_some() {
            return Ok(self.__in_size(db).await? == 1);
        }
        match self.built.len() {
            0 => self.stored().__in_exactly_one(db).await,
            1 => Ok(!self.stored().__in_exists(db).await?),
            _ => Ok(false),
        }
    }

    /// The new records in the target, in the order they were built (Rails `target.select(&:new_record?)`).
    pub fn built(&self) -> &[Built<R::Target>] {
        &self.built
    }

    /// Every member of the target, stored rows first and then the new records (Rails walks the
    /// loaded target and the in-memory new records together, `detect { .. }` over the proxy).
    pub fn target(&self) -> impl Iterator<Item = TargetMember<'_, R::Target>> {
        self.as_slice()
            .iter()
            .map(TargetMember::Stored)
            .chain(self.built.iter().map(TargetMember::Built))
    }

    /// Rails `ids_reader` of a collection with new records: a stored child's key, and `None`
    /// for each new record (`[nil]`).
    pub async fn ids_with_built<E: Executor>(
        &self,
        db: &E,
    ) -> Result<Vec<Option<<R::Target as Keyed>::Key>>> {
        let mut ids: Vec<Option<<R::Target as Keyed>::Key>> = match &self.rows {
            Some(rows) => rows.iter().map(|r| Some(r.key())).collect(),
            None => self
                .stored()
                .__in_ids(db)
                .await?
                .into_iter()
                .map(Some)
                .collect(),
        };
        ids.extend(self.built.iter().map(|_| None));
        Ok(ids)
    }
}

#[loco_orm_macros::terminals]
impl<R> Collection<R>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    /// `collection.build(attrs)` (Rails): a new record of this owner's, kept in the collection's
    /// target and not written. No query runs and the collection does not become loaded. A
    /// `has_and_belongs_to_many` target has no key of the owner's to start with: the join row
    /// is written when the record is saved.
    #[allow(clippy::expect_used, reason = "the line above pushed one")]
    #[allow(clippy::missing_panics_doc, reason = "test helper; panics by design")]
    pub fn build<N: PartialRow<R::Target>>(&mut self, new: N) -> &Built<R::Target> {
        let mut values = new.__partial();
        if R::hops().len() == 1 {
            values.extend(link_values::<R>(&one_hop::<R>(), &self.key));
        }
        let values = with_scope_defaults::<R>(values);
        run_after_build::<R::Target>(&values);
        let mut built = Built::new(values);
        built.owner.clone_from(&self.owner);
        self.built.push(built);
        self.built.last().expect("just pushed") // reason: the line above pushed one
    }

    /// The shape of one row of a bulk write through this collection: the owner's key wins over one the row names.
    fn bulk_shape<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        self.moves.lose();
        let mut values = new.__partial();
        values.extend(link_values::<R>(&one_hop::<R>(), &self.key));
        Built::new(with_scope_defaults::<R>(values))
    }

    /// Rails `collection.insert_all!(rows)`: the rows carry this owner's key. Send it with [`write`](Self::write), which also
    /// keeps the collection's own state right (`loaded?` goes false; a target holding unsaved records is kept and reported).
    pub fn insert_all<N, I>(&self, rows: I) -> crate::write::InsertMany<R::Target>
    where
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        crate::write::InsertMany::new(rows.into_iter().map(|row| self.bulk_shape(row)))
    }

    /// Rails `collection.upsert_all(rows)`: the rows carry this owner's key; see [`insert_all`](Self::insert_all).
    pub fn upsert_all<N, I>(&self, rows: I) -> crate::upsert::Upsert<R::Target, crate::upsert::Bulk>
    where
        N: PartialRow<R::Target>,
        I: IntoIterator<Item = N>,
    {
        crate::upsert::Upsert::__new(rows.into_iter().map(|row| self.bulk_shape(row)))
    }

    /// Send a bulk write built by [`insert_all`](Self::insert_all) / [`upsert_all`](Self::upsert_all) the way Rails'
    /// `CollectionProxy` does: with no unsaved record in the target the write runs and the collection is reset (it is no
    /// longer loaded); with unsaved records in the target the write still runs, they are kept, and the deprecation
    /// Rails reports (`ActiveRecord.deprecator`) comes back as `Written::deprecation`.
    pub async fn write<E, W>(&mut self, write: W, db: &E) -> Result<Written<W::Output>>
    where
        E: Executor,
        W: BulkWrite<R::Target, E>,
    {
        let unpersisted = self.built.len();
        let method = write.method();
        self.moves.lose();
        let output = write.run_on(db).await?;
        let deprecation = if unpersisted == 0 {
            self.reset();
            None
        } else {
            let found = crate::error::Deprecation::BulkWriteWithUnpersisted {
                model: R::Target::NAME,
                method,
                unpersisted,
            };
            tracing::warn!(target: "loco_orm::deprecation", "{}", found.message());
            Some(found)
        };
        Ok(Written {
            output,
            deprecation,
        })
    }

    /// Rails `include?` of a record added with `build`: it is in the target. Compared by the
    /// shape's place in the target (a shape is not a stored row, so it has no key).
    #[must_use]
    pub fn contains_built(&self, shape: &Built<R::Target>) -> bool {
        self.built.iter().any(|b| std::ptr::eq(b, shape))
    }

    /// The first member of the target, or a new one built from `new`, kept in the target and not
    /// written (Rails `comments.first_or_initialize`).
    pub async fn first_or_initialize<E, N>(&mut self, new: N, db: &E) -> Result<Entry<R::Target>>
    where
        E: Executor,
        N: PartialRow<R::Target>,
        R::Target: Clone,
    {
        if let Some(first) = self.__in_nth(0, db).await? {
            return Ok(first);
        }
        Ok(Entry::Built(self.build(new).clone()))
    }

    /// The first stored member `condition` matches, or a new one built from `new` and
    /// `condition`'s equalities, kept in the target and not written (Rails
    /// `comments.where(..).first_or_initialize`). The lookup is a query, also when the rows are
    /// loaded.
    pub async fn find_or_initialize_by<E, N, C, I>(
        &mut self,
        condition: C,
        new: N,
        db: &E,
    ) -> Result<Entry<R::Target>>
    where
        E: Executor,
        N: PartialRow<R::Target>,
        C: crate::expr::IntoCond<R::Target, I>,
        R::Target: Clone,
    {
        let matching = self.stored().filter(condition);
        if let Some(found) = matching.clone().__in_first(db).await? {
            return Ok(Entry::Stored(found));
        }
        let started = matching.build(new);
        Ok(Entry::Built(self.build(started).clone()))
    }

    /// The first member of the target, or a new one created from `new`, which joins the rows in
    /// memory when they are loaded (Rails `comments.first_or_create`). `true` when it was created.
    /// A new one that cannot be saved is the error, and does not join.
    pub async fn first_or_create<E, N>(
        &mut self,
        new: N,
        db: &E,
    ) -> Result<(Entry<R::Target>, bool)>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
        R::Target: Clone,
    {
        if let Some(first) = self.__in_nth(0, db).await? {
            return Ok((first, false));
        }
        Ok((Entry::Stored(self.create_member(new, db).await?), true))
    }

    /// The first stored member `condition` matches, or a new one created from `new` and
    /// `condition`'s equalities, which joins the rows in memory when they are loaded (Rails
    /// `comments.where(..).first_or_create`). `true` when it was created. The lookup is a query,
    /// also when the rows are loaded; a new one that cannot be saved is the error, and does not join.
    pub async fn find_or_create_by<E, N, C, I>(
        &mut self,
        condition: C,
        new: N,
        db: &E,
    ) -> Result<(R::Target, bool)>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
        C: crate::expr::IntoCond<R::Target, I>,
        R::Target: Clone,
    {
        let matching = self.stored().filter(condition);
        if let Some(found) = matching.clone().__in_first(db).await? {
            return Ok((found, false));
        }
        let started = matching.build(new);
        Ok((self.create_member(started, db).await?, true))
    }

    /// Insert a record made from `new`; it joins the rows in memory.
    #[allow(clippy::expect_used, reason = "the line above built one")]
    async fn create_member<E, N>(&mut self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
        R::Target: Clone,
    {
        self.build(new);
        let shape = self.built.pop().expect("just built"); // reason: the line above built one
        let row = self.save_shape(shape, db).await?;
        self.append(row.clone());
        Ok(row)
    }

    /// Insert `shape` and, over a join table, link it to the owner.
    async fn save_shape<E: Executor>(&self, shape: Built<R::Target>, db: &E) -> Result<R::Target> {
        self.moves.note(1);
        let marks = shape.marked(Vec::new());
        let mut values = shape.into_values();
        values.extend(marks);
        super::scope_defaults::<R::Target>(&mut values);
        let row = super::insert_given_in::<R::Target, E>(values, db).await?;
        if R::hops().len() > 1 {
            let hops = through_hops::<R>(db.dialect())?;
            habtm_link(&hops, &self.key.to_bind(), vec![row.key().to_bind()], db).await?;
        }
        Ok(row)
    }

    /// Hash the passwords of the new records before a connection is taken.
    async fn settle_built(&mut self) -> Result<()> {
        if const { R::Target::PASSWORDS.is_empty() } {
            return Ok(());
        }
        let values = self.built.iter().map(|b| b.clone().into_values());
        let values = crate::password::settled_rows::<R::Target, _>(values.collect()).await?;
        for (shape, values) in self.built.iter_mut().zip(values) {
            shape.values = values;
            shape.settled = std::sync::OnceLock::new();
        }
        Ok(())
    }

    /// Save the new records of the target (what saving the owner does with Rails' built children, and
    /// `comments.concat(new, other)`): each is inserted, validated, with its callbacks, and joins the
    /// rows in memory when they are loaded. They are saved in one transaction: when one fails, none
    /// is stored and all stay new records of the target.
    pub async fn save_built<E>(&mut self, db: &E) -> Result<usize>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(held: &Collection<R>, db: &E) -> Result<Vec<R::Target>>
        where
            R: Relation,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let mut rows = Vec::with_capacity(held.built.len());
            for shape in &held.built {
                rows.push(held.save_shape(shape.clone(), db).await?);
            }
            Ok(rows)
        }
        if self.built.is_empty() {
            return Ok(0);
        }
        self.settle_built().await?;
        let rows = in_tx_nested!(db, run::<R, _>; self)?;
        self.built.clear();
        let count = rows.len();
        for row in rows {
            self.append(row);
        }
        Ok(count)
    }
}

impl<'a, R: Relation> IntoIterator for &'a Collection<R>
where
    R::Target: Keyed,
{
    type Item = &'a R::Target;
    type IntoIter = std::slice::Iter<'a, R::Target>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

/// `first_or_create` and `find_or_create_by` of a collection proxy: the first target (matching `condition`), or a
/// new one made from `new` (with its join row on a `through` collection). `true` when it was created.
macro_rules! or_create {
    ($proxy:ident {$($where:tt)+} {$($bound:tt)+} $new:ident) => {
        #[loco_orm_macros::terminals]
        impl<R> $proxy<'_, R>
        where
            $($where)+
        {
        /// The first target, or a new one made from `new` (`comments.first_or_create`).
        pub async fn first_or_create<E, N>(&self, new: N, db: &E) -> Result<(R::Target, bool)>
        where
            E: $($bound)+,
            N: $new<R::Target>,
        {
            self.may_load(db)?;
            match self.related().__in_first(db).await? {
                Some(found) => Ok((found, false)),
                None => Ok((self.__in_create(new, db).await?, true)),
            }
        }

        /// The first target matching `condition`, or a new one made from `new`
        /// (`comments.find_or_create_by(attrs)`; the condition is typed and the shape is
        /// separate, because a condition is not always an assignment).
        pub async fn find_or_create_by<E, N, C, I>(
            &self,
            condition: C,
            new: N,
            db: &E,
        ) -> Result<(R::Target, bool)>
        where
            E: $($bound)+,
            N: $new<R::Target>,
            C: crate::expr::IntoCond<R::Target, I>,
        {
            match self.related().filter(condition).__in_first(db).await? {
                Some(found) => Ok((found, false)),
                None => Ok((self.__in_create(new, db).await?, true)),
            }
        }
        }
    };
}

/// The read side of a collection proxy, the same for `has_many` and `has_many … through`.
macro_rules! collection_reads {
    ($proxy:ident) => {
        #[loco_orm_macros::terminals]
        impl<R> $proxy<'_, R>
        where
            R: Relation,
            R::Target: Keyed,
        {
            fn owner_key(&self) -> R::Key {
                R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
            }

            /// The collection as a query: what `post.related(Post::comments)` answers. Private,
            /// so the proxy has no readers of its own.
            fn related(&self) -> Query<R::Target> {
                owned_query::<R>(self.owner, &self.owner_key())
            }

            /// The owner's counter while nothing was written through this proxy.
            fn counted(&self) -> Option<i64> {
                let count = cached_count::<R>(self.owner).filter(|_| self.moves.seen() == 0)?;
                let limit = self.related().limit_value();
                Some(within_limit(count.max(0), limit))
            }

            /// The collection as a query, for an extension trait implemented on the proxy
            /// (Rails' `has_many :x, extend: Mod`): `self.query().order(..).last().on(&db)`.
            #[must_use]
            pub fn query(&self) -> Query<R::Target> {
                if crate::model::refuses_lazy::<R>(self.strict) {
                    self.related().strict_violation(
                        <R::Source as Model>::NAME,
                        R::NAME,
                        <R::Target as Model>::NAME,
                    )
                } else {
                    self.related()
                }
            }

            /// Read the collection into a [`Collection`] value (`post.comments.load`).
            pub async fn load<E: Executor>(&self, db: &E) -> Result<Collection<R>> {
                self.may_load(db)?;
                let rows = self.related().__in_all(db).await?;
                let (key, moves) = (self.owner_key(), self.moves.clone());
                Ok(Collection::new(
                    self.owner,
                    key,
                    moves,
                    Some(rows),
                    self.strict,
                ))
            }

            /// Whether `child` is in the collection (`include?`): one `SELECT` by key within
            /// the owner's children.
            pub async fn contains<E: Executor>(&self, child: &R::Target, db: &E) -> Result<bool> {
                let key = self.owner_key();
                Ok(!members::<R, E>(self.owner, &key, Some(&[child.key()]), db)
                    .await?
                    .is_empty())
            }

            /// A collection not read yet (`post.comments` before anything touched it): a
            /// [`Collection`] with no rows in memory. `size` counts, `load` reads.
            #[must_use]
            pub fn collection(&self) -> Collection<R> {
                Collection::new(
                    self.owner,
                    self.owner_key(),
                    self.moves.clone(),
                    None,
                    self.strict,
                )
            }

            /// `collection.size`: the owner's counter column when the relation has an active
            /// `counter_cache`, without a statement (NULL is 0); otherwise a `COUNT`. The counter
            /// is the one this owner value holds: once something was written through this proxy
            /// the rows are counted, and another proxy of the same value needs a `reload`ed owner.
            pub async fn size<E: Executor>(&self, db: &E) -> Result<i64> {
                match self.counted() {
                    Some(count) => Ok(count),
                    None => self.related().__in_count(db).await,
                }
            }

            /// `collection.empty?`: from the owner's counter as [`size`](Self::size) reads it,
            /// without a statement; otherwise one `SELECT 1 .. LIMIT 1`.
            pub async fn is_empty<E: Executor>(&self, db: &E) -> Result<bool> {
                match self.counted() {
                    Some(count) => Ok(count == 0),
                    None => Ok(!self.related().__in_exists(db).await?),
                }
            }

            /// `collection.any?`: the opposite of [`is_empty`](Self::is_empty).
            pub async fn any<E: Executor>(&self, db: &E) -> Result<bool> {
                Ok(!self.__in_is_empty(db).await?)
            }

            /// `collection.none?`: [`is_empty`](Self::is_empty) under its other name.
            pub async fn has_none<E: Executor>(&self, db: &E) -> Result<bool> {
                self.__in_is_empty(db).await
            }

            /// The keys of the children (`comment_ids`).
            pub async fn ids<E: Executor>(&self, db: &E) -> Result<Vec<<R::Target as Keyed>::Key>> {
                report_method::<R, E>(db, crate::ast::MethodKind::Ids)?;
                self.related().__in_ids(db).await
            }
        }
    };
}

collection_reads!(HasManyOf);
collection_reads!(ThroughManyOf);

#[loco_orm_macros::terminals]
impl<R> HasManyOf<'_, R>
where
    R: Owns,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    /// Empty the collection the way `how` says (`collection.delete_all(:nullify)`), without the
    /// children's callbacks: `DeleteAll` deletes the rows, `Nullify` clears the key. Any other
    /// value is `Error::Configuration`, as in Rails; `destroy_all` destroys each child. Answers
    /// how many children there were.
    pub async fn delete_all<E>(&self, how: Dependent, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
        async fn run<R, E>(owner: &R::Source, key: &R::Key, how: Dependent, db: &E) -> Result<u64>
        where
            R: Owns,
            R::Source: Keyed + Writable,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            // Nothing to run per row (no count on another parent, no remove callbacks): one
            // `DELETE .. WHERE fk = ?` without loading the members (Rails `delete_all` on an
            // unloaded collection), then one counter UPDATE by the rows deleted.
            let at_once = how == Dependent::DeleteAll
                && (owner_counter::<R>().is_some() || counts_on_owner_alone::<R>())
                && super::graph::removes_plainly::<R>();
            if at_once || how == Dependent::Nullify {
                let n = release_members::<R, E>(owner, key, None, how, db).await?;
                move_owner_counter::<R, E>(owner, -(n as i64), db).await?;
                return Ok(n);
            }
            let found = if how == Dependent::Delete {
                members::<R, E>(owner, key, None, db).await?
            } else {
                let ast = ungrouped(member_query::<R>(owner, key, None));
                fetch_models::<R::Target, E>(ast, db).await?
            };
            remove_children::<R, E>(&one_hop::<R>(), &found, Some(how), false, db).await?;
            move_owner_counter::<R, E>(owner, -(found.len() as i64), db).await?;
            Ok(found.len() as u64)
        }
        delete_all_strategy(how)?;
        let key = self.key();
        self.moves.lose();
        in_tx!(db, run::<R, _>; self.owner, &key, how)
    }
}

/// Run `write` with `owner` in memory as the parent of what it writes, when `R` has an inverse (Rails
/// `set_inverse_instance`).
fn with_owner<'a, R: Relation, T>(
    owner: &R::Source,
    write: impl Future<Output = T> + Send + 'a,
) -> impl Future<Output = T> + Send + 'a
where
    T: 'a,
{
    let held = R::source_key(owner).map(|key| {
        let name = super::watch::row_name(<R::Source as Model>::TABLE, &key);
        (name, <R::Inv as crate::load::Inverse<R>>::declared())
    });
    // Boxed: these writes are deep futures already, and the caller's crate computes their layout.
    super::watch::holding_row(held, Box::pin(write))
}

/// Rails' `delete_all(dependent)` takes `:nullify` and `:delete_all` and raises on anything else.
fn delete_all_strategy(how: Dependent) -> Result<()> {
    match how {
        Dependent::DeleteAll | Dependent::Nullify => Ok(()),
        other => Err(Error::Configuration(format!(
            "`delete_all` takes `Dependent::Nullify` or `Dependent::DeleteAll`, not \
             `Dependent::{other:?}`; `destroy_all` destroys each record"
        ))),
    }
}

or_create!(HasManyOf { R: Owns, R::Source: Keyed + Writable, R::Target: Keyed + Writable, } {Executor + Suits<<R::Target as Model>::Write>} PartialRow);

#[loco_orm_macros::terminals]
impl<R> ThroughManyOf<'_, R>
where
    R: ThroughJoin,
    R::Source: Keyed,
    R::Target: Keyed + Writable,
    R::Join: Keyed,
{
    /// A create shape for a target of a `through` over one singular link (`organization.posts.build`, the organization's
    /// `has_one :author` and the author's `has_many :posts`): the link's record is read, and the shape starts with the
    /// columns that tie the target to it (`author_id`). With no such record the columns stay empty. Nothing is written.
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    pub async fn build_through<E: Executor, N: PartialRow<R::Target>>(
        &self,
        new: N,
        db: &E,
    ) -> Result<Built<R::Target>> {
        let (_, to_target) = through_hops::<R>(db.dialect())?;
        let mut values = new.__partial();
        let key = <R::JoinRel as Relation>::source_key(self.owner).expect("an owner has a key"); // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
        let middle = related_query::<R::JoinRel>(&key).__in_first(db).await?;
        if let Some(middle) = middle {
            for (from, to) in to_target.source_cols().into_iter().zip(to_target.to_cols()) {
                if let Some(bind) = super::tracked::read_attribute::<R::Join>(&middle, from) {
                    values.push((to, bind));
                }
            }
        }
        Ok(Built::new(values))
    }
}

#[loco_orm_macros::terminals]
impl<R> ThroughManyOf<'_, R>
where
    R: ThroughJoin,
    R::Via: ThroughSource,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    /// Unlink every target the way `how` says (`collection.delete_all(:nullify)`): the join rows
    /// are deleted (`DeleteAll`) or have their target key cleared (`Nullify`), without their
    /// callbacks. Any other value is `Error::Configuration`, as in Rails; `destroy_all` destroys
    /// each join row. Answers how many join rows.
    pub async fn delete_all<E>(&self, how: Dependent, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        delete_all_strategy(how)?;
        self.unlink(db, None, Some(how)).await
    }
}

or_create!(ThroughManyOf { R: ThroughJoin, R::Via: ThroughSource, R::Source: Keyed + Writable, R::Target: Keyed + Writable, } {Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>} NewRow);

// ---- has_and_belongs_to_many -------------------------------------------------------------

/// What `record.assoc(Rel)` answers for a `has_and_belongs_to_many`: a collection whose join
/// table has no model, so its rows are written by column.
pub struct HabtmOf<'a, R: Relation> {
    owner: &'a R::Source,
    /// Whether the owner is strict-loading.
    strict: bool,
    /// Always empty: a `has_and_belongs_to_many` has no `counter_cache`.
    moves: Moves,
}

strictly!(HabtmOf);

impl<R: Relation> Clone for HabtmOf<'_, R> {
    fn clone(&self) -> Self {
        Self {
            owner: self.owner,
            strict: self.strict,
            moves: self.moves.clone(),
        }
    }
}

/// Rails compares two association objects by identity: the same association of the same owner.
impl<R: Relation> PartialEq for HabtmOf<'_, R> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.owner, other.owner)
    }
}

impl<'a, R: Relation> HabtmOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self {
            owner,
            strict: false,
            moves: Moves(None),
        }
    }

    /// Rails `proxy_association`: the association itself.
    #[must_use]
    pub fn proxy_association(&self) -> Self {
        self.clone()
    }

    /// Rails `proxy_association.owner`: the record this collection belongs to.
    #[must_use]
    pub const fn owner(&self) -> &'a R::Source {
        self.owner
    }
}

collection_reads!(HabtmOf);

/// One join row per target.
pub(super) async fn habtm_link<E: Executor>(
    hops: &(Hop, Hop),
    owner: &Bind,
    targets: Vec<Bind>,
    db: &E,
) -> Result<()> {
    refuse_scope_joins([&hops.0, &hops.1], db)?;
    if targets.is_empty() {
        return Ok(());
    }
    let ast = crate::ast::InsertAst {
        table: hops.0.to_table,
        columns: vec![hops.0.to_col, hops.1.from_col],
        rows: targets
            .into_iter()
            .map(|t| vec![owner.clone(), t])
            .collect(),
        conflict: None,
        returning: Vec::new(),
        returning_exprs: Vec::new(),
    };
    db.__execute(crate::render::insert(&ast, db.dialect())?)
        .await?;
    Ok(())
}

/// The target keys of the join rows of `owner` that `members` admits: the join table's target-key
/// column alone.
async fn habtm_linked_keys<R, E>(
    hops: &(Hop, Hop),
    owner: &Bind,
    members: Node,
    db: &E,
) -> Result<Vec<Bind>>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    refuse_scope_joins([&hops.0, &hops.1], db)?;
    let mut ast = habtm_keys_ast(hops, owner);
    ast.and_filter(members);
    let rows = db
        .__fetch(crate::render::select(&ast, db.dialect())?)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        match <<R::Target as Keyed>::Key as SqlType>::decode(row, 0) {
            Ok(Some(key)) => out.push(key.to_bind()),
            Ok(None) => {}
            Err(e) => return Err(e.in_column(hops.0.to_table, hops.1.from_col)),
        }
    }
    Ok(out)
}

#[doc(hidden)]
pub fn habtm_keys_ast(hops: &(Hop, Hop), owner: &Bind) -> crate::ast::SelectAst {
    let mut ast = crate::ast::SelectAst::new(
        hops.0.to_table,
        vec![Node::column(hops.0.to_table, hops.1.from_col)],
    );
    ast.and_filter(
        Node::column(hops.0.to_table, hops.0.to_col).binary(BinOp::Eq, Node::Bind(owner.clone())),
    );
    ast
}

/// Link `target` to `owner` unless a join row exists (a graph save). A new owner has no join
/// rows, so nothing is read; otherwise one statement asks for this pair only.
pub(super) async fn habtm_ensure<R, E>(
    owner: &R::Key,
    target: Bind,
    fresh: bool,
    db: &E,
) -> Result<()>
where
    R: crate::load::Habtm,
    R::Target: Keyed,
    E: Executor,
{
    let hops = through_hops::<R>(db.dialect())?;
    let owner = owner.to_bind();
    if !fresh {
        let mut ast = habtm_keys_ast(&hops, &owner);
        ast.and_filter(
            Node::column(hops.0.to_table, hops.1.from_col)
                .binary(BinOp::Eq, Node::Bind(target.clone())),
        );
        ast.limit = Some(1);
        if !db
            .__fetch(crate::render::select(&ast, db.dialect())?)
            .await?
            .is_empty()
        {
            return Ok(());
        }
    }
    habtm_link(&hops, &owner, vec![target], db).await
}

/// Remove the join row of `owner` and `target` (a graph save).
pub(super) async fn habtm_remove<R, E>(owner: &R::Key, target: Bind, db: &E) -> Result<()>
where
    R: crate::load::Habtm,
    E: Executor,
{
    let hops = through_hops::<R>(db.dialect())?;
    habtm_unlink(&hops, &owner.to_bind(), vec![target], db)
        .await
        .map(|_| ())
}

/// Delete the join rows of `owner` and `targets`.
pub(super) async fn habtm_unlink<E: Executor>(
    hops: &(Hop, Hop),
    owner: &Bind,
    targets: Vec<Bind>,
    db: &E,
) -> Result<u64> {
    if targets.is_empty() {
        return Ok(0);
    }
    let targets = Node::In {
        expr: Box::new(Node::column(hops.0.to_table, hops.1.from_col)),
        list: targets.into_iter().map(Node::Bind).collect(),
        negated: false,
    };
    habtm_delete(hops, owner, targets, db).await
}

/// Delete the join rows of `owner` that `which` admits.
async fn habtm_delete<E: Executor>(
    hops: &(Hop, Hop),
    owner: &Bind,
    which: Node,
    db: &E,
) -> Result<u64> {
    let ast = DeleteAst {
        table: hops.0.to_table,
        filter: Some(
            Node::column(hops.0.to_table, hops.0.to_col)
                .binary(BinOp::Eq, Node::Bind(owner.clone()))
                .and(which),
        ),
    };
    db.__execute(crate::render::delete(&ast, db.dialect())?)
        .await
}

#[loco_orm_macros::terminals]
impl<R> HabtmOf<'_, R>
where
    R: crate::load::Habtm,
    R::Target: Keyed + Writable,
{
    #[allow(clippy::expect_used, reason = "a loaded record carries its key")]
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key") // reason: an owner reaches a proxy only once loaded, and a loaded record carries its key
    }

    /// A create shape for the target (`project.developers.build`) with the collection's
    /// `before_add` / `after_add` callbacks run on it as a new record; nothing is written.
    pub fn build_added<N: PartialRow<R::Target>>(&self, new: N) -> Result<Built<R::Target>> {
        let mut values = new.__partial();
        extend_missing(
            &mut values,
            related_query::<R>(&self.key())
                .scope_for_create()
                .into_values(),
        );
        super::graph::added_new::<R>(self.owner, &values)?;
        Ok(Built::new(values))
    }

    /// Insert the target (`developer.projects.create(..)`) and the join row that links it.
    /// The relation's scope conditions that are equalities (`-> { where(title: "x") }`) fill
    /// the columns `new` leaves out, as Rails' `build` does.
    pub async fn create<E, N>(&self, new: N, db: &E) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        let hops = through_hops::<R>(db.dialect())?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            key: &R::Key,
            values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            hooks!(before_add::<R>(
                owner_row,
                super::graph::Member::New(super::graph::NewValues::of(&values)),
                db
            ));
            let target = insert_in::<R::Target, E>(values, db).await?;
            habtm_link(hops, &key.to_bind(), vec![target.key().to_bind()], db).await?;
            hooks!(after_add::<R>(
                owner_row,
                super::graph::Member::Stored(&target),
                db
            ));
            Ok(target)
        }
        let key = self.key();
        let mut values = new.__partial();
        extend_missing(
            &mut values,
            related_query::<R>(&key).scope_for_create().into_values(),
        );
        let values = settled::<R::Target, _>(values).await?;
        watch::one(async { in_tx!(db, run::<R, _>; self.owner, &hops, &key, values) }).await
    }

    /// Link `target` (`developer.projects << project`): one join row, as many times as asked.
    pub async fn push<E>(&self, target: &R::Target, db: &E) -> Result<()>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.__in_push_all(std::slice::from_ref(target), db).await
    }

    /// Link every target (`developer.projects.concat(a, b)`): one join row each, one statement.
    pub async fn push_all<E>(&self, targets: &[R::Target], db: &E) -> Result<()>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let hops = through_hops::<R>(db.dialect())?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            key: &R::Key,
            targets: &[R::Target],
            db: &E,
        ) -> Result<()>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            for target in targets {
                hooks!(before_add::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            habtm_link(
                hops,
                &key.to_bind(),
                targets.iter().map(|t| t.key().to_bind()).collect(),
                db,
            )
            .await?;
            for target in targets {
                hooks!(after_add::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            Ok(())
        }
        let key = self.key();
        if super::graph::one_add::<R>() {
            return run::<R, E>(self.owner, &hops, &key, targets, db).await;
        }
        in_tx!(db, run::<R, _>; self.owner, &hops, &key, targets)
    }

    /// Unlink `target` (`collection.delete`): its join rows go, the row stays. Answers how many.
    pub async fn delete<E>(&self, target: &R::Target, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.__in_delete_all_of(std::slice::from_ref(target), db)
            .await
    }

    /// Unlink the targets with these keys (Rails `developer.projects.delete(1, 2)`), without reading
    /// them unless the relation has remove callbacks. A key that is not in the collection is left
    /// alone, where Rails raises `RecordNotFound`. Answers how many join rows.
    pub async fn delete_ids<E, K>(
        &self,
        keys: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        let keys: Vec<<R::Target as Keyed>::Key> = keys.into_iter().map(Into::into).collect();
        if super::graph::removes_plainly::<R>() {
            let hops = through_hops::<R>(db.dialect())?;
            let binds = keys.iter().map(SqlType::to_bind).collect();
            return habtm_unlink(&hops, &self.key().to_bind(), binds, db).await;
        }
        let targets = members::<R, E>(self.owner, &self.key(), Some(&keys), db).await?;
        self.__in_delete_all_of(&targets, db).await
    }

    /// Unlink every target in the list.
    pub async fn delete_all_of<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let hops = through_hops::<R>(db.dialect())?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            key: &R::Key,
            targets: &[R::Target],
            db: &E,
        ) -> Result<u64>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            for target in targets {
                hooks!(before_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            let n = habtm_unlink(
                hops,
                &key.to_bind(),
                targets.iter().map(|t| t.key().to_bind()).collect(),
                db,
            )
            .await?;
            for target in targets {
                hooks!(after_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            Ok(n)
        }
        let key = self.key();
        if super::graph::removes_plainly::<R>() {
            return run::<R, E>(self.owner, &hops, &key, targets, db).await;
        }
        in_tx!(db, run::<R, _>; self.owner, &hops, &key, targets)
    }

    /// Unlink every target the association reads (`collection.clear`, `delete_all`,
    /// `destroy_all`; a habtm destroys its join rows, never the targets): a scoped association
    /// leaves the join rows of targets outside its scope. Answers how many join rows went.
    pub async fn clear<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let hops = through_hops::<R>(db.dialect())?;
        let key = self.key();
        match member_links::<R, E>(self.owner, &hops.1, &key, db).await? {
            Links::Members(members) => habtm_delete(&hops, &key.to_bind(), members, db).await,
            Links::Targets(targets) => habtm_unlink(&hops, &key.to_bind(), targets, db).await,
            Links::All => Ok(0),
        }
    }

    /// Make the collection exactly `targets` (`developer.projects = [..]`): join rows of the
    /// others go, missing ones are inserted. Answers how many join rows were added.
    pub async fn replace<E>(&self, targets: &[R::Target], db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.replace_in(targets, false, db).await
    }

    /// [`set_ids`](Self::set_ids) on the executor a graph already holds (its transaction).
    pub(super) async fn set_ids_in<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> Result<u64> {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows = rows_for_ids::<R::Target, E>(ids, db).await?;
        self.replace_in(&rows, fresh, db).await
    }

    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    async fn replace_in<E: Executor>(
        &self,
        targets: &[R::Target],
        fresh: bool,
        db: &E,
    ) -> Result<u64> {
        report_method::<R, E>(db, crate::ast::MethodKind::Assign)?;
        let hops = through_hops::<R>(db.dialect())?;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        async fn run<R, E>(
            owner_row: &R::Source,
            hops: &(Hop, Hop),
            key: &R::Key,
            targets: &[R::Target],
            fresh: bool,
            db: &E,
        ) -> Result<u64>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let owner = key.to_bind();
            // The members are the join rows whose target the association reads: a join row of a
            // target outside its scopes stays, and such a target in the list is linked once more,
            // as in Rails. Only the join table's target-key column is read.
            let had = if fresh {
                Vec::new()
            } else {
                match member_links::<R, E>(owner_row, &hops.1, key, db).await? {
                    Links::Members(members) => {
                        habtm_linked_keys::<R, E>(hops, &owner, members, db).await?
                    }
                    Links::Targets(keys) => keys,
                    Links::All => Vec::new(),
                }
            };
            let had = loaded_once(&hops.1, had);
            let wanted: Vec<Bind> = targets.iter().map(|t| t.key().to_bind()).collect();
            // A target listed twice is linked twice (Rails' `HasManyThroughAssociation#difference`
            // counts occurrences; a habtm is a has_many through).
            let (leaving, keys, joining) = replaced(&had, &wanted);
            let leaving: Vec<Bind> = leaving.into_iter().map(|i| had[i].clone()).collect();
            let gone = leaving_targets::<R, E>(&hops.1, &leaving, db).await?;
            for target in &gone {
                hooks!(before_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            habtm_unlink(hops, &owner, keys, db).await?;
            for target in &gone {
                hooks!(after_remove::<R>(
                    owner_row,
                    super::graph::Member::Stored(target),
                    db
                ));
            }
            for &at in &joining {
                let target = super::graph::Member::Stored(&targets[at]);
                hooks!(before_add::<R>(owner_row, target, db));
            }
            let added = joining.iter().map(|&at| wanted[at].clone()).collect();
            habtm_link(hops, &owner, added, db).await?;
            for &at in &joining {
                let target = super::graph::Member::Stored(&targets[at]);
                hooks!(after_add::<R>(owner_row, target, db));
            }
            Ok(joining.len() as u64)
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; self.owner, &hops, &key, targets, fresh)
    }

    /// `developer.project_ids = [..]`: find the rows (`NotFound` when one is missing) and
    /// [`replace`](Self::replace) the collection with them.
    pub async fn set_ids<E, K>(
        &self,
        ids: impl IntoIterator<Item = K> + Send,
        db: &E,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        K: Into<<R::Target as Keyed>::Key>,
    {
        report_method::<R, E>(db, crate::ast::MethodKind::SetIds)?;
        let rows =
            rows_for_ids::<R::Target, E>(ids.into_iter().map(Into::into).collect(), db).await?;
        self.__in_replace(&rows, db).await
    }
}

or_create!(HabtmOf { R: crate::load::Habtm, R::Target: Keyed + Writable, } {Executor + Suits<<R::Target as Model>::Write>} PartialRow);

// ---- set_ids inside a graph's transaction ----------------------------------------------

/// A collection proxy that can be set from keys on the executor a graph already holds:
/// `Graph::update(..).set_ids(Rel, ids)` (Rails `author.update(post_ids: [..])`).
#[doc(hidden)]
pub trait CollectionIds<R: Relation>: Send + Sync {
    /// Replace the collection with the rows of these keys (`NotFound` when one has no row). A
    /// `fresh` owner was inserted by the same graph: the rows are added and nothing is taken out.
    #[doc(hidden)]
    fn __set_ids<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> impl std::future::Future<Output = Result<u64>> + Send
    where
        R::Target: Keyed;
}

impl<R> CollectionIds<R> for HasManyOf<'_, R>
where
    R: Owns,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    fn __set_ids<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> impl std::future::Future<Output = Result<u64>> + Send {
        self.set_ids_in(ids, fresh, db)
    }
}

impl<R> CollectionIds<R> for ThroughManyOf<'_, R>
where
    R: ThroughJoin,
    R::Via: ThroughSource,
    R::Source: Keyed + Writable,
    R::Target: Keyed + Writable,
{
    fn __set_ids<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> impl std::future::Future<Output = Result<u64>> + Send {
        self.set_ids_in(ids, fresh, db)
    }
}

impl<R> CollectionIds<R> for HabtmOf<'_, R>
where
    R: crate::load::Habtm,
    R::Target: Keyed + Writable,
{
    fn __set_ids<E: Executor>(
        &self,
        ids: Vec<<R::Target as Keyed>::Key>,
        fresh: bool,
        db: &E,
    ) -> impl std::future::Future<Output = Result<u64>> + Send {
        self.set_ids_in(ids, fresh, db)
    }
}

// ---- graph helpers for a `has_many … through` attachment --------------------------------

/// Whether a join row between `owner` and `target` exists (a graph save links a pair once).
pub(super) async fn join_exists<R, E>(owner: &R::Key, target: &R::Target, db: &E) -> Result<bool>
where
    R: ThroughJoin,
    R::Target: Keyed,
    E: Executor,
{
    let (to_join, to_target) = through_hops::<R>(db.dialect())?;
    let bind = join_target_bind::<R>(&to_target, target)?;
    Ok(
        !join_rows::<R, E>(&to_join, &to_target, owner, &Links::Targets(vec![bind]), db)
            .await?
            .is_empty(),
    )
}

/// Insert the join row of `owner` and `target`; `extra` are the join record's own columns.
pub(super) async fn join_insert<R, E>(
    owner: &R::Source,
    key: &R::Key,
    target: &R::Target,
    mut extra: Vec<(&'static str, Bind)>,
    db: &E,
) -> Result<()>
where
    R: ThroughJoin,
    R::Target: Keyed,
    E: Executor,
{
    let (to_join, to_target) = through_hops::<R>(db.dialect())?;
    let bind = join_target_bind::<R>(&to_target, target)?;
    extend_missing(
        &mut extra,
        join_values::<R>(&to_join, &to_target, key, bind),
    );
    insert_join::<R, E>(owner, extra, db).await.map(|_| ())
}

/// Point the join row of a `has_one .. through` at `target`: the one the owner has, when `looks` says
/// it may have one, else a new one. Whether a row was inserted.
pub(super) async fn join_one<R, E>(
    owner: &R::Source,
    key: &R::Key,
    target: &R::Target,
    extra: Vec<(&'static str, Bind)>,
    looks: bool,
    db: &E,
) -> Result<bool>
where
    R: ThroughJoin,
    R::Target: Keyed,
    E: Executor,
{
    if looks {
        let hops = through_hops::<R>(db.dialect())?;
        let bind = join_target_bind::<R>(&hops.1, target)?;
        if let Some(row) = join_rows::<R, E>(&hops.0, &hops.1, key, &Links::All, db)
            .await?
            .first()
        {
            let mut sets = retarget_sets(&hops, bind);
            extend_missing(&mut sets, extra);
            <R::Join as Joined>::Rows::retarget(row, sets, db).await?;
            return Ok(false);
        }
    }
    join_insert::<R, E>(owner, key, target, extra, db).await?;
    Ok(true)
}

/// The columns that point a join row at another target. A column both links name (`blog_id`) keeps
/// the owner's value.
fn retarget_sets(hops: &(Hop, Hop), target: Bind) -> Vec<(&'static str, Bind)> {
    let owner_side = hops.0.to_cols();
    hops.1
        .source_sets(target)
        .into_iter()
        .filter(|(column, _)| !hops.1.is_composite() || !owner_side.contains(column))
        .collect()
}

/// Take the join rows of `owner` and `target` out as the relation's `dependent` says.
pub(super) async fn join_remove<R, E>(owner: &R::Key, target: &R::Target, db: &E) -> Result<()>
where
    R: ThroughJoin,
    R::Target: Keyed,
    E: Executor,
{
    let (to_join, to_target) = through_hops::<R>(db.dialect())?;
    let bind = join_target_bind::<R>(&to_target, target)?;
    let rows =
        join_rows::<R, E>(&to_join, &to_target, owner, &Links::Targets(vec![bind]), db).await?;
    remove_join_rows::<R::Join, E>(
        &rows,
        &to_join,
        &to_target,
        <R as ThroughJoin>::DEPENDENT,
        db,
    )
    .await
}

/// A key value as Rails prints it in an error message (`ID=1`, not `Id(1)`).
pub(super) fn key_text(bind: &crate::types::Bind) -> String {
    use crate::types::Bind;
    match bind {
        Bind::I16(v) => v.to_string(),
        Bind::I32(v) => v.to_string(),
        Bind::I64(v) => v.to_string(),
        Bind::Text(v) => v.clone(),
        Bind::Uuid(v) => v.to_string(),
        other => format!("{other:?}"),
    }
}

/// `id=5`, or `["shop_id", "id"]=[1, 5]` for a composite key: how Rails' `RecordNotDestroyed` names
/// a record.
pub(super) fn key_named(columns: &[&str], key: &crate::types::Bind) -> String {
    use crate::types::Bind;
    let Bind::Row(parts) = key else {
        return format!("{}={}", columns.join(", "), key_text(key));
    };
    let part = |bind: &Bind| match bind {
        Bind::Text(text) => format!("{text:?}"),
        Bind::Null(_) => "nil".to_owned(),
        other => key_text(other),
    };
    let parts: Vec<String> = parts.iter().map(part).collect();
    format!("{columns:?}=[{}]", parts.join(", "))
}

/// The target's `after_build` callbacks, once the owner's key is set on its values.
fn run_after_build<M: Model>(values: &[(&'static str, Bind)]) {
    if M::HOOKED
        && let Some(chain) = M::__chain()
    {
        chain.__built(values);
    }
}

/// The result of [`Collection::write`]: what the bulk write answered and the deprecation Rails would have reported.
#[derive(Debug)]
pub struct Written<T> {
    /// What the write returned (the rows written for `insert_all(..).run`).
    pub output: T,
    /// Set when the collection held unsaved records.
    pub deprecation: Option<crate::error::Deprecation>,
}

/// A bulk write [`Collection::write`] can send: `insert_all(..)` and `upsert_all(..).on_conflict(..)..`.
#[allow(async_fn_in_trait)]
pub trait BulkWrite<M, E> {
    /// What the write answers.
    type Output;
    /// Rails' name of the method (`insert_all`, `insert_all!`, `upsert_all`).
    fn method(&self) -> crate::error::BulkMethod;
    /// Send it.
    fn run_on(self, db: &E) -> impl Future<Output = Result<Self::Output>> + Send;
}

impl<M, E> BulkWrite<M, E> for crate::write::InsertMany<M>
where
    M: Writable,
    E: Executor + Suits<MultiStatement>,
{
    type Output = u64;
    fn method(&self) -> crate::error::BulkMethod {
        if self.ignores_conflicts() {
            crate::error::BulkMethod::InsertAll
        } else {
            crate::error::BulkMethod::InsertAllBang
        }
    }
    fn run_on(self, db: &E) -> impl Future<Output = Result<u64>> + Send {
        self.__in_run(db)
    }
}

impl<M, S, E> BulkWrite<M, E> for crate::upsert::UpsertOn<M, S, crate::upsert::Bulk>
where
    M: Writable,
    S: crate::upsert::Ready,
    E: Executor + Suits<MultiStatement>,
{
    type Output = u64;
    fn method(&self) -> crate::error::BulkMethod {
        crate::error::BulkMethod::UpsertAll
    }
    fn run_on(self, db: &E) -> impl Future<Output = Result<u64>> + Send {
        self.__in_run(db)
    }
}
