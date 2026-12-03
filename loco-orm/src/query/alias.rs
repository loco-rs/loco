//! Table aliases (D79): a second name for a model's table, so one query can read
//! the table twice (a self-join). The alias is a type, declared once with
//! [`alias!`](crate::alias); it takes its place in the query's scope like a model,
//! and its columns are the model's columns read through it.

use crate::ast::{JoinAst, Node};
use crate::expr::{Cond, Expr};
use crate::model::{Column, Model};
use crate::scope::{Opt, Scope, Within};

use super::Query;

/// A second name for the table of `Model`. Declared with [`alias!`](crate::alias).
pub trait TableAlias: Sized + 'static {
    /// The model whose table is read.
    type Model: Model;
    /// The name the table goes by in the statement.
    const NAME: &'static str;

    /// A column of the model, read from the aliased table:
    /// `Manager::col(Employee::name)` is `"managers"."name"`.
    #[must_use]
    fn col<C>(column: C) -> Expr<Self, C::Type, C::Null>
    where
        C: Column<Model = Self::Model>,
    {
        let _ = column;
        Expr::from_node(Node::column(Self::NAME, C::NAME))
    }
}

/// Declare a table alias: `alias!(pub Manager = Employee as "managers");` is a type
/// `Manager` that names the table of `Employee` a second time, as `"managers"`.
/// Join it with `join_as` / `left_join_as` and read its columns with
/// `Manager::col(Employee::name)`.
#[macro_export]
macro_rules! alias {
    ($(#[$meta:meta])* $vis:vis $name:ident = $model:ty as $sql:literal) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug)]
        $vis struct $name;

        impl $crate::query::TableAlias for $name {
            type Model = $model;
            const NAME: &'static str = $sql;
        }
    };
}

impl<M: Model, S, L> Query<M, S, L> {
    /// `INNER JOIN <table> AS <alias> ON <condition>`: join the table of the
    /// alias's model under the alias's name. The condition may read the tables
    /// already in scope and the alias.
    pub fn join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<A>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.joins.push(JoinAst {
            left: false,
            table: <A::Model as Model>::TABLE,
            alias: Some(A::NAME),
            on: condition.node(),
        });
        self.rescope()
    }

    /// `LEFT JOIN <table> AS <alias> ON <condition>`: as `join_as`, and the
    /// alias's columns are nullable in a projection.
    pub fn left_join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<Opt<A>>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.joins.push(JoinAst {
            left: true,
            table: <A::Model as Model>::TABLE,
            alias: Some(A::NAME),
            on: condition.node(),
        });
        self.rescope()
    }
}
