//! Relation merging: `merge`, `rewhere`, `only`, and the structural `and` / `or` of two
//! queries, with Rails' `WhereClause` semantics.

use std::marker::PhantomData;

use super::{Clause, Grouped, Query, ReadonlyQuery, Select};
use crate::ast::{JoinAst, Node, OrderAst, SelectAst};
use crate::expr::IntoCond;
use crate::model::Model;
use crate::scope::Within;

/// Loads of two queries, one after the other: `()` ++ `R` is `R`, `(H, T)` ++ `R` is `(H, T ++ R)`.
#[doc(hidden)]
pub trait LoadJoin<R> {
    /// The loads of both.
    type Out;
    #[doc(hidden)]
    fn join(self, other: R) -> Self::Out;
}

impl<R> LoadJoin<R> for () {
    type Out = R;
    fn join(self, other: R) -> R {
        other
    }
}

impl<H, T: LoadJoin<R>, R> LoadJoin<R> for (H, T) {
    type Out = (H, T::Out);
    fn join(self, other: R) -> Self::Out {
        (self.0, self.1.join(other))
    }
}

/// What [`Query::merge`] takes: a [`Query`] or a [`ReadonlyQuery`] over the same model.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be merged into this query",
    label = "expected a query over the same model",
    note = "`merge` takes a `Query` or a `ReadonlyQuery`; `merge_joined` takes a query over a joined model"
)]
pub trait MergedInto<M, S, L> {
    /// The merged query: readonly when the merged one is.
    type Out;
    #[doc(hidden)]
    type Loads;
    #[doc(hidden)]
    fn merged_into(self, query: Query<M, S, L>) -> Self::Out;
    #[doc(hidden)]
    fn merged_rows(self, query: Query<M, S, L>) -> Query<M, S, Self::Loads>;
}

impl<M: Model, S, L: LoadJoin<L2>, S2, L2> MergedInto<M, S, L> for Query<M, S2, L2> {
    type Out = Query<M, S, L::Out>;
    type Loads = L::Out;
    fn merged_into(self, query: Query<M, S, L>) -> Self::Out {
        query.merge_query(self)
    }
    fn merged_rows(self, query: Query<M, S, L>) -> Query<M, S, L::Out> {
        query.merge_query(self)
    }
}

impl<M: Model, S, L: LoadJoin<L2>, S2, L2> MergedInto<M, S, L> for ReadonlyQuery<M, S2, L2> {
    type Out = ReadonlyQuery<M, S, L::Out>;
    type Loads = L::Out;
    fn merged_into(self, query: Query<M, S, L>) -> Self::Out {
        self.merged_rows(query).readonly()
    }
    fn merged_rows(self, query: Query<M, S, L>) -> Query<M, S, L::Out> {
        query.merge_query(self.into_query())
    }
}

/// `left` without the terms whose subject `other` also tests, then `other`'s terms not yet
/// there (Rails `WhereClause#merge`: `predicates | other.predicates`).
pub fn merge_terms(left: Option<Node>, other: Option<Node>) -> Option<Node> {
    let Some(other) = other else { return left };
    let other = other.terms();
    let subjects: Vec<Node> = other.iter().filter_map(Node::subject).collect();
    let mut terms: Vec<Node> = left
        .map(Node::terms)
        .unwrap_or_default()
        .into_iter()
        .filter(|term| term.subject().is_none_or(|s| !subjects.contains(&s)))
        .collect();
    for term in other {
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    Node::from_terms(terms)
}

/// Rails `WhereClause#or`: the terms both sides share stay, the rest are `OR`ed.
/// Rails `or`: `none.or(x)` is `x` (`NullRelation#or` answers `other.spawn`), but `x.or(none)` is a real
/// `(x OR 1=0)` that still runs; the result is `none` only when both sides are.
fn or_into(ast: &mut SelectAst, other: &SelectAst) {
    if ast.none && !other.none {
        ast.filter.clone_from(&other.filter);
        ast.having.clone_from(&other.having);
        ast.none = false;
        return;
    }
    ast.filter = or_terms(ast.filter.take(), other.filter.clone());
    ast.having = or_terms(ast.having.take(), other.having.clone());
}

fn or_terms(left: Option<Node>, right: Option<Node>) -> Option<Node> {
    let (left, right) = (
        left.map(Node::terms).unwrap_or_default(),
        right.map(Node::terms).unwrap_or_default(),
    );
    let only_right: Vec<Node> = right
        .iter()
        .filter(|t| !left.contains(t))
        .cloned()
        .collect();
    let (mut common, only_left): (Vec<Node>, Vec<Node>) =
        left.into_iter().partition(|t| right.contains(t));
    if !only_left.is_empty() && !only_right.is_empty() {
        let join = |terms: Vec<Node>| Node::from_terms(terms);
        if let (Some(a), Some(b)) = (join(only_left), join(only_right)) {
            common.push(a.or_flat(b));
        }
    }
    Node::from_terms(common)
}

/// Rails `WhereClause#|`: the terms of both, each once.
fn union_terms(left: Option<Node>, right: Option<Node>) -> Option<Node> {
    let mut terms = left.map(Node::terms).unwrap_or_default();
    push_new(&mut terms, right.map(Node::terms).unwrap_or_default());
    Node::from_terms(terms)
}

fn push_new<T: PartialEq>(into: &mut Vec<T>, from: Vec<T>) {
    for item in from {
        if !into.contains(&item) {
            into.push(item);
        }
    }
}

/// Every table a node names (a column's table or alias), in order.
fn tables_of(node: &Node, out: &mut Vec<&'static str>) {
    match node {
        Node::Column { table, .. } => out.push(table),
        Node::Binary(a, _, b)
        | Node::Distinct {
            left: a, right: b, ..
        } => {
            tables_of(a, out);
            tables_of(b, out);
        }
        Node::Logic(long) => long.items.iter().for_each(|n| tables_of(n, out)),
        Node::Not(a)
        | Node::BitNot(a)
        | Node::Prefix(_, a)
        | Node::IsNull(a)
        | Node::IsNotNull(a)
        | Node::Cast(a, _)
        | Node::Collate(a, _) => {
            tables_of(a, out);
        }
        Node::In { expr, list, .. } => {
            tables_of(expr, out);
            for item in list {
                tables_of(item, out);
            }
        }
        Node::Func(_, args) | Node::Row(args) => {
            for item in args {
                tables_of(item, out);
            }
        }
        _ => {}
    }
}

/// The other table an `ON` condition names: the one the joined table is joined to.
fn joined_to(on: &Node, joined: &'static str) -> Option<&'static str> {
    let mut tables = Vec::new();
    tables_of(on, &mut tables);
    tables.into_iter().find(|t| *t != joined)
}

/// Join the merged query's joins (Rails `Merger#merge_joins`). A join to a table this query
/// already reads is read under the alias `<table>_<source table>` (Rails'
/// `authors_categorizations`); a condition the merged query brings on that table cannot be
/// moved to the alias, so the merge is refused when it has one.
fn merge_joins(ast: &mut SelectAst, joins: Vec<JoinAst>, filter_tables: &[&'static str]) {
    for mut join in joins {
        if ast.joins.contains(&join) {
            continue;
        }
        let name = join.alias.unwrap_or(join.table);
        let taken = |ast: &SelectAst, name: &str| {
            name == ast.table || ast.joins.iter().any(|j| j.alias.unwrap_or(j.table) == name)
        };
        if taken(ast, name) {
            let source = joined_to(&join.on, name).unwrap_or("join");
            let mut alias = crate::load::intern(format!("{}_{source}", join.table));
            let mut n = 1;
            while taken(ast, alias) {
                alias = crate::load::intern(format!("{}_{source}_{n}", join.table));
                n += 1;
            }
            match join.on.retable(name, alias) {
                Some(on) if join.alias.is_none() && !filter_tables.contains(&name) => {
                    join.on = on;
                    join.alias = Some(alias);
                }
                _ => {
                    ast.pending = Some("a merged join to a table this query already reads needs an alias the merge cannot build");
                    continue;
                }
            }
        }
        ast.joins.push(join);
    }
}

/// Merge `other` into `ast` (Rails `Relation::Merger#merge`).
fn merge_ast(ast: &mut SelectAst, other: SelectAst) {
    ast.joins_collection |= other.joins_collection;
    ast.separate.extend(&other.separate);
    let other_repeats = other.repeated().is_some();
    // Rails `relation.none! if other.null_relation?`.
    ast.none |= other.none;
    // Rails `relation.extending!(*other.extensions)`: a union, in order.
    for name in other.extending {
        if !ast.extending.contains(&name) {
            ast.extending.push(name);
        }
    }
    // Rails `unscope_values`: what the merged relation took off is taken off here first.
    for clause in &other.unscoped {
        crate::query::Unscope::apply(*clause, ast);
    }
    let mut other_filter_tables = Vec::new();
    for node in other.filter.iter().chain(other.having.iter()) {
        tables_of(node, &mut other_filter_tables);
    }
    ast.filter = merge_terms(ast.filter.take(), other.filter);
    ast.having = merge_terms(ast.having.take(), other.having);
    let theirs = other.eager_parent.map(|parent| (parent, other_repeats));
    let before = ast.join_count();
    merge_joins(ast, other.joins, &other_filter_tables);
    if let Some((parent, repeats)) = theirs {
        ast.eager_merged(parent, ast.join_count() - before, repeats);
    }
    push_new(&mut ast.group_by, other.group_by);
    if other.reordering {
        ast.order = other.order;
        ast.reordering = true;
    } else {
        push_new::<OrderAst>(&mut ast.order, other.order);
    }
    if other.limit.is_some() {
        ast.limit = other.limit;
    }
    if other.offset.is_some() {
        ast.offset = other.offset;
    }
    // Rails `readonly!(other.readonly_value) unless other.readonly_value.nil?`.
    if other.readonly.is_some() {
        ast.readonly = other.readonly;
    }
    ast.distinct |= other.distinct;
    ast.skip_cache |= other.skip_cache;
    if ast.lock.is_none() {
        ast.lock = other.lock;
    }
    for note in other.annotations {
        ast.annotate(note);
    }
    for hint in other.optimizer_hints {
        ast.optimizer_hint(hint);
    }
    for cte in other.ctes {
        // Rails `merge` keeps both `includes` values and leaves a repeated name to the database; the
        // same definition twice is one.
        if !ast.ctes.contains(&cte) {
            ast.ctes.push(cte);
        }
    }
    if ast.invalid.is_none() {
        ast.invalid = other.invalid;
    }
}

/// [`merge_ast`] of a query over the same model.
fn merge_same_model(ast: &mut SelectAst, mut other: SelectAst) {
    // Rails `Merger#merge_single_values`: the merged relation's `from` is taken when this
    // one has none. (`merge_joined` is another class: its `from` is never taken.)
    let from = other.from.take();
    let from_table = other.from_table.take();
    let from_raw = other.from_raw.take();
    merge_ast(ast, other);
    if ast.from.is_none() {
        ast.from = from;
    }
    if ast.from_table.is_none() {
        ast.from_table = from_table;
    }
    if ast.from_raw.is_none() {
        ast.from_raw = from_raw;
    }
}

/// What [`Grouped::merge`] takes: a [`Query`] over the same model, or a [`Grouped`] with the same
/// type of key.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be merged into this grouped query",
    label = "expected a query over the same model, plain or grouped by the same key"
)]
pub trait MergedIntoGroup<M, K> {
    #[doc(hidden)]
    fn merged_ast(self) -> SelectAst;
}

impl<M, K, S2, L2> MergedIntoGroup<M, K> for Query<M, S2, L2> {
    fn merged_ast(self) -> SelectAst {
        self.ast
    }
}

impl<M, K, S2> MergedIntoGroup<M, K> for Grouped<S2, M, K> {
    fn merged_ast(self) -> SelectAst {
        self.ast
    }
}

impl<S, M, K> Grouped<S, M, K> {
    /// Combine another query over the same model into this one (Rails `group(..).merge(other)`), by
    /// the rules of [`Query::merge`]. The grouping is this query's: merging a query grouped by the
    /// same key keeps the key once (Rails repeats it, to the same result), and merging one
    /// grouped by another key is an error when the query runs, since each result is under one key
    /// of the type `K`. Group by a tuple for both.
    #[must_use]
    pub fn merge<O: MergedIntoGroup<M, K>>(mut self, other: O) -> Self {
        let grouped = self.ast.group_by.clone();
        merge_same_model(&mut self.ast, other.merged_ast());
        if self.ast.group_by != grouped {
            self.ast.invalid = Some(
                "`merge` would change the key of a grouped query: group by a tuple of both keys"
                    .to_owned(),
            );
        }
        self
    }
}

/// Whether two lists hold the same values in the same order, a repeated value counted at its first place.
fn same_once<T: PartialEq>(left: &[T], right: &[T]) -> bool {
    let once = |list: &[T]| -> Vec<usize> {
        (0..list.len())
            .filter(|i| !list[..*i].contains(&list[*i]))
            .collect()
    };
    if left == right {
        return true;
    }
    let (a, b) = (once(left), once(right));
    a.len() == b.len() && a.iter().zip(&b).all(|(i, j)| left[*i] == right[*j])
}

/// The names of the clauses in which two queries differ, Rails
/// `structurally_incompatible_values_for`. A clause the left side sets and the right leaves
/// empty is not a difference.
fn incompatible(left: &SelectAst, right: &SelectAst) -> Vec<&'static str> {
    let mut names = Vec::new();
    let mut check = |name: &'static str, same: bool, relaxed: bool| {
        if !same && !relaxed {
            names.push(name);
        }
    };
    // Rails compares the values of a clause once each (`uniq`): one given twice is no difference.
    check(
        "joins",
        same_once(&left.joins, &right.joins),
        !left.joins.is_empty() && right.joins.is_empty(),
    );
    check(
        "order",
        same_once(&left.order, &right.order),
        !left.order.is_empty() && right.order.is_empty(),
    );
    check(
        "group",
        same_once(&left.group_by, &right.group_by),
        !left.group_by.is_empty() && right.group_by.is_empty(),
    );
    check("limit", left.limit == right.limit, false);
    check("offset", left.offset == right.offset, false);
    check("distinct", left.distinct == right.distinct, false);
    check("lock", left.lock == right.lock, false);
    names
}

fn combine_ast(
    base: &mut SelectAst,
    other: &SelectAst,
    word: &'static str,
    apply: impl FnOnce(&mut SelectAst, &SelectAst),
) {
    let bad = incompatible(base, other);
    if bad.is_empty() {
        apply(base, other);
    } else {
        let list = bad
            .iter()
            .map(|n| format!(":{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        base.invalid = Some(format!(
            "Relation passed to #{word} must be structurally compatible. Incompatible values: [{list}]"
        ));
    }
}

fn combine_checked<M, S, L>(
    mut base: Query<M, S, L>,
    other: &SelectAst,
    word: &'static str,
    apply: impl FnOnce(&mut SelectAst, &SelectAst),
) -> Query<M, S, L> {
    base.ast.refined();
    combine_ast(&mut base.ast, other, word, apply);
    base
}

impl<S, K> super::Grouped<S, S, K> {
    /// `self` or `other`: Rails `or` over grouped relations (`groups.having(a).or(groups.having(b))`).
    /// Same rules as [`Query::or`]: the groups must be alike; only `WHERE` and `HAVING` differ.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn or(mut self, other: Self) -> Self {
        combine_ast(&mut self.ast, &other.ast, "or", |ast, other| {
            or_into(ast, other);
        });
        self
    }
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Merge a scope given as a closure (Rails `relation.merge(-> { select(:foo) })`, which
    /// runs the proc on the relation): `query.merge_with(|q| q.select(Post::title))`.
    pub fn merge_with<R>(mut self, scope: impl FnOnce(Self) -> R) -> R {
        self.ast.refined();
        scope(self)
    }

    /// Combine another query over the same model into this one (Rails `merge`). Conditions
    /// are `AND`ed, except that a condition of `other` replaces the earlier conditions on the
    /// same column (`where(id: 1).merge(where(id: 2))` reads `id = 2`, `rewhere` style).
    /// Orders add up (a `reorder` in `other` replaces), `limit`/`offset` of `other` win,
    /// joins, groups, `distinct`, row locks and loaded relations add up. `other`'s own select
    /// list is not merged: a `Query` always reads its model's columns.
    ///
    /// The scope stays that of `self`: tables `other` joins are joined in the statement but
    /// not named in the type.
    ///
    /// Merging a [`ReadonlyQuery`] gives a `ReadonlyQuery` (Rails takes the merged relation's `readonly`).
    pub fn merge<O: MergedInto<M, S, L>>(self, other: O) -> O::Out {
        other.merged_into(self)
    }

    fn merge_query<S2, L2>(mut self, other: Query<M, S2, L2>) -> Query<M, S, L::Out>
    where
        L: LoadJoin<L2>,
    {
        self.ast.refined();
        merge_same_model(&mut self.ast, other.ast);
        // Rails: the merged relation's `create_with` values win over the receiver's.
        let mut create_with = self.create_with;
        create_with.extend(other.create_with);
        Query {
            ast: self.ast,
            loads: self.loads.join(other.loads),
            create_with,
            _marker: PhantomData,
        }
    }

    /// Merge a query over another model whose table this query already has in scope (a
    /// join): `Comment::query().joins(Comment::post).merge_joined(Post::filter(..))`. The
    /// other query's conditions, order and joins are added; its loaded relations are not.
    pub fn merge_joined<N, S2, L2, I>(mut self, other: Query<N, S2, L2>) -> Self
    where
        N: Model + Within<S, I>,
    {
        self.ast.refined();
        merge_ast(&mut self.ast, other.ast);
        self
    }

    /// [`merge_joined`](Self::merge_joined) that keeps the other query's loads, nested under
    /// the relation that joins it: `Comment::query().joins(Comment::post)
    /// .merge_joined_loading(Comment::post, Post::query().includes(Post::readers))` loads
    /// `comment.post.readers` (Rails: `Comment.joins(:post).merge(Post.preload(:readers))`).
    pub fn merge_joined_loading<R, S2, L2, I>(
        mut self,
        _relation: R,
        other: Query<R::Target, S2, L2>,
    ) -> Query<M, S, (crate::load::Include<R, L2>, L)>
    where
        R: crate::load::Relation<Source = M>,
        R::Target: Model + Within<S, I>,
        L2: crate::load::LoadSet<R::Target>,
    {
        self.ast.refined();
        let loads = other.loads;
        merge_ast(&mut self.ast, other.ast);
        Query {
            ast: self.ast,
            loads: (
                crate::load::Include::<R, ()>::new().with_loads(loads),
                self.loads,
            ),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Merge only the emptiness of a query over any model: when `other` matches nothing
    /// (`none`), so does this one (Rails: `relation.none! if other.null_relation?`).
    #[must_use]
    pub fn merge_none<N, S2, L2>(mut self, other: &Query<N, S2, L2>) -> Self {
        self.ast.refined();
        if other.ast.none || other.ast.filter.as_ref().is_some_and(Node::matches_nothing) {
            self = self.none();
        }
        self
    }

    /// Replace the conditions on the columns this condition tests, then add it: `where`
    /// after `unscope(where: column)` (Rails `rewhere`). `None` takes every condition off, as Rails' `rewhere(nil)`.
    pub fn rewhere<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        self.ast.refined();
        if condition.is_absent() {
            return self.unscope(Clause::Where);
        }
        self.rewhere_node(condition.into_cond_node())
    }

    /// [`rewhere`](Self::rewhere) with the condition already a node.
    pub(crate) fn rewhere_node(mut self, node: Node) -> Self {
        self.ast.filter = merge_terms(self.ast.filter.take(), Some(node));
        self
    }

    /// Every condition of the query negated as one: `NOT (a AND b)` (Rails `invert_where`).
    /// A query with no condition is Rails' `WHERE NOT ()`, which every database refuses
    /// (`StatementInvalid`): reading it is an error here, not the whole table.
    #[must_use]
    pub fn invert_where(mut self) -> Self {
        self.ast.refined();
        match self.ast.filter.take() {
            Some(filter) => self.ast.filter = Some(filter.negate()),
            // A `none` relation stays `none` (Rails `NullRelation`).
            None if self.ast.is_empty_set() => {}
            None => {
                self.ast.pending =
                    Some("`invert_where` of a query with no condition is `WHERE NOT ()`");
            }
        }
        self
    }

    /// Keep only the given clauses, drop the others (Rails `only`):
    /// `query.only([Clause::Where, Clause::Order])`.
    pub fn only<const N: usize>(mut self, keep: [Clause; N]) -> Self {
        use crate::query::Unscope;

        self.ast.refined();
        for clause in [
            Clause::Where,
            Clause::Order,
            Clause::Limit,
            Clause::Offset,
            Clause::Distinct,
            Clause::Lock,
            Clause::Group,
            Clause::Having,
            Clause::Annotate,
            Clause::With,
            Clause::OptimizerHints,
            Clause::From,
            Clause::Select,
        ] {
            if !keep.contains(&clause) {
                clause.apply(&mut self.ast);
            }
        }
        self
    }

    /// Whether `or` and `and` take `other` (Rails `structurally_compatible?`): the two differ only in their conditions.
    #[must_use]
    pub fn structurally_compatible<S2, L2>(&self, other: &Query<M, S2, L2>) -> bool {
        incompatible(&self.ast, &other.ast).is_empty()
    }

    /// `self` and `other` both: Rails `and`. The queries must differ only in their conditions;
    /// otherwise the query reports `Error::Configuration` when it runs.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn and<S2, L2>(self, other: Query<M, S2, L2>) -> Self {
        combine_checked(self, &other.ast, "and", |ast, other| {
            ast.filter = union_terms(ast.filter.take(), other.filter.clone());
            ast.having = union_terms(ast.having.take(), other.having.clone());
            ast.none |= other.none;
        })
    }

    /// `self` or `other`: Rails `or`. Terms both share stay `AND`ed outside the `OR`. The queries
    /// must differ only in their conditions; otherwise the query reports `Error::Configuration`
    /// when it runs.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn or<S2, L2>(self, other: Query<M, S2, L2>) -> Self {
        combine_checked(self, &other.ast, "or", |ast, other| {
            or_into(ast, other);
        })
    }
}

impl<S, T: 'static> Select<S, T> {
    /// Merge another projection into this one (Rails `posts.merge(comments.select(:body))`):
    /// `other`'s conditions, joins and order are merged as [`Query::merge`] does, and its
    /// select list is appended to this one. A row is the pair of both projections' rows.
    #[must_use]
    pub fn merge_select<S2, T2: 'static>(mut self, other: Select<S2, T2>) -> Select<S, (T, T2)> {
        let mut other_ast = other.ast;
        let columns = std::mem::take(&mut other_ast.columns);
        merge_ast(&mut self.ast, other_ast);
        self.ast.columns.extend(columns);
        let (left, right) = (self.decode, other.decode);
        Select {
            ast: self.ast,
            decode: std::sync::Arc::new(move |row, index| {
                Ok((left(row, index)?, right(row, index)?))
            }),
            _marker: PhantomData,
        }
    }
}
