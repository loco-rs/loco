//! Table aliases: a second name for a model's table, so one query can read
//! the table twice (a self-join). The alias is a type, declared once with
//! [`alias!`](crate::alias); it takes its place in the query's scope like a model,
//! and its columns are the model's columns read through it.

use crate::ast::{JoinAst, Node};
use crate::expr::{Cond, Expr};
use crate::load::Relation;
use crate::model::{Column, Model};
use crate::scope::{Opt, Scope, Within};

use super::{compose::Correlated, plain_join, Query};

/// A correlated subquery over the table of alias `A`, read under the alias's name, that may
/// also read the enclosing query's table `O`. This is the form for a subquery over the
/// *same* table as the outer query: inner columns are written `A::col(Post::author_id)`, outer
/// ones `Post::id`, so the two never share a name.
#[must_use]
pub fn correlate_alias<A: TableAlias, O: Model>() -> Correlated<O, (A, O)> {
    let mut ast = crate::ast::SelectAst::new(
        A::NAME,
        super::model_columns(crate::facts::facts::<A::Model>()),
    );
    ast.model = Some(<A::Model as Model>::NAME);
    ast.from_table = Some(<A::Model as Model>::TABLE);
    if let Some(column) = <A::Model as Model>::SOFT_DELETE {
        ast.and_filter(Node::IsNull(Box::new(Node::column(A::NAME, column))));
    }
    Correlated::from_ast(ast)
}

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

        // An alias never shares a scope key with another table, so a condition over it and one
        // over another table combine into a two-table scope.
        impl $crate::scope::ScopeKey for $name {
            type Key = $crate::scope::Never;
        }

        impl $crate::query::TableAlias for $name {
            type Model = $model;
            const NAME: &'static str = $sql;
        }
    };
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Read the model's table under the alias's name (Rails
    /// `Relation.create(Model, table: Model.arel_table.alias("omg"))`): `FROM "developers" AS
    /// "omg_developers"`, and every column of the statement, whatever the order the calls were
    /// made in, is read through it. The alias must name this model's own table; one with the table's
    /// own name is none (Rails `Table.new(:users, as: "users")`).
    #[must_use]
    pub fn from_alias<A: TableAlias<Model = M>>(mut self) -> Self {
        self.ast.refined();
        self.ast.alias = Some(A::NAME).filter(|name| *name != M::TABLE);
        self
    }

    /// `INNER JOIN <table> AS <alias> ON <condition>`: join the table of the
    /// alias's model under the alias's name. The condition may read the tables
    /// already in scope and the alias.
    pub fn join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<A>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(aliased_on::<A>(condition.node()));
        self.rescope()
    }

    /// `LEFT OUTER JOIN <table> AS <alias> ON <condition>`: as `join_as`, and the
    /// alias's columns are nullable in a projection.
    pub fn left_join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<Opt<A>>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(JoinAst {
            left: true,
            ..aliased_on::<A>(condition.node())
        });
        self.rescope()
    }

    /// `RIGHT OUTER JOIN <table> AS <alias> ON <condition>`: the aliased table keeps its unmatched
    /// rows. The tables already in scope become the optional side, so project only the
    /// alias's columns, or read the earlier tables' columns as nullable.
    pub fn right_join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<A>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(JoinAst {
            right: true,
            ..aliased_on::<A>(condition.node())
        });
        self.rescope()
    }

    /// `FULL OUTER JOIN <table> AS <alias> ON <condition>`: as `join_as`, and the unmatched rows of both
    /// sides are kept, so the alias's columns are nullable in a projection.
    pub fn full_join_as<A, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<Opt<A>>, L>
    where
        A: TableAlias,
        S: Scope,
        T: Within<S::Plus<A>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(JoinAst {
            full: true,
            ..aliased_on::<A>(condition.node())
        });
        self.rescope()
    }

    /// `INNER JOIN <table> AS <alias> ON ..` along a relation: the relation says which
    /// columns meet, the alias names the table it reaches. A manager of each employee:
    /// `Employee::query().join_alias::<Manager, _, _>(Employee::manager)` is
    /// `INNER JOIN "employees" AS "managers" ON "managers"."id" = "employees"."manager_id"`.
    /// The relation must be a single link; a `through` relation joins several tables, which
    /// one alias cannot name.
    pub fn join_alias<A, R, I>(mut self, _relation: R) -> Query<M, S::Plus<A>, L>
    where
        A: TableAlias<Model = R::Target>,
        R: Relation,
        R::Source: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        alias_join::<R>(&mut self.ast, <R::Source as Model>::TABLE, A::NAME, false);
        self.rescope()
    }

    /// `LEFT JOIN` along a relation under an alias; the alias's columns are nullable.
    pub fn left_join_alias<A, R, I>(mut self, _relation: R) -> Query<M, S::Plus<Opt<A>>, L>
    where
        A: TableAlias<Model = R::Target>,
        R: Relation,
        R::Source: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        alias_join::<R>(&mut self.ast, <R::Source as Model>::TABLE, A::NAME, true);
        self.rescope()
    }

    /// As [`join_alias`](Self::join_alias), starting from a table already joined under an
    /// alias: the manager's manager is
    /// `.join_alias::<Manager, _, _>(Employee::manager).join_alias_from::<Manager, Boss, _, _>(Employee::manager)`.
    #[allow(clippy::type_repetition_in_bounds, reason = "`'static` kept apart")]
    pub fn join_alias_from<F, A, R, I>(mut self, _relation: R) -> Query<M, S::Plus<A>, L>
    where
        F: TableAlias<Model = R::Source>,
        A: TableAlias<Model = R::Target>,
        R: Relation,
        F: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        alias_join::<R>(&mut self.ast, F::NAME, A::NAME, false);
        self.rescope()
    }

    /// `eager_load` of a relation whose target is a table the query already reads (a
    /// self-join): the target is joined under the alias `A` and its rows are read from
    /// it. `Comment::query().eager_load_as::<ChildrenComments, _, _>(Comment::children)` is
    /// `.. LEFT OUTER JOIN "comments" AS "children_comments" ON ..`; filter and order the joined rows
    /// with `ChildrenComments::col(Comment::label)`. The relation must be a single link.
    pub fn eager_load_as<A, R, I>(mut self, _relation: R) -> Query<M, S::Plus<Opt<A>>, Eager<R, L>>
    where
        A: TableAlias<Model = R::Target>,
        R: Relation,
        R::Source: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        let before = self.ast.join_count();
        alias_join::<R>(&mut self.ast, <R::Source as Model>::TABLE, A::NAME, true);
        self.ast.eager_joined(
            crate::facts::facts::<R::Source>(),
            before,
            !<R::Card as crate::load::Cardinality>::SINGLE,
        );
        Query {
            ast: self.ast,
            loads: (crate::load::Include::joined_as(A::NAME), self.loads),
            create_with: self.create_with,
            _marker: std::marker::PhantomData,
        }
    }

    /// Name an alias the statement already joined, so its columns can be read.
    /// A table reached by two paths of one `eager_load` tree is read the second time under
    /// Rails' alias (`author_addresses_authors`); the typed column names the first visit only, so
    /// declare the alias with [`alias!`](crate::alias) and bring it into the query's scope after
    /// the `eager_load`s: `.eager_load(Post::author.eager_load(Author::author_address))
    /// .eager_load(Post::authors.eager_load(Author::author_address))
    /// .reads_alias::<AuthorAddressesAuthors>()`, then filter and order with
    /// `AuthorAddressesAuthors::col(AuthorAddress::id)`. An alias the statement does not join
    /// (a misspelt name, a join not yet added) is an error when the query runs.
    pub fn reads_alias<A>(mut self) -> Query<M, S::Plus<Opt<A>>, L>
    where
        A: TableAlias,
        S: Scope,
    {
        self.ast.refined();
        let joined = self
            .ast
            .joins
            .iter()
            .any(|j| j.alias == Some(A::NAME) && j.table == <A::Model as Model>::TABLE);
        if !joined && self.ast.invalid.is_none() {
            self.ast.invalid = Some(format!(
                "`reads_alias`: the statement does not join `{}` as `{}`",
                <A::Model as Model>::TABLE,
                A::NAME
            ));
        }
        self.rescope()
    }

    /// `LEFT JOIN` along a relation, from an aliased table, under an alias.
    #[allow(clippy::type_repetition_in_bounds, reason = "`'static` kept apart")]
    pub fn left_join_alias_from<F, A, R, I>(mut self, _relation: R) -> Query<M, S::Plus<Opt<A>>, L>
    where
        F: TableAlias<Model = R::Source>,
        A: TableAlias<Model = R::Target>,
        R: Relation,
        F: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        alias_join::<R>(&mut self.ast, F::NAME, A::NAME, true);
        self.rescope()
    }
}

/// The inner join of the alias's table under its name, on `on` (plus the model's soft-delete term).
fn aliased_on<A: TableAlias>(on: Node) -> JoinAst {
    JoinAst {
        alias: Some(A::NAME),
        ..plain_join(
            <A::Model as Model>::TABLE,
            crate::query::with_soft_term(crate::facts::facts::<A::Model>(), on, A::NAME),
        )
    }
}

fn alias_join<R: Relation>(
    ast: &mut crate::ast::SelectAst,
    from: &'static str,
    to: &'static str,
    left: bool,
) {
    let hops = R::hops();
    let [hop] = hops.as_slice() else {
        ast.pending = Some("an aliased join along a `through` relation");
        return;
    };
    if let Some(why) = hop.scope.pending {
        ast.pending = Some(why);
        return;
    }
    // The scope's condition names the target table; under the alias it names the alias, and
    // the joins the scope adds follow the link.
    let mut taken: Vec<&'static str> = vec![ast.table];
    taken.extend(ast.joins.iter().map(|j| j.alias.unwrap_or(j.table)));
    let (on, scope_joins) = match crate::load::aliased_link(hop, from, to, &mut taken) {
        Ok(link) => link,
        Err(why) => {
            ast.pending = Some(why);
            return;
        }
    };
    // Joined already under this alias, along the same condition: the first join stands, and an
    // inner join over a left one makes it inner (Rails merges the two, the inner one wins).
    if let Some(join) = ast
        .joins
        .iter_mut()
        .find(|j| j.alias == Some(to) && j.table == hop.to_table && j.on == on)
    {
        join.left &= left;
        return;
    }
    ast.joins.push(JoinAst {
        left,
        alias: Some(to),
        ..plain_join(hop.to_table, on)
    });
    ast.joins.extend(scope_joins);
}

/// An eager-loaded relation prepended to the loads `L` of a query.
type Eager<R, L> = (crate::load::Include<R, ()>, L);
