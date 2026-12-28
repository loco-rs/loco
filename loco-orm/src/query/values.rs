//! Rails `relation.values` and the single readers beside it: what a query holds, as a snapshot.

use crate::ast::{Clause, SelectAst};
use crate::model::Model;

use super::Query;

/// A snapshot of what a [`Query`] holds (Rails `relation.values`): changing it does not touch the query. A single value is `None`
/// until the query says it (Rails `nil`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryValues {
    /// Tables of the inner joins (`joins_values`).
    pub joins: Vec<&'static str>,
    /// Tables of the left joins (`left_outer_joins_values`).
    pub left_outer_joins: Vec<&'static str>,
    /// `references_values`.
    pub references: Vec<String>,
    /// `extending_values`.
    pub extending: Vec<&'static str>,
    /// `annotate_values`.
    pub annotate: Vec<&'static str>,
    /// `optimizer_hints_values`.
    pub optimizer_hints: Vec<&'static str>,
    /// `unscope_values`.
    pub unscope: Vec<Clause>,
    /// `limit_value`.
    pub limit: Option<u64>,
    /// `offset_value`.
    pub offset: Option<u64>,
    /// `readonly_value`.
    pub readonly: Option<bool>,
    /// `distinct_value`: `Some(true)` after `distinct`.
    pub distinct: Option<bool>,
    /// `lock_value`: whether a lock was asked for.
    pub lock: Option<bool>,
    /// `reordering_value`: `Some(true)` after `reorder`.
    pub reordering: Option<bool>,
    /// `skip_query_cache_value`.
    pub skip_query_cache: Option<bool>,
    /// `strict_loading_value`: `Some(true)` after `Query::strict_loading`.
    pub strict_loading: Option<bool>,
    /// `reverse_order_value`: `Some(true)` once the query was reversed on its implicit order.
    pub reverse_order: Option<bool>,
    /// `with_values`: the names of the common table expressions.
    pub with: Vec<&'static str>,
    /// `none`: the query matches nothing.
    pub none: bool,
    /// `table`: the name a `from_table` reads.
    #[doc(hidden)]
    pub table: Option<&'static str>,
}

fn values_of(ast: &SelectAst) -> QueryValues {
    QueryValues {
        joins: ast
            .joins
            .iter()
            .filter(|j| !j.left)
            .map(|j| j.table)
            .collect(),
        left_outer_joins: ast
            .joins
            .iter()
            .filter(|j| j.left)
            .map(|j| j.table)
            .collect(),
        references: ast.references.clone(),
        extending: ast.extending.clone(),
        annotate: ast.annotations.clone(),
        optimizer_hints: ast.optimizer_hints.clone(),
        unscope: ast.unscoped.clone(),
        limit: ast.limit,
        offset: ast.offset,
        readonly: ast.readonly,
        distinct: ast.distinct.then_some(true),
        lock: ast.lock.as_ref().map(|_| true),
        reordering: ast.reordering.then_some(true),
        skip_query_cache: ast.skip_cache.then_some(true),
        strict_loading: None,
        reverse_order: ast.reverse_fallback.as_ref().map(|_| true),
        with: ast.ctes.iter().map(|c| c.name).collect(),
        none: ast.none,
        table: ast.from_table,
    }
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Rails `relation.values`: a snapshot of what the query holds.
    #[must_use]
    pub fn values(&self) -> QueryValues
    where
        L: crate::load::LoadSet<M>,
    {
        QueryValues {
            strict_loading: L::STRICT.then_some(true),
            ..values_of(&self.ast)
        }
    }

    /// Rails `create_with_value`: the column values a new row of this query starts with, by column name.
    #[must_use]
    pub fn create_with_values(&self) -> Vec<(&'static str, crate::types::Bind)> {
        self.create_with.clone()
    }

    /// Rails `empty_scope?`: the query says nothing, as `unscoped()`. A default scope says
    /// something, and so does a load.
    #[must_use]
    pub fn is_empty_scope(&self) -> bool
    where
        L: crate::load::LoadSet<M>,
    {
        L::SIZE == 0 && self.create_with.is_empty() && self.ast == Query::<M>::raw().into_ast()
    }

    /// A scope that may answer nothing (Rails `scope :x, -> { .. }` whose body returns `nil`): `None` keeps the query as it is
    /// (Rails `body.call(*args) || all`).
    #[must_use]
    pub fn scope_opt(mut self, scope: impl FnOnce(Self) -> Option<Self>) -> Self
    where
        Self: Clone,
    {
        self.ast.refined();
        scope(self.clone()).unwrap_or(self)
    }
}
