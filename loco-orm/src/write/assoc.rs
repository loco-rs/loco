//! Association writers (SPEC §5.2, D111): `post.assoc(Post::comments).create(&db, new)`.
//!
//! `record.assoc(Relation)` answers a proxy chosen by the relation's kind, so a method that
//! does not exist for the kind (`set` on a `has_many`) does not compile. Every method takes
//! the connection explicitly, runs the owner's and the child's hooks, validations, counter
//! caches and `touch` through the ordinary typed write paths, and the sequences of more than
//! one statement (a replace, a through create) run in one transaction when handed a pool.

use std::marker::PhantomData;

use super::{
    delete_record, insert_in, Changes, Dependent, NewRow, OneRow, Writable,
};
use crate::ast::{BinOp, DeleteAst, Node};
use crate::error::{Error, Result};
use crate::exec::{Executor, Suits};
use crate::load::{Hop, Relation};
use crate::model::{key_filter, Keyed, Model};
use crate::query::{fetch_models, related_query};
use crate::types::{Bind, LogicalType, SqlType};

/// Every create shape, finished or not: the columns it sets so far. An association writer
/// completes the shape with the owner's key, so a shape that lacks only that column is
/// accepted; any other missing column is the database's `NotNullViolation`.
pub trait PartialRow<M: Model> {
    /// The columns the shape sets, in call order.
    #[doc(hidden)]
    fn __partial(self) -> Vec<(&'static str, Bind)>;
}

/// A create shape with the association's key already set: `.create(&db)` inserts it.
/// `assoc(..).build(new)` returns one; it is also a [`NewRow`], so it goes into
/// `insert_many`.
#[must_use = "a built row does nothing until `.create(db)` is awaited"]
pub struct Built<M: Model> {
    values: Vec<(&'static str, Bind)>,
    _model: PhantomData<fn() -> M>,
}

impl<M: Model> Built<M> {
    fn new(values: Vec<(&'static str, Bind)>) -> Self {
        Self {
            values,
            _model: PhantomData,
        }
    }
}

impl<M: Writable> Built<M> {
    /// Insert the row and return it as stored.
    pub async fn create<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        super::insert::<M, E>(self.values, db).await
    }
}

impl<M: Model> NewRow<M> for Built<M> {
    fn __values(self) -> Vec<(&'static str, Bind)> {
        self.values
    }
}

impl<M: Model> PartialRow<M> for Built<M> {
    fn __partial(self) -> Vec<(&'static str, Bind)> {
        self.values
    }
}

/// A relation that can write: it names the proxy `record.assoc(Rel)` answers.
pub trait Assoc: Relation {
    /// The proxy of this kind of relation.
    type Proxy<'a>: Sized;
    /// Make the proxy for `owner`.
    #[doc(hidden)]
    fn __proxy(owner: &Self::Source) -> Self::Proxy<'_>;
}

/// A `has_one` / `has_many` over one link, with its `dependent` option.
pub trait Owns: Relation {
    /// The relation's `dependent`, when it has one.
    const DEPENDENT: Option<Dependent>;
}

/// A `has_one` / `has_many … through` over one plain link to a join model.
pub trait ThroughJoin: Relation {
    /// The join model.
    type Join: Joined;
    /// The relation's `dependent`, when it has one.
    const DEPENDENT: Option<Dependent>;
}

/// A model that can be the join of a `has_many … through`: keyed (its rows go one by one,
/// with hooks) or keyless (its rows go by their column values). Emitted by `#[model]`.
pub trait Joined: Model + Writable {
    /// Take `rows` out of the join the way `how` says.
    #[doc(hidden)]
    fn __remove<E: Executor>(
        rows: &[Self],
        column: &'static str,
        how: Option<Dependent>,
        db: &E,
    ) -> impl std::future::Future<Output = Result<()>> + Send;

    /// Point `row` at another target: set `column`.
    #[doc(hidden)]
    fn __retarget<E: Executor>(
        row: &Self,
        column: &'static str,
        value: Bind,
        db: &E,
    ) -> impl std::future::Future<Output = Result<Self>> + Send;
}

/// [`Joined::__retarget`] for a keyed join: one `UPDATE` of the row.
#[doc(hidden)]
pub async fn retarget_keyed_row<M: Keyed + Writable, E: Executor>(
    row: &M,
    column: &'static str,
    value: Bind,
    db: &E,
) -> Result<M> {
    write_columns::<M, E>(row, vec![(column, value)], false, db).await
}

/// [`Joined::__retarget`] for a keyless join: the row goes and its replacement comes.
#[doc(hidden)]
pub async fn retarget_unkeyed_row<M: Model + Writable, E: Executor>(
    row: &M,
    column: &'static str,
    value: Bind,
    db: &E,
) -> Result<M> {
    remove_unkeyed_rows::<M, E>(std::slice::from_ref(row), column, None, db).await?;
    let mut values: Vec<(&'static str, Bind)> = M::COLUMNS
        .iter()
        .map(|c| c.name)
        .zip(row.__binds())
        .collect();
    for (name, bind) in &mut values {
        if *name == column {
            *bind = value.clone();
        }
    }
    insert_in::<M, E>(values, db).await
}

/// [`Joined::__remove`] for a keyless join: each row is deleted by its column values.
#[doc(hidden)]
pub async fn remove_unkeyed_rows<M: Model + Writable, E: Executor>(
    rows: &[M],
    _column: &'static str,
    _how: Option<Dependent>,
    db: &E,
) -> Result<()> {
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
        db.__execute(crate::render::delete(&ast, db.dialect())?).await?;
    }
    Ok(())
}

// ---- shared helpers ---------------------------------------------------------------------------

fn null_bind<M: Model>(column: &'static str) -> Bind {
    Bind::Null(
        M::COLUMNS
            .iter()
            .find(|c| c.name == column)
            .map_or(LogicalType::BigInt, |c| c.logical),
    )
}

/// Run `body` inside a transaction when `db` is a pool, else on `db` itself (D87).
macro_rules! in_tx {
    ($db:expr, $body:expr ; $($arg:expr),*) => {
        match $db.__pool() {
            Some(pool) => pool.transaction(async |tx| $body($($arg,)* tx).await).await,
            None => $body($($arg,)* $db).await,
        }
    };
}

fn link_values<R: Relation>(hop: &Hop, key: &R::Key) -> Vec<(&'static str, Bind)> {
    let mut values = vec![(hop.to_col, key.to_bind())];
    if let Some((_, type_column, stored)) = hop.extra {
        values.push((type_column, Bind::Text(stored.to_owned())));
    }
    values
}

fn one_hop<R: Relation>() -> Hop {
    R::hops().into_iter().next().expect("a relation has a link")
}

async fn write_columns<M, E>(
    record: &M,
    sets: Vec<(&'static str, Bind)>,
    skip_validation: bool,
    db: &E,
) -> Result<M>
where
    M: Keyed + Writable,
    E: Executor,
{
    let mut changes = Changes::<M, OneRow>::for_record(record.clone());
    for (column, bind) in sets {
        changes = changes.set(column, Node::Bind(bind));
    }
    if skip_validation {
        changes = changes.skip_validation();
    }
    changes.update_in(db).await
}

/// The rows of `R` that `owner` reaches, restricted to `only` keys when given.
async fn members<R, E>(
    key: &R::Key,
    only: Option<&[<R::Target as Keyed>::Key]>,
    db: &E,
) -> Result<Vec<R::Target>>
where
    R: Relation,
    R::Target: Keyed,
    E: Executor,
{
    let mut ast = related_query::<R>(key).into_ast();
    if let Some(keys) = only {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        ast.and_filter(Node::In {
            expr: Box::new(Node::column(
                <R::Target as Model>::TABLE,
                <R::Target as Keyed>::KEY_COLUMN,
            )),
            list: keys.iter().map(|k| Node::Bind(k.to_bind())).collect(),
            negated: false,
        });
    }
    fetch_models::<R::Target, E>(ast, db).await
}

/// `DELETE FROM table WHERE key = ?`: no hooks, no dependents (Rails `delete`).
async fn delete_row<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<u64> {
    let ast = DeleteAst {
        table: M::TABLE,
        filter: Some(key_filter::<M>(&record.key())),
    };
    db.__execute(crate::render::delete(&ast, db.dialect())?).await
}

/// Take `children` out of the association the way `dependent` says: `Delete` destroys each
/// (hooks and dependents run), `DeleteAll` deletes the rows, anything else clears the
/// foreign key (Rails' default for a `has_many`, `nullify`).
async fn remove_children<R, E>(
    hop: &Hop,
    children: &[R::Target],
    how: Option<Dependent>,
    db: &E,
) -> Result<()>
where
    R: Relation,
    R::Target: Keyed + Writable,
    E: Executor,
{
    for child in children {
        match how {
            Some(Dependent::Delete) => delete_record::<R::Target, E>(child, db).await?,
            Some(Dependent::DeleteAll) => {
                delete_row::<R::Target, E>(child, db).await?;
            }
            _ => {
                let sets = vec![(hop.to_col, null_bind::<R::Target>(hop.to_col))];
                write_columns::<R::Target, E>(child, sets, true, db).await?;
            }
        }
    }
    Ok(())
}

// ---- has_many ---------------------------------------------------------------------------------

/// What `record.assoc(Rel)` answers for a `has_many` over one link.
pub struct HasManyOf<'a, R: Relation> {
    owner: &'a R::Source,
}

impl<'a, R: Relation> HasManyOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self { owner }
    }
}

impl<R> HasManyOf<'_, R>
where
    R: Owns,
    R::Target: Keyed + Writable,
{
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key")
    }

    /// A create shape with this owner's key set (`post.comments.build`); nothing is written.
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        let mut values = new.__partial();
        values.extend(link_values::<R>(&one_hop::<R>(), &self.key()));
        Built::new(values)
    }

    /// Insert a child of this owner (`post.comments.create(..)`): the shape plus the key.
    /// Validations, callbacks and counter caches of the child run.
    pub async fn create<E, N>(&self, db: &E, new: N) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        self.build(new).create(db).await
    }

    /// Make `child` this owner's (`post.comments << comment`): sets the key and saves,
    /// returning the child as stored.
    pub async fn push<E>(&self, db: &E, child: &R::Target) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let sets = link_values::<R>(&one_hop::<R>(), &self.key());
        match db.__pool() {
            Some(pool) => {
                pool.transaction(async |tx| write_columns(child, sets, false, tx).await)
                    .await
            }
            None => write_columns(child, sets, false, db).await,
        }
    }

    /// Take `child` out of the collection as `dependent` says (Rails `collection.delete`):
    /// `delete` destroys it, `delete_all` deletes the row, otherwise the key is cleared.
    /// A child that is not this owner's is left alone. Answers how many rows were taken out.
    pub async fn delete<E>(&self, db: &E, child: &R::Target) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.take(db, &[child.key()], R::DEPENDENT).await
    }

    /// Destroy `child` through its own delete, whatever `dependent` says
    /// (`collection.destroy`).
    pub async fn destroy<E>(&self, db: &E, child: &R::Target) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        self.take(db, &[child.key()], Some(Dependent::Delete)).await
    }

    async fn take<E: Executor>(
        &self,
        db: &E,
        keys: &[<R::Target as Keyed>::Key],
        how: Option<Dependent>,
    ) -> Result<u64> {
        async fn run<R, E>(
            key: &R::Key,
            keys: &[<R::Target as Keyed>::Key],
            how: Option<Dependent>,
            db: &E,
        ) -> Result<u64>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let found = members::<R, E>(key, Some(keys), db).await?;
            remove_children::<R, E>(&one_hop::<R>(), &found, how, db).await?;
            Ok(found.len() as u64)
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key, keys, how)
    }

    /// Empty the collection without running the children's callbacks (`collection.clear`,
    /// `delete_all`): `delete` and `delete_all` delete the rows, anything else clears the
    /// key. Answers how many children there were.
    pub async fn clear<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let how = match R::DEPENDENT {
            Some(Dependent::Delete | Dependent::DeleteAll) => Dependent::DeleteAll,
            _ => Dependent::Nullify,
        };
        let key = self.key();
        let count = related_query::<R>(&key).count(db).await?;
        crate::write::run_dependent::<R, E>(how, self.owner, db).await?;
        Ok(count.unsigned_abs())
    }

    /// Destroy every child through its own delete (`collection.destroy_all`).
    pub async fn destroy_all<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(key: &R::Key, db: &E) -> Result<u64>
        where
            R: Relation,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let found = members::<R, E>(key, None, db).await?;
            for child in &found {
                delete_record::<R::Target, E>(child, db).await?;
            }
            Ok(found.len() as u64)
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key)
    }

    /// Make the collection exactly `children` (`post.comments = [..]`): the current ones that
    /// are not in the list leave as `dependent` says, the others join. Answers the owner's
    /// children after the change, in key order.
    pub async fn replace<E>(&self, db: &E, children: &[R::Target]) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(key: &R::Key, children: &[R::Target], db: &E) -> Result<Vec<R::Target>>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let hop = one_hop::<R>();
            let wanted: Vec<_> = children.iter().map(Keyed::key).collect();
            let current = members::<R, E>(key, None, db).await?;
            let leaving: Vec<R::Target> = current
                .iter()
                .filter(|c| !wanted.contains(&c.key()))
                .cloned()
                .collect();
            remove_children::<R, E>(&hop, &leaving, R::DEPENDENT, db).await?;
            let mut out = Vec::with_capacity(children.len());
            for child in children {
                let joined = current.iter().any(|c| c.key() == child.key());
                if joined {
                    out.push(child.clone());
                } else {
                    let sets = link_values::<R>(&hop, key);
                    out.push(write_columns::<R::Target, E>(child, sets, false, db).await?);
                }
            }
            Ok(out)
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key, children)
    }

    /// `post.comment_ids = [..]`: find the rows (`NotFound` when one is missing) and
    /// [`replace`](Self::replace) the collection with them.
    pub async fn set_ids<E>(
        &self,
        db: &E,
        ids: impl IntoIterator<Item = <R::Target as Keyed>::Key>,
    ) -> Result<Vec<R::Target>>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        let rows = <R::Target as Keyed>::find_many(ids, db).await?;
        self.replace(db, &rows).await
    }
}

// ---- has_one ----------------------------------------------------------------------------------

/// What `record.assoc(Rel)` answers for a `has_one` over one link.
pub struct HasOneOf<'a, R: Relation> {
    owner: &'a R::Source,
}

impl<'a, R: Relation> HasOneOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self { owner }
    }
}

impl<R> HasOneOf<'_, R>
where
    R: Owns,
    R::Target: Keyed + Writable,
{
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key")
    }

    /// `firm.reload_account`: the owner's current target, read again (`None` when it has none).
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        crate::query::related_query::<R>(&self.key()).first(db).await
    }

    /// A create shape with this owner's key set (`build_account`); nothing is written and
    /// the current target stays.
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        let mut values = new.__partial();
        values.extend(link_values::<R>(&one_hop::<R>(), &self.key()));
        Built::new(values)
    }

    /// Insert the new target (`create_account`), then take the old one out as `dependent`
    /// says, as Rails does: the old target goes even when the new one fails to save.
    pub async fn create<E, N>(&self, db: &E, new: N) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
        N: PartialRow<R::Target>,
    {
        let values = self.build(new).values;
        async fn run<R, E>(
            key: &R::Key,
            values: Vec<(&'static str, Bind)>,
            db: &E,
        ) -> Result<R::Target>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let created = insert_in::<R::Target, E>(values, db).await;
            let keep = created.as_ref().ok().map(Keyed::key);
            let old: Vec<R::Target> = members::<R, E>(key, None, db)
                .await?
                .into_iter()
                .filter(|c| Some(c.key()) != keep)
                .collect();
            remove_children::<R, E>(&one_hop::<R>(), &old, R::DEPENDENT, db).await?;
            created
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key, values)
    }

    /// Make `target` this owner's one (`firm.account = account`): the current target, when
    /// it is another row, leaves as `dependent` says; then the key is set on `target` and it
    /// is saved. Answers `target` as stored.
    pub async fn set<E>(&self, db: &E, target: &R::Target) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(key: &R::Key, target: &R::Target, db: &E) -> Result<R::Target>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let hop = one_hop::<R>();
            let old: Vec<R::Target> = members::<R, E>(key, None, db)
                .await?
                .into_iter()
                .filter(|c| c.key() != target.key())
                .collect();
            remove_children::<R, E>(&hop, &old, R::DEPENDENT, db).await?;
            write_columns::<R::Target, E>(target, link_values::<R>(&hop, key), false, db).await
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key, target)
    }

    /// `firm.account = nil`: the current target leaves as `dependent` says. Answers whether
    /// there was one.
    pub async fn clear<E>(&self, db: &E) -> Result<bool>
    where
        E: Executor + Suits<<R::Target as Model>::Write>,
    {
        async fn run<R, E>(key: &R::Key, db: &E) -> Result<bool>
        where
            R: Owns,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let old = members::<R, E>(key, None, db).await?;
            remove_children::<R, E>(&one_hop::<R>(), &old, R::DEPENDENT, db).await?;
            Ok(!old.is_empty())
        }
        let key = self.key();
        in_tx!(db, run::<R, _>; &key)
    }
}

// ---- belongs_to -------------------------------------------------------------------------------

/// What `record.assoc(Rel)` answers for a `belongs_to`.
pub struct BelongsToOf<'a, R: Relation> {
    owner: &'a R::Source,
}

impl<'a, R: Relation> BelongsToOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self { owner }
    }
}

impl<R> BelongsToOf<'_, R>
where
    R: Relation,
    R::Source: Keyed + Writable,
    R::Target: Keyed,
{
    /// `comment.build_post(..)`: a create shape for the target. Nothing is written and the
    /// owner keeps pointing where it did; `.create(db)` stores the target, and
    /// [`set`](Self::set) then points the owner at it.
    pub fn build<N: PartialRow<R::Target>>(&self, new: N) -> Built<R::Target> {
        Built::new(new.__partial())
    }

    /// `comment.reload_post`: the owner's current target, read again (`None` when the key is
    /// null or points at no row).
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        match R::source_key(self.owner) {
            Some(key) => crate::query::related_query::<R>(&key).first(db).await,
            None => Ok(None),
        }
    }

    /// `comment.post = post; comment.save`: set the foreign key to `target`'s key and save the
    /// owner, with its callbacks, counter caches and `touch`. Answers the owner as stored.
    pub async fn set<E>(&self, db: &E, target: &R::Target) -> Result<R::Source>
    where
        E: Executor + Suits<<R::Source as Model>::Write>,
    {
        let hop = one_hop::<R>();
        let sets = vec![(hop.from_col, target.key().to_bind())];
        match db.__pool() {
            Some(pool) => {
                pool.transaction(async |tx| write_columns(self.owner, sets, false, tx).await)
                    .await
            }
            None => write_columns(self.owner, sets, false, db).await,
        }
    }

    /// `comment.create_post(..)`: insert `new`, point the owner at it and save the owner.
    /// Answers the owner as stored and the new target.
    pub async fn create<E, N>(&self, db: &E, new: N) -> Result<(R::Source, R::Target)>
    where
        R::Target: Writable,
        E: Executor + Suits<<R::Source as Model>::Write> + Suits<<R::Target as Model>::Write>,
        N: NewRow<R::Target>,
    {
        let hop = one_hop::<R>();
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
            let sets = vec![(hop.from_col, target.key().to_bind())];
            let owner = write_columns::<R::Source, E>(owner, sets, false, db).await?;
            Ok((owner, target))
        }
        let values = new.__values();
        in_tx!(db, run::<R, _>; &hop, self.owner, values)
    }
}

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
        let sets = vec![(hop.from_col, null_bind::<R::Source>(hop.from_col))];
        match db.__pool() {
            Some(pool) => {
                pool.transaction(async |tx| write_columns(self.owner, sets, false, tx).await)
                    .await
            }
            None => write_columns(self.owner, sets, false, db).await,
        }
    }
}

// ---- has_many / has_one through ---------------------------------------------------------------

/// The two links of a `through` over one plain link: owner to join row, join row to target.
fn through_hops<R: Relation>(dialect: crate::error::Dialect) -> Result<(Hop, Hop)> {
    let mut hops = R::hops().into_iter();
    match (hops.next(), hops.next(), hops.next()) {
        (Some(to_join), Some(to_target), None) => Ok((to_join, to_target)),
        _ => Err(Error::Unsupported {
            feature: "an association writer on a nested `through`",
            dialect,
        }),
    }
}

fn join_values<R: Relation>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    target: Bind,
) -> Vec<(&'static str, Bind)> {
    let mut values = link_values::<R>(to_join, owner);
    values.push((to_target.from_col, target));
    values
}

/// The join rows between `owner` and (when given) `target`.
async fn join_rows<R, E>(
    to_join: &Hop,
    to_target: &Hop,
    owner: &R::Key,
    target: Option<Bind>,
    db: &E,
) -> Result<Vec<<R as ThroughJoin>::Join>>
where
    R: ThroughJoin,
    E: Executor,
{
    let mut ast = crate::query::Query::<R::Join>::new().into_ast();
    ast.and_filter(
        Node::column(to_join.to_table, to_join.to_col).binary(BinOp::Eq, Node::Bind(owner.to_bind())),
    );
    if let Some((table, column, stored)) = to_join.extra {
        ast.and_filter(
            Node::column(table, column).binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_owned()))),
        );
    }
    if let Some(target) = target {
        ast.and_filter(
            Node::column(to_join.to_table, to_target.from_col).binary(BinOp::Eq, Node::Bind(target)),
        );
    }
    fetch_models::<R::Join, E>(ast, db).await
}

async fn remove_join_rows<J: Joined, E: Executor>(
    rows: &[J],
    column: &'static str,
    how: Option<Dependent>,
    db: &E,
) -> Result<()> {
    J::__remove(rows, column, how, db).await
}

/// [`Joined::__remove`] for a keyed join.
#[doc(hidden)]
pub async fn remove_keyed_rows<J: Keyed + Writable, E: Executor>(
    rows: &[J],
    column: &'static str,
    how: Option<Dependent>,
    db: &E,
) -> Result<()> {
    for row in rows {
        match how {
            Some(Dependent::Delete) => delete_record::<J, E>(row, db).await?,
            Some(Dependent::Nullify) => {
                let sets = vec![(column, null_bind::<J>(column))];
                write_columns::<J, E>(row, sets, true, db).await?;
            }
            _ => {
                delete_row::<J, E>(row, db).await?;
            }
        }
    }
    Ok(())
}

/// What `record.assoc(Rel)` answers for a `has_many … through` over one plain link.
pub struct ThroughManyOf<'a, R: Relation> {
    owner: &'a R::Source,
}

impl<'a, R: Relation> ThroughManyOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self { owner }
    }
}

impl<R> ThroughManyOf<'_, R>
where
    R: ThroughJoin,
    R::Target: Keyed + Writable,
{
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key")
    }

    /// Insert the target (`post.tags.create(..)`), then the join row that links it. Answers
    /// the target.
    pub async fn create<E, N>(&self, db: &E, new: N) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>,
        N: NewRow<R::Target>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        async fn run<R, E>(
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
            let target = insert_in::<R::Target, E>(values, db).await?;
            let join = join_values::<R>(&hops.0, &hops.1, owner, target.key().to_bind());
            insert_in::<R::Join, E>(join, db).await?;
            Ok(target)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let values = new.__values();
        in_tx!(db, run::<R, _>; &hops, &key, values)
    }

    /// Link `target` to this owner (`post.tags << tag`): insert the join row and answer it.
    /// The join model's other required columns need defaults.
    pub async fn push<E>(&self, db: &E, target: &R::Target) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        let join = join_values::<R>(&to_join, &to_target, &self.key(), target.key().to_bind());
        super::insert::<R::Join, E>(join, db).await
    }

    /// Unlink `target` (`post.tags.delete(tag)`): the join rows between the two are taken
    /// out as `dependent` says: `delete` destroys each, `nullify` clears the target key on
    /// them, otherwise they are deleted. The target row stays. Answers how many join rows.
    pub async fn delete<E>(&self, db: &E, target: &R::Target) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        self.unlink(db, Some(target), <R as ThroughJoin>::DEPENDENT).await
    }

    /// Unlink `target` by destroying each join row through its own delete, whatever
    /// `dependent` says (`collection.destroy`).
    pub async fn destroy<E>(&self, db: &E, target: &R::Target) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        self.unlink(db, Some(target), Some(Dependent::Delete)).await
    }

    /// Unlink every target (`collection.clear`): the join rows are deleted.
    pub async fn clear<E>(&self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let how = match <R as ThroughJoin>::DEPENDENT {
            Some(Dependent::Nullify) => Some(Dependent::Nullify),
            _ => Some(Dependent::DeleteAll),
        };
        self.unlink(db, None, how).await
    }

    async fn unlink<E: Executor>(
        &self,
        db: &E,
        target: Option<&R::Target>,
        how: Option<Dependent>,
    ) -> Result<u64> {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        async fn run<R, E>(
            hops: &(Hop, Hop),
            owner: &R::Key,
            target: Option<Bind>,
            how: Option<Dependent>,
            db: &E,
        ) -> Result<u64>
        where
            R: ThroughJoin,
            E: Executor,
        {
            let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, target, db).await?;
            remove_join_rows::<R::Join, E>(&rows, hops.1.from_col, how, db).await?;
            Ok(rows.len() as u64)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let target = target.map(|t| t.key().to_bind());
        in_tx!(db, run::<R, _>; &hops, &key, target, how)
    }

    /// Make the collection exactly `targets` (`post.tags = [..]`): join rows of targets that
    /// are not in the list go (as in [`delete`](Self::delete)), the missing ones are
    /// inserted. Answers how many join rows were added.
    pub async fn replace<E>(&self, db: &E, targets: &[R::Target]) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        async fn run<R, E>(
            hops: &(Hop, Hop),
            owner: &R::Key,
            targets: &[R::Target],
            db: &E,
        ) -> Result<u64>
        where
            R: ThroughJoin,
            R::Target: Keyed + Writable,
            E: Executor,
        {
            let current = join_rows::<R, E>(&hops.0, &hops.1, owner, None, db).await?;
            let wanted: Vec<Bind> = targets.iter().map(|t| t.key().to_bind()).collect();
            let mut linked: Vec<Bind> = Vec::new();
            let mut leaving = Vec::new();
            for row in current {
                let column = crate::model::bind_of::<R::Join>(&row, hops.1.from_col);
                match column {
                    Some(bind) if wanted.contains(&bind) && !linked.contains(&bind) => {
                        linked.push(bind);
                    }
                    _ => leaving.push(row),
                }
            }
            remove_join_rows::<R::Join, E>(&leaving, hops.1.from_col, <R as ThroughJoin>::DEPENDENT, db)
                .await?;
            let mut added = 0;
            for bind in wanted {
                if linked.contains(&bind) {
                    continue;
                }
                linked.push(bind.clone());
                let join = join_values::<R>(&hops.0, &hops.1, owner, bind);
                insert_in::<R::Join, E>(join, db).await?;
                added += 1;
            }
            Ok(added)
        }
        let hops = (to_join, to_target);
        let key = self.key();
        in_tx!(db, run::<R, _>; &hops, &key, targets)
    }

    /// `post.tag_ids = [..]`: find the rows (`NotFound` when one is missing) and
    /// [`replace`](Self::replace) the collection with them.
    pub async fn set_ids<E>(
        &self,
        db: &E,
        ids: impl IntoIterator<Item = <R::Target as Keyed>::Key>,
    ) -> Result<u64>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let rows = <R::Target as Keyed>::find_many(ids, db).await?;
        self.replace(db, &rows).await
    }
}

/// What `record.assoc(Rel)` answers for a `has_one … through` over one plain link.
pub struct ThroughOneOf<'a, R: Relation> {
    owner: &'a R::Source,
}

impl<'a, R: Relation> ThroughOneOf<'a, R> {
    #[doc(hidden)]
    pub const fn __new(owner: &'a R::Source) -> Self {
        Self { owner }
    }
}

impl<R> ThroughOneOf<'_, R>
where
    R: ThroughJoin,
    R::Target: Keyed + Writable,
{
    fn key(&self) -> R::Key {
        R::source_key(self.owner).expect("an owner has a key")
    }

    /// `member.reload_club`: the owner's current target through its join row, read again.
    pub async fn reload<E: Executor>(&self, db: &E) -> Result<Option<R::Target>> {
        crate::query::related_query::<R>(&self.key()).first(db).await
    }

    /// Point the owner's join row at `target` (`member.club = club`): an existing join row is
    /// updated (so a join row with extra columns is kept), else one is inserted. Answers the
    /// join row.
    pub async fn set<E>(&self, db: &E, target: &R::Target) -> Result<R::Join>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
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
            let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, None, db).await?;
            match rows.first() {
                Some(row) => {
                    <R::Join as Joined>::__retarget(row, hops.1.from_col, target, db).await
                }
                None => {
                    let join = join_values::<R>(&hops.0, &hops.1, owner, target);
                    insert_in::<R::Join, E>(join, db).await
                }
            }
        }
        let hops = (to_join, to_target);
        let key = self.key();
        let target = target.key().to_bind();
        in_tx!(db, run::<R, _>; &hops, &key, target)
    }

    /// Insert the target, then link it (`member.create_club(..)`). Answers the target.
    pub async fn create<E, N>(&self, db: &E, new: N) -> Result<R::Target>
    where
        E: Executor + Suits<<R::Target as Model>::Write> + Suits<<R::Join as Model>::Write>,
        N: NewRow<R::Target>,
    {
        let target = super::insert::<R::Target, E>(new.__values(), db).await?;
        self.set(db, &target).await?;
        Ok(target)
    }

    /// `member.club = nil`: the join row is destroyed (Rails). Answers whether there was one.
    pub async fn clear<E>(&self, db: &E) -> Result<bool>
    where
        E: Executor + Suits<<R::Join as Model>::Write>,
    {
        let (to_join, to_target) = through_hops::<R>(db.dialect())?;
        async fn run<R, E>(hops: &(Hop, Hop), owner: &R::Key, db: &E) -> Result<bool>
        where
            R: ThroughJoin,
            E: Executor,
        {
            let rows = join_rows::<R, E>(&hops.0, &hops.1, owner, None, db).await?;
            remove_join_rows::<R::Join, E>(&rows, hops.1.from_col, Some(Dependent::Delete), db)
                .await?;
            Ok(!rows.is_empty())
        }
        let hops = (to_join, to_target);
        let key = self.key();
        in_tx!(db, run::<R, _>; &hops, &key)
    }
}

