//! `relation.scoping { .. }` as a value (unit Z1, D131).
//!
//! Rails' block makes `relation` the *current scope* of its model: every `Model.all`,
//! `Model.first`, `Model.create` called inside, however deep in the call stack, starts from it.
//! That is an ambient, thread-local state, which loco-orm does not have (D61: no ambient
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
}

impl<M, S, L: Clone> Clone for Scoped<M, S, L> {
    fn clone(&self) -> Self {
        Self {
            scope: self.scope.clone(),
        }
    }
}

impl<M, S, L> Query<M, S, L> {
    /// Make this relation the scope you read the model through (Rails `relation.scoping`).
    #[must_use]
    pub const fn scoping(self) -> Scoped<M, S, L> {
        Scoped { scope: self }
    }
}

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
        Query::<M>::new()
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
        }
    }
}
