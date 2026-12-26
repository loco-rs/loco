//! `relation.scoping { .. }` as a value.
//!
//! Rails' block makes `relation` the *current scope* of its model: every `Model.all`,
//! `Model.first`, `Model.create` called inside, however deep in the call stack, starts from it.
//! That is an ambient, thread-local state, which loco-orm does not have (no ambient
//! connection or scope). A [`Scoped`] is the explicit form: the scope is a value you hold, and
//! the code that should see it takes the value or the query [`Scoped::all`] hands out, the way
//! `Model.all` does inside the block. Nesting is [`Scoped::scoping`] (the inner relation merged
//! over the outer one, inner values winning), the exclusive scope of
//! `Model.unscoped { .. }` is [`Scoped::unscoped`], and leaving the block restores the outer
//! scope because the outer value was never replaced.

use crate::model::Model;

use super::merge::LoadJoin;
use super::Query;

/// The current scope of a model, as a value (Rails `Model.current_scope`).
pub struct Scoped<M, S = M, L = ()> {
    scope: Query<M, S, L>,
    /// `scoping(all_queries: true)`: the scope also reaches the record's own writes and reload.
    all_queries: bool,
}

impl<M, S, L: Clone> Clone for Scoped<M, S, L> {
    fn clone(&self) -> Self {
        Self {
            scope: self.scope.clone(),
            all_queries: self.all_queries,
        }
    }
}

impl<M, S, L> Query<M, S, L> {
    /// Make this relation the scope you read the model through (Rails `relation.scoping`).
    #[must_use]
    pub const fn scoping(self) -> Scoped<M, S, L> {
        Scoped {
            scope: self,
            all_queries: false,
        }
    }

    /// [`scoping`](Self::scoping) that also applies to the record's own `UPDATE`, `DELETE` and reload, and to the
    /// association reads made through [`Scoped::apply`] (Rails `relation.scoping(all_queries: true)`).
    #[must_use]
    pub const fn scoping_all_queries(self) -> Scoped<M, S, L> {
        Scoped {
            scope: self,
            all_queries: true,
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L: Clone> Scoped<M, S, L> {
    /// The relation inside the block (Rails `Model.all`): start any finder from it.
    #[must_use]
    pub fn all(&self) -> Query<M, S, L> {
        self.scope.clone()
    }

    /// The model without any scope (Rails `Model.unscoped`): what a finder sees inside
    /// `Model.unscoped { .. }`.
    #[must_use]
    pub fn unscoped(&self) -> Query<M> {
        M::unscoped()
    }

    /// A nested `inner.scoping`: `inner` merged over this scope, so conditions add up and a
    /// `limit`, `offset` or `create_with` value of `inner` wins (Rails `merge_options`,
    /// `merge_inner_scope_has_priority`).
    #[must_use]
    pub fn scoping<S2, L2>(&self, inner: Query<M, S2, L2>) -> Scoped<M, S, L::Out>
    where
        L: LoadJoin<L2>,
    {
        Scoped {
            scope: self.scope.clone().merge(inner),
            all_queries: self.all_queries,
        }
    }

    /// A nested `inner.scoping(all_queries: ..)`. Inside a scope that applies to all queries the nested one must too.
    ///
    /// # Errors
    /// `Error::Configuration` ("Scoping is set to apply to all queries and cannot be unset in a nested block.", Rails'
    /// `ArgumentError`) when this scope applies to all queries and `all_queries` is false.
    pub fn scoping_with<S2, L2>(
        &self,
        inner: Query<M, S2, L2>,
        all_queries: bool,
    ) -> crate::error::Result<Scoped<M, S, L::Out>>
    where
        L: LoadJoin<L2>,
    {
        if self.all_queries && !all_queries {
            return Err(crate::error::Error::Configuration(
                "Scoping is set to apply to all queries and cannot be unset in a nested block."
                    .to_owned(),
            ));
        }
        let mut nested = self.scoping(inner);
        nested.all_queries = self.all_queries || all_queries;
        Ok(nested)
    }

    /// The condition of this scope when it applies to all queries, for the record's own writes.
    #[doc(hidden)]
    #[must_use]
    pub fn all_queries_condition(&self) -> Option<crate::ast::Node> {
        if !self.all_queries {
            return None;
        }
        crate::write::scope_condition(crate::facts::facts::<M>(), self.scope.clone().into_ast())
    }

    /// Rails `record.reload` inside the block: the scope is part of the read only when it applies to all queries.
    ///
    /// # Errors
    /// `Error::NotFound` when no row matches the key and the scope.
    pub async fn reload<E: crate::exec::Executor>(
        &self,
        record: &M,
        db: &E,
    ) -> crate::error::Result<M>
    where
        M: crate::model::Keyed,
        L: Sync,
    {
        if !self.all_queries {
            return crate::model::Record::__in_reload(record, db).await;
        }
        let mut ast = self.scope.clone().into_ast();
        ast.and_filter(crate::model::row_filter::<M>(record));
        ast.limit = Some(1);
        crate::exec::Executor::__dirty_cache(db);
        crate::query::fetch_models::<M, E>(ast, db)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| crate::model::record_gone(record))
    }

    /// Rails `record.delete` inside the block: one `DELETE`, with the scope in it when it applies to all queries.
    ///
    /// # Errors
    /// `Error::NotFound` when no row matches.
    pub async fn delete<E: crate::exec::Executor>(
        &self,
        record: &M,
        db: &E,
    ) -> crate::error::Result<()>
    where
        M: crate::model::Keyed,
        L: Sync,
    {
        crate::write::delete_scoped::<M, E>(record, self.all_queries_condition(), db).await
    }

    /// An association read made inside the block: the scope is merged into it only when it applies to all queries.
    #[must_use]
    pub fn apply<S2, L2>(&self, query: Query<M, S2, L2>) -> Query<M, S2, L2>
    where
        L2: LoadJoin<L, Out = L2> + Clone,
        S: Clone,
    {
        if self.all_queries {
            query.merge(self.scope.clone())
        } else {
            query
        }
    }
}

/// The query type of a `#[scopes]` block, over another scope type: where the macro looks a scope's
/// name up among the methods of [`Query`].
#[doc(hidden)]
pub trait ScopedQuery {
    /// The same query, where no scope trait is implemented.
    type Elsewhere;
}

/// The scope type of [`ScopedQuery::Elsewhere`].
#[doc(hidden)]
pub struct Elsewhere<S>(std::marker::PhantomData<fn() -> S>);

impl<M, S, L> ScopedQuery for Query<M, S, L> {
    type Elsewhere = Query<M, Elsewhere<S>, L>;
}
