//! Writes (SPEC §6): create, update and delete. Every statement is built from the
//! model's metadata; values are always binds.

use std::marker::PhantomData;

use crate::ast::{DeleteAst, InsertAst, Node, SelectAst, UpdateAst};
use crate::error::Dialect;
use crate::error::{Error, Result};
use crate::exec::{Executor, InTransaction, Suits};
use crate::expr::{AssignExpr, Operand};
use crate::model::{key_filter, Column, Keyed, Model, Morph, Writable};
use crate::scope::Within;
use crate::types::{Bind, NotNull, SqlType};

/// Create-shape state: the required column has a value.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct Set;
/// Create-shape state: the required column has no value yet.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct Unset;

fn column_names<M: Model>() -> Vec<&'static str> {
    M::COLUMNS.iter().map(|c| c.name).collect()
}

fn decode_returned<M: Model>(rows: &[crate::driver::Row]) -> Result<M> {
    match rows.first() {
        Some(row) => M::__from_row(row, 0),
        None => Err(Error::NotFound { model: M::NAME }),
    }
}

/// `INSERT … RETURNING` one row. Columns that were not given are left to the
/// database default; `created_at` and `updated_at` are set from the executor's clock.
#[doc(hidden)]
pub async fn insert<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<M>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    let (columns, binds) = stored_row::<M>(given, &db.now().to_bind());
    let ast = InsertAst {
        table: M::TABLE,
        columns,
        rows: vec![binds],
        ignore_conflicts: false,
        returning: column_names::<M>(),
    };
    let statement = crate::render::insert(&ast, db.dialect())?;
    let rows = db.__fetch(statement).await?;
    decode_returned::<M>(&rows)
}

/// `INSERT` one row without `RETURNING`: the number of rows inserted.
#[doc(hidden)]
pub async fn insert_only<M, E>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<u64>
where
    M: Model,
    E: Executor + Suits<M::Write>,
{
    let (columns, binds) = stored_row::<M>(given, &db.now().to_bind());
    let ast = InsertAst {
        table: M::TABLE,
        columns,
        rows: vec![binds],
        ignore_conflicts: false,
        returning: Vec::new(),
    };
    db.__execute(crate::render::insert(&ast, db.dialect())?)
        .await
}

/// What one create shape stores: a setter called twice keeps its last value, the
/// managed timestamps are filled in, and the columns are in the model's order, so
/// that two rows setting the same columns have the same column list.
fn stored_row<M: Model>(
    given: Vec<(&'static str, Bind)>,
    now: &Bind,
) -> (Vec<&'static str>, Vec<Bind>) {
    let mut values: Vec<(&'static str, Bind)> = Vec::with_capacity(given.len());
    for (name, bind) in given {
        match values.iter_mut().find(|(seen, _)| *seen == name) {
            Some(slot) => slot.1 = bind,
            None => values.push((name, bind)),
        }
    }
    for managed in [M::CREATED_AT, M::UPDATED_AT].into_iter().flatten() {
        if !values.iter().any(|(name, _)| *name == managed) {
            values.push((managed, now.clone()));
        }
    }
    values.sort_by_key(|(name, _)| M::COLUMNS.iter().position(|c| c.name == *name));
    values.into_iter().unzip()
}

/// A finished create shape — every required column set — as one row of
/// [`InsertMany`]. `#[model]` implements it for `NewPost<..>`; it is what
/// `Post::insert_many` takes.
pub trait NewRow<M: Model> {
    /// The columns the shape sets, in call order.
    #[doc(hidden)]
    fn __values(self) -> Vec<(&'static str, Bind)>;
}

/// The most binds one statement may carry (SPEC §13).
const fn bind_limit(dialect: Dialect) -> usize {
    match dialect {
        Dialect::Sqlite => 32_766,
        Dialect::Postgres => 65_535,
    }
}

/// A bulk insert, from `Post::insert_many(rows)`: the rows go out in as few
/// statements as the bind limit allows, which is why it runs only inside a
/// transaction. Managed timestamps are set; hooks do not run (SPEC §6.2).
#[must_use = "an insert does nothing until `.run(tx)` or `.returning(tx)` is awaited"]
pub struct InsertMany<M> {
    rows: Vec<Vec<(&'static str, Bind)>>,
    ignore_conflicts: bool,
    _model: PhantomData<fn() -> M>,
}

impl<M: Writable> InsertMany<M> {
    #[doc(hidden)]
    pub fn __new<R>(rows: R) -> Self
    where
        R: IntoIterator,
        R::Item: NewRow<M>,
    {
        Self {
            rows: rows.into_iter().map(NewRow::__values).collect(),
            ignore_conflicts: false,
            _model: PhantomData,
        }
    }

    /// Skip the rows that would break a unique constraint (`ON CONFLICT DO NOTHING`)
    /// instead of failing; `run` then counts only the rows that were inserted.
    pub const fn on_conflict_ignore(mut self) -> Self {
        self.ignore_conflicts = true;
        self
    }

    /// The statements to send: consecutive rows that set the same columns share one
    /// `INSERT`, split so that none carries more than `limit` binds.
    fn statements(self, now: &Bind, limit: usize, returning: &[&'static str]) -> Vec<InsertAst> {
        let mut out: Vec<InsertAst> = Vec::new();
        for given in self.rows {
            let (columns, binds) = stored_row::<M>(given, now);
            // A row of defaults only is `DEFAULT VALUES`, which inserts one row.
            let room = if columns.is_empty() {
                1
            } else {
                (limit / columns.len()).max(1)
            };
            match out.last_mut() {
                Some(last) if last.columns == columns && last.rows.len() < room => {
                    last.rows.push(binds);
                }
                _ => out.push(InsertAst {
                    table: M::TABLE,
                    columns,
                    rows: vec![binds],
                    ignore_conflicts: self.ignore_conflicts,
                    returning: returning.to_vec(),
                }),
            }
        }
        out
    }

    /// Insert the rows and return how many were inserted. No rows, no statement.
    ///
    /// # Errors
    /// Any database error; the surrounding transaction decides what is kept.
    pub async fn run<E>(self, db: &E) -> Result<u64>
    where
        E: InTransaction + Suits<M::Write>,
    {
        let dialect = db.dialect();
        let mut inserted = 0;
        for ast in self.statements(&db.now().to_bind(), bind_limit(dialect), &[]) {
            inserted += db.__execute(crate::render::insert(&ast, dialect)?).await?;
        }
        Ok(inserted)
    }

    /// Insert the rows and return them as the database stored them, in input order
    /// (rows skipped by `on_conflict_ignore` are absent).
    ///
    /// # Errors
    /// Any database error; the surrounding transaction decides what is kept.
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>>
    where
        E: InTransaction + Suits<M::Write>,
    {
        let dialect = db.dialect();
        let mut stored = Vec::with_capacity(self.rows.len());
        let columns = column_names::<M>();
        for ast in self.statements(&db.now().to_bind(), bind_limit(dialect), &columns) {
            for row in db.__fetch(crate::render::insert(&ast, dialect)?).await? {
                stored.push(M::__from_row(&row, 0)?);
            }
        }
        Ok(stored)
    }
}

/// Changeset target: one stored record. `PostChanges<OneRow>` is what
/// `post.change()` returns.
pub struct OneRow(());
/// Changeset target: every row matching a query. `PostChanges<ManyRows>` is what
/// `query.change()` returns.
pub struct ManyRows(());

/// What a changeset writes to.
enum Target<M> {
    Record(M),
    Query(Box<SelectAst>),
}

/// The changeset behind the type `#[model]` generates (`PostChanges<T>`), which is
/// the one to name: the columns to write and what to write them on (SPEC §6.3).
#[doc(hidden)]
pub struct Changes<M, T> {
    sets: Vec<(&'static str, Node)>,
    target: Target<M>,
    _target: PhantomData<fn() -> T>,
}

impl<M: Model, T> Changes<M, T> {
    /// Record `column = node`; a later call for the same column replaces the earlier.
    fn set(mut self, column: &'static str, node: Node) -> Self {
        self.sets.retain(|(name, _)| *name != column);
        self.sets.push((column, node));
        self
    }

    /// Set a NOT NULL column of this model to a value or an expression that cannot
    /// be NULL and reads no other table.
    #[doc(hidden)]
    pub fn __put<C, V, I>(self, value: V) -> Self
    where
        C: Column<Model = M>,
        V: Operand<C, C::Type, Null = NotNull>,
        V::Out: Within<M, I>,
    {
        self.set(C::NAME, value.operand_node().0)
    }

    /// Set a nullable column of this model.
    #[doc(hidden)]
    pub fn __assign<C, V, W, I>(self, value: V) -> Self
    where
        C: Column<Model = M>,
        V: AssignExpr<C, W>,
        V::Out: Within<M, I>,
    {
        self.set(C::NAME, value.assign_node())
    }

    /// Set a polymorphic reference: its kind and its key.
    #[doc(hidden)]
    pub fn __morph<P: Morph<Model = M>>(self, stored: &str, id: Bind) -> Self {
        self.set(P::TYPE_COLUMN, Node::Bind(Bind::Text(stored.to_string())))
            .set(P::ID_COLUMN, Node::Bind(id))
    }
}

impl<M: Keyed + Writable> Changes<M, OneRow> {
    pub(crate) fn for_record(record: M) -> Self {
        Self {
            sets: Vec::new(),
            target: Target::Record(record),
            _target: PhantomData,
        }
    }

    /// Write the columns whose value differs and return the stored row. When nothing
    /// differs no statement is sent. `Error::NotFound` when the row is gone.
    // TODO(spec §6.5): optimistic locking; TODO(spec §6.8): validation.
    pub async fn update<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self { sets, target, .. } = self;
        let Target::Record(record) = target else {
            return Err(Error::NotFound { model: M::NAME });
        };
        let current = record.__binds();
        let mut sets: Vec<(&'static str, Node)> = sets
            .into_iter()
            .filter(|(name, node)| match node {
                Node::Bind(bind) => {
                    let at = M::COLUMNS.iter().position(|c| c.name == *name);
                    match at.and_then(|i| current.get(i)) {
                        Some(existing) => !same_bind(existing, bind),
                        None => true,
                    }
                }
                _ => true,
            })
            .collect();
        if sets.is_empty() {
            return Ok(record);
        }
        if let Some(updated_at) = M::UPDATED_AT
            && !sets.iter().any(|(name, _)| *name == updated_at)
        {
            sets.push((updated_at, Node::Bind(db.now().to_bind())));
        }
        let ast = UpdateAst {
            table: M::TABLE,
            sets,
            filter: Some(key_filter::<M>(&record.key())),
            returning: column_names::<M>(),
        };
        let statement = crate::render::update(&ast, db.dialect())?;
        let rows = db.__fetch(statement).await?;
        decode_returned::<M>(&rows)
    }
}

/// Two binds hold the same value; a typed NULL equals any NULL.
fn same_bind(a: &Bind, b: &Bind) -> bool {
    match (a, b) {
        (Bind::Null(_), Bind::Null(_)) => true,
        _ => a == b,
    }
}

impl<M: Writable> Changes<M, ManyRows> {
    pub(crate) fn for_query(ast: SelectAst) -> Self {
        Self {
            sets: Vec::new(),
            target: Target::Query(Box::new(ast)),
            _target: PhantomData,
        }
    }

    /// One `UPDATE … WHERE`; returns the number of rows written. `updated_at` is set
    /// too. With no setter called no statement is sent.
    pub async fn update_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            mut sets, target, ..
        } = self;
        let Target::Query(query) = target else {
            return Err(Error::UnfilteredWrite {
                operation: "update_all",
            });
        };
        let never = query.filter.as_ref().and_then(Node::truth) == Some(false);
        let filter = bulk_filter::<M>(*query, "update_all", db.dialect())?;
        if sets.is_empty() || never {
            return Ok(0);
        }
        if let Some(updated_at) = M::UPDATED_AT
            && !sets.iter().any(|(name, _)| *name == updated_at)
        {
            sets.push((updated_at, Node::Bind(db.now().to_bind())));
        }
        let ast = UpdateAst {
            table: M::TABLE,
            sets,
            filter,
            returning: Vec::new(),
        };
        let statement = crate::render::update(&ast, db.dialect())?;
        db.__execute(statement).await
    }
}

/// The `WHERE` of a bulk write (SPEC §6.3). A plain query gives its own filter. A
/// query with a limit, an offset or joins cannot be written as `UPDATE`/`DELETE …
/// WHERE` on either dialect, so its rows are named by key instead:
/// `key IN (SELECT key FROM … WHERE … ORDER BY … LIMIT n)`.
fn bulk_filter<M: Model>(
    mut query: SelectAst,
    operation: &'static str,
    dialect: Dialect,
) -> Result<Option<Node>> {
    let update = operation == "update_all";
    // D71.6: grouping, a set operation, a CTE or a derived table select rows that
    // are not rows of the table.
    let rows_of_the_table = query.group_by.is_empty()
        && query.having.is_none()
        && !query.distinct
        && query.from.is_none()
        && query.set_ops.is_empty()
        && query.ctes.is_empty();
    if !rows_of_the_table {
        let feature = if update {
            "update_all on a query with grouping, DISTINCT, a set operation or a CTE"
        } else {
            "delete_all on a query with grouping, DISTINCT, a set operation or a CTE"
        };
        return Err(Error::Unsupported { feature, dialect });
    }
    // A limit says how many rows are meant, as a filter does.
    let limited = query.limit.is_some() || query.offset.is_some();
    if !limited {
        filtered(&query, operation)?;
    }
    if !limited && query.joins.is_empty() {
        return Ok(query.filter);
    }
    let mut keys = M::COLUMNS.iter().filter(|column| column.primary_key);
    let (Some(key), None) = (keys.next(), keys.next()) else {
        let feature = if update {
            "update_all with a limit, an offset or joins on a model without a single-column primary key"
        } else {
            "delete_all with a limit, an offset or joins on a model without a single-column primary key"
        };
        return Err(Error::Unsupported { feature, dialect });
    };
    let key = Node::column(M::TABLE, key.name);
    query.columns = vec![key.clone()];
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
    let unfiltered = match &query.filter {
        None => true,
        Some(node) => matches!(node.truth(), Some(true)),
    };
    if unfiltered && !query.all_rows {
        return Err(Error::UnfilteredWrite { operation });
    }
    Ok(())
}

pub(crate) async fn delete_record<M: Keyed, E: Executor>(record: &M, db: &E) -> Result<()> {
    let ast = DeleteAst {
        table: M::TABLE,
        filter: Some(key_filter::<M>(&record.key())),
    };
    let statement = crate::render::delete(&ast, db.dialect())?;
    match db.__execute(statement).await? {
        0 => Err(Error::NotFound { model: M::NAME }),
        _ => Ok(()),
    }
}

pub(crate) async fn delete_matching<M: Model, E: Executor>(
    query: SelectAst,
    db: &E,
) -> Result<u64> {
    let never = query.filter.as_ref().and_then(Node::truth) == Some(false);
    let filter = bulk_filter::<M>(query, "delete_all", db.dialect())?;
    if never {
        return Ok(0);
    }
    let ast = DeleteAst {
        table: M::TABLE,
        filter,
    };
    let statement = crate::render::delete(&ast, db.dialect())?;
    db.__execute(statement).await
}
