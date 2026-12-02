//! Writes (SPEC §6): create, update and delete. Every statement is built from the
//! model's metadata; values are always binds.

use std::marker::PhantomData;

use crate::ast::{DeleteAst, InsertAst, Node, SelectAst, UpdateAst};
use crate::error::{Error, Result};
use crate::exec::{Executor, Suits};
use crate::model::{key_filter, Keyed, Model};
use crate::types::{Bind, SqlType};

/// Create-shape state: the required column has a value.
#[derive(Clone, Copy, Debug)]
pub struct Set;
/// Create-shape state: the required column has no value yet.
#[derive(Clone, Copy, Debug)]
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
pub async fn insert<M: Model, E: Executor>(given: Vec<(&'static str, Bind)>, db: &E) -> Result<M> {
    // A setter called twice keeps its last value.
    let mut values: Vec<(&'static str, Bind)> = Vec::with_capacity(given.len());
    for (name, bind) in given {
        match values.iter_mut().find(|(seen, _)| *seen == name) {
            Some(slot) => slot.1 = bind,
            None => values.push((name, bind)),
        }
    }
    let now = db.now();
    for managed in [M::CREATED_AT, M::UPDATED_AT].into_iter().flatten() {
        if !values.iter().any(|(name, _)| *name == managed) {
            values.push((managed, now.to_bind()));
        }
    }
    let (columns, binds): (Vec<&'static str>, Vec<Bind>) = values.into_iter().unzip();
    let ast = InsertAst {
        table: M::TABLE,
        columns,
        values: binds,
        returning: column_names::<M>(),
    };
    let statement = crate::render::insert(&ast, db.dialect())?;
    let rows = db.__fetch(statement).await?;
    decode_returned::<M>(&rows)
}

/// Changeset target: one stored record.
pub struct OneRow<M>(M);
/// Changeset target: every row matching a query.
pub struct ManyRows(SelectAst);

/// A changeset: the columns to write and what to write them on (SPEC §6.3). The
/// setters come from the trait `#[model]` generates (`PostChanges`).
pub struct Changes<M, T> {
    sets: Vec<(&'static str, Node)>,
    target: T,
    _model: PhantomData<fn() -> M>,
}

impl<M, T> Changes<M, T> {
    /// Record `column = node`; a later call for the same column replaces the earlier.
    #[doc(hidden)]
    pub fn __set(mut self, column: &'static str, node: Node) -> Self {
        self.sets.retain(|(name, _)| *name != column);
        self.sets.push((column, node));
        self
    }
}

impl<M: Keyed> Changes<M, OneRow<M>> {
    pub(crate) fn for_record(record: M) -> Self {
        Self {
            sets: Vec::new(),
            target: OneRow(record),
            _model: PhantomData,
        }
    }

    /// Write the columns whose value differs and return the stored row. When nothing
    /// differs no statement is sent. `Error::NotFound` when the row is gone.
    // TODO(spec §6.5): optimistic locking; TODO(spec §6.8): validation.
    pub async fn update<E>(self, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            sets,
            target: OneRow(record),
            ..
        } = self;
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

impl<M: Model> Changes<M, ManyRows> {
    pub(crate) fn for_query(ast: SelectAst) -> Self {
        Self {
            sets: Vec::new(),
            target: ManyRows(ast),
            _model: PhantomData,
        }
    }

    /// One `UPDATE … WHERE`; returns the number of rows written. `updated_at` is set
    /// too. With no setter called no statement is sent.
    pub async fn update_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        let Self {
            mut sets,
            target: ManyRows(query),
            ..
        } = self;
        plain_query(&query, "update_all", db)?;
        if sets.is_empty() || matches!(query.filter, Some(Node::Const(false))) {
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
            filter: query.filter,
            returning: Vec::new(),
        };
        let statement = crate::render::update(&ast, db.dialect())?;
        db.__execute(statement).await
    }
}

/// `update_all` and `delete_all` take a filter only.
// TODO(spec §6.3): joins, limit and order in bulk writes (as a key subquery).
fn plain_query<E: Executor>(query: &SelectAst, feature: &'static str, db: &E) -> Result<()> {
    let plain = query.joins.is_empty()
        && query.group_by.is_empty()
        && query.having.is_none()
        && query.limit.is_none()
        && query.offset.is_none()
        && !query.distinct;
    if plain {
        Ok(())
    } else {
        let feature = match feature {
            "update_all" => "update_all on a query with joins, grouping, limit or offset",
            _ => "delete_all on a query with joins, grouping, limit or offset",
        };
        Err(Error::Unsupported {
            feature,
            dialect: db.dialect(),
        })
    }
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
    plain_query(&query, "delete_all", db)?;
    if matches!(query.filter, Some(Node::Const(false))) {
        return Ok(0);
    }
    let ast = DeleteAst {
        table: M::TABLE,
        filter: query.filter,
    };
    let statement = crate::render::delete(&ast, db.dialect())?;
    db.__execute(statement).await
}
