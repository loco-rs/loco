//! Query composition: `reverse_order`, row locks, set operations, common
//! table expressions, subqueries and `to_sql`.

use std::marker::PhantomData;

use super::{default_order, model_columns, plain_join, Grouped, Projection, Query, Select};
use crate::ast::{
    BinOp, CteAst, LockAst, LockStrength, LockWait, Node, OrderAst, SelectAst, SetOp,
};
use crate::error::{Error, Result};
use crate::exec::{Dialect, Lockable};
use crate::expr::{Compare, Cond, Expr, IntoCond, IntoExpr};
use crate::load::LoadSet;
use crate::model::{Column, Keyed, Model};
use crate::scope::{Scope, Within};
use crate::types::{Bind, Nullable, SqlType, Value};

/// Render a select to SQL text without running it.
fn sql_of(ast: &SelectAst, dialect: Dialect) -> Result<String> {
    Ok(crate::render::select(ast, dialect)?.sql.into())
}

/// Render a select to SQL text and the values bound to its placeholders.
fn sql_with_binds(ast: &SelectAst, dialect: Dialect) -> Result<(String, Vec<Value>)> {
    let statement = crate::render::select(ast, dialect)?;
    let binds = statement
        .binds
        .iter()
        .map(|b| match b {
            Bind::Unencodable(message) => Err(Error::Configuration(message.clone())),
            Bind::Held(held) => Err(Error::Configuration(held.message().to_owned())),
            other => other
                .to_value()
                .ok_or_else(|| Error::Configuration("a bound value cannot be encoded".to_owned())),
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((statement.sql.into(), binds))
}

/// Reverse every ordering term; `fallback` is the order used when there is none.
fn reverse_terms(ast: &mut SelectAst, fallback: impl FnOnce(&mut SelectAst)) {
    if ast.order.is_empty() {
        fallback(ast);
        if let Some((_, terms)) = ast
            .reverse_fallback
            .clone()
            .filter(|_| ast.order.is_empty())
        {
            ast.order = terms;
        }
        if ast.order.is_empty() {
            ast.irreversible = Some(
                ast.reverse_fallback
                    .as_ref()
                    .map_or("the model", |(m, _)| *m),
            );
            return;
        }
    }
    let terms = std::mem::take(&mut ast.order);
    match reverse_all(terms) {
        Ok(reversed) => ast.order = reversed,
        Err(order) => {
            ast.irreversible_text = Some(order);
            ast.irreversible = Some(
                ast.reverse_fallback
                    .as_ref()
                    .map_or("the model", |(m, _)| *m),
            );
        }
    }
}

/// Every term reversed: a sorted term flips its direction, a bare text term is rewritten like Rails'
/// `reverse_sql_order`. `Err` is the text of the term that cannot be reversed.
pub fn reverse_all(terms: Vec<OrderAst>) -> std::result::Result<Vec<OrderAst>, String> {
    let mut reversed = Vec::with_capacity(terms.len());
    for term in terms {
        match reverse_text(&term) {
            Some(Ok(parts)) => reversed.extend(parts),
            Some(Err(())) => {
                return Err(match &term.expr {
                    Node::Fragment { text, .. } => text.clone(),
                    _ => String::new(),
                });
            }
            None => reversed.push(term.reversed()),
        }
    }
    Ok(reversed)
}

/// Rails `reverse_sql_order` of a text term (`order("a, b DESC")`, `order(Arel.sql(..))`): the text is split at commas
/// and each part has its trailing `ASC` / `DESC` swapped, or `DESC` appended. A text Rails cannot reverse (a function with
/// several arguments, `NULLS FIRST` / `LAST`) is `Err`. `None` for a term that is not bare text.
fn reverse_text(term: &OrderAst) -> Option<Result<Vec<OrderAst>, ()>> {
    let Node::Fragment {
        text,
        binds,
        retryable,
    } = &term.expr
    else {
        return None;
    };
    if !term.bare || !binds.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let nulls_placed = lower.split_whitespace().any(|w| w == "nulls")
        && lower
            .split_whitespace()
            .zip(lower.split_whitespace().skip(1))
            .any(|(a, b)| {
                let word = b.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
                a == "nulls" && (word == "first" || word == "last")
            });
    let several_arguments = text.contains(',')
        && text
            .split(',')
            .any(|part| part.matches('(').count() != part.matches(')').count());
    if nulls_placed || several_arguments {
        return Some(Err(()));
    }
    let parts = text
        .split(',')
        .map(|part| {
            let part = part.trim();
            let swapped = match part.rsplit_once(char::is_whitespace) {
                Some((head, last)) if last.eq_ignore_ascii_case("asc") => {
                    format!("{} DESC", head.trim_end())
                }
                Some((head, last)) if last.eq_ignore_ascii_case("desc") => {
                    format!("{} ASC", head.trim_end())
                }
                _ => format!("{part} DESC"),
            };
            OrderAst {
                expr: Node::Fragment {
                    text: swapped,
                    binds: Vec::new(),
                    retryable: *retryable,
                },
                desc: false,
                nulls: None,
                bare: true,
            }
        })
        .collect();
    Some(Ok(parts))
}

/// Combine two selects with a set operator, keeping left-to-right meaning. SQL
/// evaluates a chain left to right except that PostgreSQL binds `INTERSECT`
/// tighter, so `(a ∪ b) ∩ c` keeps `a ∪ b` as one derived table.
fn combine(mut base: SelectAst, op: SetOp, arm: SelectAst) -> SelectAst {
    let looser = base
        .set_ops
        .iter()
        .any(|(earlier, _)| *earlier != SetOp::Intersect);
    if op == SetOp::Intersect && looser {
        base = base.wrapped("__setw", vec![Node::Star]);
    }
    base.set_ops.push((op, arm));
    base
}

/// `Self` is the row type another select returns, `Want` the one this side needs: the bound
/// is what names both when a set operation, a CTE or a derived table gets the wrong shape.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "the select returns `{Self}`, but `{Want}` is needed here",
    label = "returns `{Self}`, not `{Want}`",
    note = "both sides of a set operation, and a CTE or derived table against its model, must return the same row type"
)]
pub trait SameRows<Want> {}
impl<T> SameRows<T> for T {}

/// `Self` is the model another query ranges over, `Want` the model of this one.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a query over `{Self}` cannot be combined with a query over `{Want}`",
    label = "ranges over `{Self}`, not `{Want}`",
    note = "a set operation takes a query over the same model"
)]
pub trait SameModel<Want> {}
impl<T> SameModel<T> for T {}

impl<M: Model, S, L> Query<M, S, L> {
    /// Reverse every ordering term, NULL placement included. A query with no order
    /// is read in descending implicit-order, then primary-key order; with neither, rendering returns
    /// `Error::IrreversibleOrder` (Rails `IrreversibleOrderError`).
    pub fn reverse_order(mut self) -> Self {
        self.ast.refined();
        self.ast.reverse_fallback = Some((M::NAME, Vec::new()));
        reverse_terms(&mut self.ast, |ast| {
            default_order(crate::facts::facts::<M>(), ast);
        });
        self
    }

    /// The Graphviz text of this query's node tree (Rails `Arel::Visitors::Dot`).
    #[must_use]
    pub fn to_dot(&self) -> String {
        let ast = &self.ast;
        crate::render::dot::text(ast.filter.iter().chain(&ast.having), || {
            crate::render::dot::select(ast)
        })
    }

    /// The Graphviz text of the `DELETE` that `delete_all` would send for this query.
    #[must_use]
    pub fn delete_all_dot(&self) -> String {
        let ast = &self.ast;
        crate::render::dot::text(&ast.filter, || {
            crate::render::dot::delete(&crate::ast::DeleteAst {
                table: ast.table,
                filter: ast.filter.clone(),
            })
        })
    }

    /// The Graphviz text of an `UPDATE` of this query's rows (no assignments yet).
    #[must_use]
    pub fn update_all_dot(&self) -> String {
        let ast = &self.ast;
        crate::render::dot::text(&ast.filter, || {
            crate::render::dot::update(&crate::ast::UpdateAst {
                table: ast.table,
                sets: Vec::new(),
                filter: ast.filter.clone(),
                returning: Vec::new(),
            })
        })
    }

    /// The Graphviz text of an `INSERT` into this query's table (no values yet).
    #[must_use]
    pub fn insert_dot(&self) -> String {
        let ast = &self.ast;
        crate::render::dot::text([], || {
            crate::render::dot::insert(&crate::ast::InsertAst {
                table: ast.table,
                columns: Vec::new(),
                rows: crate::ast::InsertRows::default(),
                conflict: None,
                returning: Vec::new(),
                returning_exprs: Vec::new(),
            })
        })
    }

    /// The SQL this query sends to `all`, for logs and tests. Binds stay
    /// placeholders. A construct the dialect lacks is `Error::Unsupported`.
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>
    where
        L: LoadSet<M>,
    {
        sql_of(&self.sent(), dialect)
    }

    /// [`to_sql`](Self::to_sql) with the values bound to its placeholders, in
    /// order: exactly what `all` sends.
    pub fn to_sql_with_binds(&self, dialect: Dialect) -> Result<(String, Vec<Value>)>
    where
        L: LoadSet<M>,
    {
        sql_with_binds(&self.sent(), dialect)
    }

    /// The statement `all` sends: with an `eager_load` the model's columns and the joined tables', each aliased
    /// `tN_rM` as Rails does (`to_sql` of an eager-loading relation is that statement).
    pub(super) fn sent(&self) -> SelectAst
    where
        L: LoadSet<M>,
    {
        let mut ast = self.ast.clone();
        let mut loads = self.loads.clone();
        super::promote_loads::<M, L>(&mut ast, &mut loads);
        let extra = loads.eager_columns();
        if !extra.is_empty() {
            let mut columns = super::named_columns(crate::facts::facts::<M>());
            columns.extend(extra);
            ast.columns = columns;
            ast.kind = crate::ast::StatementKind::EagerLoad;
        }
        ast
    }

    /// Rails `to_sql`: the SQL with every value written in place as a literal. For logs and
    /// tests; what `all` sends has placeholders.
    ///
    /// # Security
    ///
    /// The text is for display and logging, never for execution: values are quoted by
    /// loco-orm's own rules, which assume `standard_conforming_strings` (no backslash escapes).
    /// Execute `all`, which binds the values.
    ///
    /// A read of every column of the model is written `"table".*`, as Rails does, unless the
    /// model is `#[model(enumerate_columns)]`; any other select list is written out.
    pub fn to_sql_inline(&self, dialect: Dialect) -> Result<String>
    where
        L: LoadSet<M>,
    {
        let mut ast = self.sent();
        let table = crate::render::quote::ident(M::TABLE);
        let star = format!("{table}.{}", crate::render::quote::ident("\u{0}"));
        if !M::ENUMERATE_COLUMNS
            && !M::IGNORED_COLUMNS
            && ast.columns == super::model_columns(crate::facts::facts::<M>())
        {
            ast.columns = vec![Node::column(M::TABLE, "\u{0}")];
        }
        Ok(crate::render::select_inline(&ast, dialect)?.replace(&star, &format!("{table}.*")))
    }

    /// Renders the statement and reports `(bytes of SQL, binds)`; the bench counts the
    /// allocations of exactly this call.
    #[doc(hidden)]
    pub fn render_counts(&self, dialect: Dialect) -> Result<(usize, usize)> {
        let statement = crate::render::select(&self.ast, dialect)?;
        Ok((statement.sql.len(), statement.binds.len()))
    }

    const fn locked(mut self, strength: LockStrength) -> Locked<M, S, L> {
        self.ast.lock = Some(LockAst {
            strength,
            wait: LockWait::Wait,
        });
        Locked { query: self }
    }

    /// The rows locked as `lock` says (`with_lock`).
    pub(crate) const fn lock_as(mut self, lock: LockAst) -> Locked<M, S, L> {
        self.ast.refined();
        self.ast.lock = Some(lock);
        Locked { query: self }
    }

    /// `SELECT … FOR UPDATE`: the rows stay locked until the transaction ends. Only a
    /// primary executor runs it. SQLite has no row locks and renders no clause (as Rails does).
    pub const fn lock(mut self) -> Locked<M, S, L> {
        self.ast.refined();
        self.locked(LockStrength::Update)
    }

    /// `FOR NO KEY UPDATE` (PostgreSQL).
    pub const fn for_no_key_update(mut self) -> Locked<M, S, L> {
        self.ast.refined();
        self.locked(LockStrength::NoKeyUpdate)
    }

    /// `FOR SHARE`: other transactions may read and share-lock, not write.
    pub const fn for_share(mut self) -> Locked<M, S, L> {
        self.ast.refined();
        self.locked(LockStrength::Share)
    }

    /// `FOR KEY SHARE` (PostgreSQL).
    pub const fn for_key_share(mut self) -> Locked<M, S, L> {
        self.ast.refined();
        self.locked(LockStrength::KeyShare)
    }

    fn set_op<N, S2, L2>(mut self, op: SetOp, other: Query<N, S2, L2>) -> Query<M, M, L> {
        self.ast.refined();
        let combined = combine(self.ast, op, other.ast);
        Query {
            ast: combined.wrapped(M::TABLE, model_columns(crate::facts::facts::<M>())),
            loads: self.loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// `UNION` (duplicates removed) with another query over the same model. Each
    /// side keeps its own filter, order and limit; the result is a query over `M`
    /// again, so it can be filtered, ordered and limited as a whole.
    pub fn union<N: SameModel<M>, S2, L2>(self, other: Query<N, S2, L2>) -> Query<M, M, L> {
        self.set_op(SetOp::Union, other)
    }

    /// `UNION ALL`: duplicates kept.
    pub fn union_all<N: SameModel<M>, S2, L2>(self, other: Query<N, S2, L2>) -> Query<M, M, L> {
        self.set_op(SetOp::UnionAll, other)
    }

    /// `INTERSECT`: rows both queries return.
    pub fn intersect<N: SameModel<M>, S2, L2>(self, other: Query<N, S2, L2>) -> Query<M, M, L> {
        self.set_op(SetOp::Intersect, other)
    }

    /// `EXCEPT`: rows of this query that the other does not return.
    pub fn except<N: SameModel<M>, S2, L2>(self, other: Query<N, S2, L2>) -> Query<M, M, L> {
        self.set_op(SetOp::Except, other)
    }

    /// Also define the common tables of `other` here, so this query can join them.
    pub fn with_cte<N, S2, L2>(mut self, other: &Query<N, S2, L2>) -> Self {
        self.ast.refined();
        for cte in &other.ast.ctes {
            if !self.ast.ctes.iter().any(|own| own.name == cte.name) {
                self.ast.ctes.push(cte.clone());
            }
        }
        self
    }

    /// Read the rows from a table of this name instead of the model's (Rails
    /// `Model.from("developers")`): `FROM "name" AS "table"`, so the columns and conditions
    /// still name `table.col`. A model with `ignored_columns` lists its columns.
    #[must_use]
    pub const fn from_table(mut self, name: &'static str) -> Self {
        self.ast.refined();
        self.ast.from_table = Some(name);
        self
    }

    /// Read the rows from this source text, written after `FROM` as it is (Rails
    /// `Edge.from("edges /*! USE INDEX(unique_edge_index) */")`): a table with a hint, say.
    /// The text is a literal of the program, never request data; conditions still name the
    /// model's own table, so the text must read that table.
    #[must_use]
    pub fn from_raw(mut self, source: &'static str) -> Self {
        self.ast.refined();
        self.ast.from_raw = Some(source.to_owned());
        self
    }

    /// The source text [`from_raw`](Self::from_raw) / [`from_text`](Self::from_text) set (Rails `Table.new(Arel.sql(..)).name`).
    #[must_use]
    pub fn source_text(&self) -> Option<&str> {
        self.ast.from_raw.as_deref()
    }

    /// [`from_raw`](Self::from_raw) with text the program built at run time (Rails
    /// `Comment.from("(#{relation.to_sql}) comments_grouped")`): a query's `to_sql`, a table name it computed. Never
    /// request data: the text is written into the statement as it is.
    #[must_use]
    pub fn from_text(mut self, source: impl Into<String>) -> Self {
        self.ast.refined();
        self.ast.from_raw = Some(source.into());
        self
    }

    /// Read the rows of a common table as this model's own table (Rails
    /// `Post.with(posts_with_tags: ..).from("posts_with_tags AS posts")`): the statement
    /// carries the CTE's definition and reads `FROM "posts_with_tags" AS "posts"`, so this
    /// query's columns and conditions still name `posts.col`. The CTE model must hold the
    /// columns the query reads; the database reports one it lacks.
    #[must_use]
    pub fn from_cte<N: Model, S2, L2>(mut self, cte: &Query<N, S2, L2>) -> Self {
        self.ast.refined();
        for def in &cte.ast.ctes {
            if !self.ast.ctes.iter().any(|own| own == def) {
                self.ast.ctes.push(def.clone());
            }
        }
        self.ast.from_table = Some(N::TABLE);
        self
    }

    /// A subquery that may also read the columns of the enclosing query's table
    /// `O`; pass it to `exists` or `not_exists`.
    pub fn correlate<O: Model>(self) -> Correlated<O, S::Plus<O>>
    where
        S: Scope,
    {
        Correlated {
            ast: self.ast,
            _marker: PhantomData,
        }
    }
}

/// The name of the common table the tree helpers walk.
const TREE_CTE: &str = "loco_tree";

impl<M: Model> Query<M, M, ()> {
    /// The row with key `root` and every row below it (Rails `acts_as_tree` / `closure_tree`
    /// `self_and_descendants`): `WITH RECURSIVE loco_tree(key, parent) AS (SELECT key, parent
    /// FROM t WHERE key = root UNION SELECT t.key, t.parent FROM t JOIN loco_tree ON t.parent =
    /// loco_tree.key) SELECT .. FROM t WHERE t.key IN (SELECT key FROM loco_tree)`. `key` is
    /// the single-column key and `parent` the column holding the parent's key. A `UNION`, so a
    /// cycle ends. The result is an ordinary query: filter, order and limit it.
    #[must_use]
    pub fn descendants_of<K, P, V>(key: K, parent: P, root: V) -> Self
    where
        K: Column<Model = M>,
        P: Column<Model = M, Type = <K as Column>::Type>,
        V: crate::expr::Operand<K, <K as Column>::Type, Out = M>,
    {
        Self::tree(key, parent, root, true)
    }

    /// The row with key `root` and every row above it (`self_and_ancestors`): as
    /// [`descendants_of`](Self::descendants_of), walking up through `parent`.
    #[must_use]
    pub fn ancestors_of<K, P, V>(key: K, parent: P, root: V) -> Self
    where
        K: Column<Model = M>,
        P: Column<Model = M, Type = <K as Column>::Type>,
        V: crate::expr::Operand<K, <K as Column>::Type, Out = M>,
    {
        Self::tree(key, parent, root, false)
    }

    fn tree<K, P, V>(key: K, parent: P, root: V, down: bool) -> Self
    where
        K: Column<Model = M>,
        P: Column<Model = M, Type = <K as Column>::Type>,
        V: crate::expr::Operand<K, <K as Column>::Type, Out = M>,
    {
        let col = |table: &'static str, column: &'static str| Node::Column { table, column };
        let base = Self::new().filter(key.eq(root)).select((key, parent)).ast;
        let mut step = Self::new().select((key, parent)).ast;
        let (on_left, on_right) = if down {
            (col(M::TABLE, P::NAME), col(TREE_CTE, K::NAME))
        } else {
            (col(M::TABLE, K::NAME), col(TREE_CTE, P::NAME))
        };
        step.joins
            .push(plain_join(TREE_CTE, on_left.binary(BinOp::Eq, on_right)));
        let mut body = base;
        body.set_ops.push((SetOp::Union, step));
        let mut members = Self::raw().ast;
        members.table = TREE_CTE;
        members.columns = vec![col(TREE_CTE, K::NAME)];
        let mut query = Self::new();
        query.ast.ctes.push(CteAst {
            name: TREE_CTE,
            columns: vec![K::NAME, P::NAME],
            query: body,
            recursive: true,
            materialized: None,
            text_named: false,
            raw_body: None,
        });
        query.ast.and_filter(Node::InQuery {
            expr: Box::new(col(M::TABLE, K::NAME)),
            query: Box::new(members),
            negated: false,
        });
        query
    }
}

impl<M: Model + Shaped> Query<M, M, ()> {
    /// A query over a common table expression: `WITH <M::TABLE> (<columns>) AS
    /// (<select>) SELECT … FROM <M::TABLE>`. The select's row type must be the
    /// model's fields in order.
    #[must_use]
    pub fn cte<S, R: SameRows<M::Row>>(select: Select<S, R>) -> Self {
        let mut query = Self::new();
        query.ast.ctes.push(CteAst {
            name: M::TABLE,
            columns: M::COLUMNS.iter().map(|c| c.name).collect(),
            query: select.ast,
            recursive: false,
            materialized: None,
            text_named: false,
            raw_body: None,
        });
        query
    }

    /// [`cte`](Self::cte) with `AS MATERIALIZED (..)`: the planner computes the common table once.
    #[must_use]
    pub fn cte_materialized<S, R: SameRows<M::Row>>(select: Select<S, R>) -> Self {
        Self::cte_with(select, Some(true))
    }

    /// [`cte`](Self::cte) with `AS NOT MATERIALIZED (..)`: the planner may inline the common table.
    #[must_use]
    pub fn cte_not_materialized<S, R: SameRows<M::Row>>(select: Select<S, R>) -> Self {
        Self::cte_with(select, Some(false))
    }

    fn cte_with<S, R: SameRows<M::Row>>(select: Select<S, R>, materialized: Option<bool>) -> Self {
        let mut query = Self::cte(select);
        if let Some(cte) = query.ast.ctes.last_mut() {
            cte.materialized = materialized;
        }
        query
    }

    /// Read the rows of a select as a derived table with columns of its own (Rails
    /// `Post.select(:join).from(Post.select("id AS join"))`): `SELECT … FROM (<select>) AS
    /// "<M::TABLE>"`. `M` is a shape model (no table of its own) whose fields are the select's
    /// row, as for [`cte`](Self::cte); unlike [`from_query`](Query::from_query) the derived table
    /// need not carry the columns of the model it was read from. Only the select's row tuple is
    /// checked against `M::Row` (types, in order), not the names its columns carry: a select that
    /// names other columns than `M`'s still compiles, and the database reports a column that is missing.
    #[must_use]
    pub fn derived<S, R: SameRows<M::Row>>(select: Select<S, R>) -> Self {
        let mut query = Self::new();
        query.ast.from = Some(Box::new(select.ast));
        query
    }

    /// `WITH RECURSIVE`: the rows of `base`, then `UNION ALL` the rows `step`
    /// selects from the table so far, until a step adds none.
    pub fn recursive_cte<S, S2, F>(base: Select<S, M::Row>, step: F) -> Self
    where
        F: FnOnce(Self) -> Select<S2, M::Row>,
    {
        Self::recursive(SetOp::UnionAll, base, step)
    }

    /// `WITH RECURSIVE … UNION …`: as `recursive_cte`, but a row the table already
    /// holds is not added again, so a walk over a graph with cycles ends.
    pub fn recursive_cte_distinct<S, S2, F>(base: Select<S, M::Row>, step: F) -> Self
    where
        F: FnOnce(Self) -> Select<S2, M::Row>,
    {
        Self::recursive(SetOp::Union, base, step)
    }

    fn recursive<S, S2, F>(op: SetOp, base: Select<S, M::Row>, step: F) -> Self
    where
        F: FnOnce(Self) -> Select<S2, M::Row>,
    {
        let step = step(Self::new());
        let mut query = Self::new();
        let mut body = base.ast;
        body.set_ops.push((op, step.ast));
        query.ast.ctes.push(CteAst {
            name: M::TABLE,
            columns: M::COLUMNS.iter().map(|c| c.name).collect(),
            query: body,
            recursive: true,
            materialized: None,
            text_named: false,
            raw_body: None,
        });
        query
    }
}

/// The row type of a model that can be the shape of a common table expression:
/// its fields in order, `Option` for nullable ones (one field: the bare type).
/// Emitted by `#[model]`.
#[doc(hidden)]
pub trait Shaped {
    type Row;
}

/// A table name written as a source (Arel's `Cte#to_table`, `Arel::Table.new(name)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableName(&'static str);

impl TableName {
    /// The name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.0
    }

    /// The quoted name, as a source reads it.
    #[must_use]
    pub fn to_sql(&self) -> String {
        crate::raw::quoting::quote_table_name(self.0)
    }
}

/// A common table expression as a value (Arel's `Nodes::Cte`): `"name" AS [MATERIALIZED ](<body>)`,
/// compared by what it renders.
#[derive(Clone, PartialEq)]
pub struct Cte {
    name: &'static str,
    body: String,
    binds: Vec<Value>,
    materialized: Option<bool>,
}

impl std::fmt::Debug for Cte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let body = crate::exec::Sent(&self.body, &self.binds, crate::error::Dialect::Postgres);
        f.debug_struct("Cte")
            .field("name", &self.name)
            .field("body", &body)
            .field("materialized", &self.materialized)
            .finish()
    }
}

impl Cte {
    /// A common table named `name` over `body` SQL text.
    #[must_use]
    pub fn new(name: &'static str, body_sql: &str) -> Self {
        Self {
            name,
            body: body_sql.to_owned(),
            binds: Vec::new(),
            materialized: None,
        }
    }

    /// `MATERIALIZED` (`true`) or `NOT MATERIALIZED` (`false`).
    #[must_use]
    pub const fn materialized(mut self, on: bool) -> Self {
        self.materialized = Some(on);
        self
    }

    /// The name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The body text and its binds.
    #[must_use]
    pub fn relation_sql(&self) -> (String, Vec<Value>) {
        (self.body.clone(), self.binds.clone())
    }

    /// A common table is its own common table.
    #[must_use]
    pub fn to_cte(&self) -> Self {
        self.clone()
    }

    /// The table the common table is read as.
    #[must_use]
    pub const fn to_table(&self) -> TableName {
        TableName(self.name)
    }

    /// `"name" AS [MATERIALIZED ](body)` with the values bound to its placeholders.
    #[must_use]
    pub fn to_sql_with_binds(&self) -> (String, Vec<Value>) {
        let kind = match self.materialized {
            Some(true) => "MATERIALIZED ",
            Some(false) => "NOT MATERIALIZED ",
            None => "",
        };
        (
            format!(
                "{} AS {kind}({})",
                crate::raw::quoting::quote_table_name(self.name),
                self.body
            ),
            self.binds.clone(),
        )
    }
}

impl<S, T> Select<S, T> {
    /// This select as a common table named `name` (Arel `TableAlias#to_cte`).
    pub fn to_cte(&self, name: &'static str) -> Result<Cte> {
        let (body, binds) = self.to_sql_with_binds(Dialect::Postgres)?;
        Ok(Cte {
            name,
            body,
            binds,
            materialized: None,
        })
    }
}

impl<S, T> Select<S, T> {
    /// Add a comment to the statement (see [`Query::annotate`]).
    #[must_use]
    pub fn annotate(mut self, note: &'static str) -> Self {
        self.ast.annotate(note);
        self
    }

    /// Reverse every ordering term. With no order and no key to reverse, rendering returns
    /// `Error::IrreversibleOrder`.
    #[must_use]
    pub fn reverse_order(mut self) -> Self {
        reverse_terms(&mut self.ast, |_| {});
        self
    }

    /// The Graphviz text of this select's node tree (Rails `Arel::Visitors::Dot`).
    #[must_use]
    pub fn to_dot(&self) -> String {
        let ast = &self.ast;
        crate::render::dot::text(ast.filter.iter().chain(&ast.having), || {
            crate::render::dot::select(ast)
        })
    }

    /// The SQL this select sends, for logs and tests.
    pub fn to_sql(&self, dialect: Dialect) -> Result<String> {
        sql_of(&self.ast, dialect)
    }

    /// [`to_sql`](Self::to_sql) with the values bound to its placeholders, in
    /// order: exactly what `all` sends.
    pub fn to_sql_with_binds(&self, dialect: Dialect) -> Result<(String, Vec<Value>)> {
        sql_with_binds(&self.ast, dialect)
    }

    /// A common table named by SQL text with no column list, defined here and read by the text
    /// of the statement (Rails `manager.with(table.project(star).as("expr1"))`):
    /// `WITH expr1 AS (<select>) SELECT .. FROM expr1`. The name is written as given, never quoted.
    /// For a common table that is a model, see `Query::cte`.
    #[must_use]
    pub fn with_text_cte<S2, T2>(self, name: &'static str, select: Select<S2, T2>) -> Self {
        self.push_text_cte(name, select.ast, None, false)
    }

    /// [`with_text_cte`](Self::with_text_cte) as `WITH RECURSIVE` (Rails `manager.with(:recursive, ..)`).
    #[must_use]
    pub fn with_text_cte_recursive<S2, T2>(
        self,
        name: &'static str,
        select: Select<S2, T2>,
    ) -> Self {
        self.push_text_cte(name, select.ast, None, true)
    }

    /// [`with_text_cte`](Self::with_text_cte) whose body is SQL text written as is
    /// (`WITH expr1 AS (SELECT * FROM bar)`). The text is a literal of the program, never request data.
    #[must_use]
    pub fn with_text_cte_sql(self, name: &'static str, sql: &str) -> Self {
        let body = self.ast.clone();
        self.push_text_cte(name, body, Some(sql.to_owned()), false)
    }

    fn push_text_cte(
        mut self,
        name: &'static str,
        query: SelectAst,
        raw_body: Option<String>,
        recursive: bool,
    ) -> Self {
        self.ast.ctes.push(CteAst {
            name,
            columns: Vec::new(),
            query,
            recursive,
            materialized: None,
            text_named: true,
            raw_body,
        });
        self
    }

    /// Rails `to_sql`: the SQL with every value written in place as a literal.
    ///
    /// # Security
    ///
    /// The text is for display and logging, never for execution: values are quoted by
    /// loco-orm's own rules, which assume `standard_conforming_strings` (no backslash escapes).
    /// Execute `all`, which binds the values.
    pub fn to_sql_inline(&self, dialect: Dialect) -> Result<String> {
        crate::render::select_inline(&self.ast, dialect)
    }

    fn set_op<S2, T2>(self, op: SetOp, other: Select<S2, T2>) -> Self {
        Self {
            ast: combine(self.ast, op, other.ast),
            decode: self.decode.clone(),
            _marker: PhantomData,
        }
    }

    /// `UNION` with another select of the same row type. Each side keeps its own
    /// order and limit.
    #[must_use]
    pub fn union<S2, T2: SameRows<T>>(self, other: Select<S2, T2>) -> Self {
        self.set_op(SetOp::Union, other)
    }

    /// `UNION ALL`.
    #[must_use]
    pub fn union_all<S2, T2: SameRows<T>>(self, other: Select<S2, T2>) -> Self {
        self.set_op(SetOp::UnionAll, other)
    }

    /// `INTERSECT`.
    #[must_use]
    pub fn intersect<S2, T2: SameRows<T>>(self, other: Select<S2, T2>) -> Self {
        self.set_op(SetOp::Intersect, other)
    }

    /// `EXCEPT`.
    #[must_use]
    pub fn except<S2, T2: SameRows<T>>(self, other: Select<S2, T2>) -> Self {
        self.set_op(SetOp::Except, other)
    }
}

/// A query with a row lock (`lock`, `for_share`, …). Its terminals need a
/// primary executor: on a `Replica` they are a compile error. SQLite has no row
/// locks, so there the query is sent without one, as in Rails.
pub struct Locked<M, S = M, L = ()> {
    query: Query<M, S, L>,
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Locked<M, S, L> {
    const fn wait(mut self, wait: LockWait) -> Self {
        if let Some(lock) = self.query.ast.lock.as_mut() {
            lock.wait = wait;
        }
        self
    }

    /// `SKIP LOCKED`: leave out rows another transaction holds.
    pub const fn skip_locked(self) -> Self {
        self.wait(LockWait::SkipLocked)
    }

    /// `NOWAIT`: fail at once instead of waiting for a held row.
    pub const fn nowait(self) -> Self {
        self.wait(LockWait::Nowait)
    }

    /// Merge another query into this locked one; the lock stays (Rails `lock.merge(..)`).
    pub fn merge<S2, L2>(self, other: Query<M, S2, L2>) -> Locked<M, S, L::Out>
    where
        L: super::merge::LoadJoin<L2>,
    {
        Locked {
            query: self.query.merge(other),
        }
    }

    /// The query without its lock (Rails `lock(false)`).
    pub fn unlocked(self) -> Query<M, S, L> {
        let mut query = self.query;
        query.ast.lock = None;
        query
    }

    /// Whether the query carries a row lock (Rails `locked?`).
    #[must_use]
    pub const fn locked(&self) -> bool {
        self.query.ast.lock.is_some()
    }

    /// The SQL this locked query sends.
    pub fn to_sql(&self, dialect: Dialect) -> Result<String>
    where
        L: LoadSet<M>,
    {
        self.query.to_sql(dialect)
    }

    /// The SQL this locked query sends, with the values bound to its placeholders.
    pub fn to_sql_with_binds(&self, dialect: Dialect) -> Result<(String, Vec<Value>)>
    where
        L: LoadSet<M>,
    {
        self.query.to_sql_with_binds(dialect)
    }

    /// The matching rows, locked.
    pub async fn all<E>(self, db: &E) -> Result<Vec<L::Output>>
    where
        E: Lockable,
        L: LoadSet<M>,
    {
        self.query.__in_all(db).await
    }

    /// The first row, locked; primary-key order when the query has none.
    pub async fn first<E>(self, db: &E) -> Result<Option<L::Output>>
    where
        E: Lockable,
        L: LoadSet<M>,
        M: crate::model::Ordered,
    {
        self.query.__in_first(db).await
    }

    /// Exactly one row, locked.
    pub async fn one<E>(self, db: &E) -> Result<L::Output>
    where
        E: Lockable,
        L: LoadSet<M>,
    {
        self.query.__in_sole(db).await
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S, L> Locked<M, S, L> {
    /// The row with this key, locked, or `Error::NotFound`.
    pub async fn find<E>(self, key: impl Into<M::Key>, db: &E) -> Result<L::Output>
    where
        E: Lockable,
        L: LoadSet<M>,
    {
        self.query.__in_find(key, db).await
    }
}

/// A subquery that reads the enclosing query's table `O`
/// (`Query::correlate::<O>()`). It only filters; `exists` turns it into a
/// condition over `O`.
pub struct Correlated<O, S> {
    ast: SelectAst,
    _marker: PhantomData<fn() -> (O, S)>,
}

impl<O, S> Correlated<O, S> {
    pub(crate) const fn from_ast(ast: SelectAst) -> Self {
        Self {
            ast,
            _marker: PhantomData,
        }
    }

    /// This subquery as one value over the enclosing table `O`: `(SELECT <expr> FROM
    /// child WHERE <filter reading O>)`, usable in a `SET` or a condition of a query over `O`
    /// (`Visit::query().change().set(Visit::ended_at, Event::filter(..).correlate::<Visit>()
    /// .filter(Event::visit_id.eq(Visit::id)).scalar(max(Event::occurred_at)))`). NULL when
    /// no row matches; a select returning more than one row is an error on PostgreSQL.
    #[must_use]
    pub fn scalar<X, I>(mut self, expr: X) -> Expr<O, X::Type, Nullable>
    where
        X: IntoExpr,
        X::Scope: Within<S, I>,
    {
        self.ast.columns = vec![expr.into_node()];
        self.ast.order.clear();
        Expr::from_node(Node::Scalar(Box::new(self.ast)))
    }

    /// Keep the rows matching a condition, which may read `O`.
    pub fn filter<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        self.ast.and_filter(condition.into_cond_node());
        self
    }
}

/// A select usable as a subquery: `Out` is the scope of the condition it makes.
#[doc(hidden)]
pub trait Subquery {
    type Out;
    #[doc(hidden)]
    fn into_subquery(self) -> SelectAst;
}

impl<M: Model, S, L: LoadSet<M>> Subquery for Query<M, S, L> {
    type Out = ();
    fn into_subquery(self) -> SelectAst {
        self.resolved().ast
    }
}

impl<S, T> Subquery for Select<S, T> {
    type Out = ();
    fn into_subquery(self) -> SelectAst {
        self.ast
    }
}

impl<O, S> Subquery for Correlated<O, S> {
    type Out = O;
    fn into_subquery(self) -> SelectAst {
        self.ast
    }
}

fn exists_node(mut query: SelectAst, negated: bool) -> Node {
    if query.is_empty_set() {
        return Node::Const(negated);
    }
    query.columns = Vec::new();
    if query.limit.is_none() && query.offset.is_none() {
        query.order.clear();
    }
    Node::Exists {
        query: Box::new(query),
        negated,
    }
}

/// `EXISTS (subquery)`: a query, a select, or a correlated subquery
/// (`Query::correlate`). A subquery that cannot match folds to a constant.
pub fn exists<Q: Subquery>(query: Q) -> Cond<Q::Out> {
    Cond::from_node(exists_node(query.into_subquery(), false))
}

/// `NOT EXISTS (subquery)`.
pub fn not_exists<Q: Subquery>(query: Q) -> Cond<Q::Out> {
    Cond::from_node(exists_node(query.into_subquery(), true))
}

/// A single-column select whose values compare with `T` (`T` or `Option<T>`).
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a one-column select of `{T}`",
    label = "`in_query` takes a select of exactly one expression of the column's type"
)]
pub trait ValuesOf<T, I> {
    #[doc(hidden)]
    fn into_values(self) -> SelectAst;
}

/// Witness: the select returns `T`.
#[doc(hidden)]
pub struct Exact;
/// Witness: the select returns `Option<T>`.
#[doc(hidden)]
pub struct Optional;

impl<S, T> ValuesOf<T, Exact> for Select<S, T> {
    fn into_values(self) -> SelectAst {
        self.ast
    }
}

impl<S, T> ValuesOf<T, Optional> for Select<S, Option<T>> {
    fn into_values(self) -> SelectAst {
        self.ast
    }
}

/// `SELECT <expressions>` with no `FROM`: values the database computes without
/// reading a table of the statement itself, such as `select(exists(query))` or
/// `select(val(1))`. The expressions read no table; a subquery among them reads
/// its own. Rails: `SelectManager.new.project(..)`, `select_value("SELECT …")`.
pub fn select<P, I>(projection: P) -> Select<(), P::Output>
where
    P: Projection<(), I>,
{
    let mut nodes = Vec::new();
    projection.nodes(&mut nodes);
    let decode = super::decoder::<(), I, P>(&nodes);
    let mut ast = SelectAst::new("", nodes);
    ast.tableless = true;
    Select {
        ast,
        decode,
        _marker: PhantomData,
    }
}

impl<S, T> Select<S, T> {
    /// This select as one value, `(SELECT …)`: a scalar subquery, usable wherever
    /// an expression of its type is (`Product::price.gt(average.scalar())`). It
    /// selects exactly one expression. The value is NULL when the select returns
    /// no row, so the expression is nullable; a select returning more than one row
    /// is an error on PostgreSQL, and SQLite takes the first. It reads nothing
    /// from the enclosing query.
    #[must_use]
    pub fn scalar(self) -> Expr<(), <Self as OneValue>::Type, Nullable>
    where
        Self: OneValue,
    {
        Expr::from_node(Node::Scalar(Box::new(self.ast)))
    }
}

/// A select of exactly one expression; `Type` is that expression's SQL type, with
/// or without `Option` around it in the select's rows.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a select of one expression",
    label = "`scalar` reads one value: select exactly one expression"
)]
pub trait OneValue {
    type Type: SqlType;
}

impl<S, T: SqlType> OneValue for Select<S, T> {
    type Type = T;
}

impl<S, T: SqlType> OneValue for Select<S, Option<T>> {
    type Type = T;
}

pub fn in_query_node(expr: Node, mut query: SelectAst, negated: bool) -> Node {
    if query.answers_nothing() {
        return Node::Const(negated);
    }
    if query.limit.is_none() && query.offset.is_none() && query.set_ops.is_empty() {
        query.order.clear();
    }
    Node::InQuery {
        expr: Box::new(expr),
        query: Box::new(query),
        negated,
    }
}

/// `IN (SELECT …)` and `NOT IN (SELECT …)`, on every expression.
pub trait InQuery: Compare {
    /// `self IN (select)`; the select returns one expression of this type.
    fn in_query<Q, I>(self, query: Q) -> Cond<Self::Scope>
    where
        Q: ValuesOf<Self::Type, I>,
    {
        Cond::from_node(in_query_node(self.into_node(), query.into_values(), false))
    }

    /// `self NOT IN (select)`. As in SQL, a NULL among the select's values makes
    /// the condition match nothing; filter them out in the select.
    fn not_in_query<Q, I>(self, query: Q) -> Cond<Self::Scope>
    where
        Q: ValuesOf<Self::Type, I>,
    {
        Cond::from_node(in_query_node(self.into_node(), query.into_values(), true))
    }
}

impl<X: Compare> InQuery for X {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn reverse_without_order_or_key_is_pending() {
        let mut ast = SelectAst::new("t", vec![Node::column("t", "a")]);
        reverse_terms(&mut ast, |_| {});
        assert!(ast.irreversible.is_some());
        assert!(matches!(
            sql_of(&ast, Dialect::Sqlite),
            Err(Error::IrreversibleOrder { .. })
        ));
    }

    #[test]
    fn chained_set_operations_nest() {
        let a = SelectAst::new("t", vec![Node::column("t", "a")]);
        let one = combine(a.clone(), SetOp::Union, a.clone());
        let two = combine(one, SetOp::Except, a.clone());
        assert_eq!(two.set_ops.len(), 2);
        let three = combine(two, SetOp::Intersect, a);
        assert_eq!(three.set_ops.len(), 1);
        assert!(three.from.is_some());
    }
}

// ---- `composed_of` ----
//
// A value object stored across columns (Rails `composed_of`): `impl Composed<M> for Value`
// says which columns hold it, and `filter(value.matches())`, `filter(Value::blank())` and `filter(Value::matches_any(&values))` are Rails' `where(address: ..)`.

/// A value object `Self` that model `M` stores across one or more columns.
pub trait Composed<M: Model>: Sized {
    /// Every mapped column equals the matching part of `self`.
    fn matches(&self) -> Cond<M>;
    /// Any of `values` (Rails `where(balance: [amount, other])`). A value in one column is one
    /// `column IN (..)`, `= ..` for a single value; a value across several is
    /// `(a = .. AND b = ..) OR (..)`. No values match no row.
    #[must_use]
    fn matches_any<'v, I>(values: I) -> Cond<M>
    where
        Self: 'v,
        I: IntoIterator<Item = &'v Self>,
    {
        one_column_list(values.into_iter().map(Self::matches).collect())
    }
    /// Every mapped column is `NULL` (Rails `where(address: nil)`).
    fn blank() -> Cond<M>;
    /// The value stored in `row`; `None` when every mapped column is `NULL` and the
    /// object allows nil (Rails `allow_nil: true`).
    fn compose(row: &M) -> Option<Self>;
    /// What Rails' `reflect_on_aggregation(:name)` answers: the aggregate's name, the columns
    /// that hold its parts and whether it allows nil.
    fn aggregate() -> AggregateInfo;
}

/// `conditions` joined with `OR`; when each is `column = value` or `column IS NULL` on one column,
/// written as Rails' `ArrayHandler` writes a list: `column IN (..) OR column IS NULL`.
fn one_column_list<M: Model>(conditions: Vec<Cond<M>>) -> Cond<M> {
    let mut column: Option<Node> = None;
    let mut list = Vec::new();
    let mut nil = false;
    for condition in &conditions {
        let on = match condition.clone().node() {
            Node::Binary(on, BinOp::Eq, value) if matches!(*value, Node::Bind(_)) => {
                list.push(*value);
                on
            }
            Node::IsNull(on) => {
                nil = true;
                on
            }
            _ => return Cond::any_of(conditions),
        };
        if !matches!(*on, Node::Column { .. }) || column.as_ref().is_some_and(|c| *c != *on) {
            return Cond::any_of(conditions);
        }
        column = Some(*on);
    }
    let Some(column) = column else {
        return Cond::any_of(conditions);
    };
    let is_null = nil.then(|| Node::IsNull(Box::new(column.clone())));
    let values = match list.len() {
        0 => None,
        1 => Some(column.binary(BinOp::Eq, list.remove(0))),
        _ => Some(Node::within(column, list, false)),
    };
    Cond::from_node(match (values, is_null) {
        (Some(values), Some(is_null)) => values.or(is_null),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => Node::Const(false), // reason: a condition was a value or a NULL
    })
}

/// Rails' `AggregateReflection` of one `composed_of`: `Customer.reflect_on_aggregation(:address)`
/// is `<Address as Composed<Customer>>::aggregate()`. Typed, as [`RelationInfo`](crate::RelationInfo)
/// is: the columns are columns of the model, not strings, and the value class is a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AggregateInfo {
    /// `name`: the aggregate's name (`address`).
    pub name: &'static str,
    /// `active_record`: the model the columns belong to.
    pub model: &'static str,
    /// `klass`: the value type (`Address`).
    pub class: &'static str,
    /// `mapping`: each model column and the value's attribute it holds, in order.
    pub mapping: Vec<(crate::load::RelColumn, &'static str)>,
    /// `allow_nil`.
    pub allow_nil: bool,
}

impl AggregateInfo {
    /// The aggregate `name` of `M`, held by the value type `V`.
    #[must_use]
    pub fn new<M: Model, V>(name: &'static str) -> Self {
        let full = std::any::type_name::<V>();
        let class = full.rsplit("::").next().unwrap_or(full);
        Self {
            name,
            model: M::NAME,
            class,
            mapping: Vec::new(),
            allow_nil: false,
        }
    }

    /// `mapping: [column, attribute]`: `column` holds the value's `attribute`.
    #[must_use]
    pub fn map<C: crate::model::Column>(mut self, _column: C, attribute: &'static str) -> Self {
        self.mapping.push((
            crate::load::RelColumn::new(<C::Model as Model>::TABLE, C::NAME),
            attribute,
        ));
        self
    }

    /// `allow_nil: true`.
    #[must_use]
    pub const fn allow_nil(mut self) -> Self {
        self.allow_nil = true;
        self
    }
}

/// Rails' `Model.reflect_on_aggregation(:name)` for the value type `V`.
#[must_use]
pub fn aggregate_of<M: Model, V: Composed<M>>() -> AggregateInfo {
    V::aggregate()
}

impl<S, M, K> Grouped<S, M, K> {
    /// The SQL of the grouped query read as whole rows (no projection yet), with the values
    /// bound to its placeholders. An empty `group(())` leaves the plain query.
    pub fn to_sql_with_binds(&self, dialect: Dialect) -> Result<(String, Vec<Value>)> {
        sql_with_binds(&self.ast, dialect)
    }
}
// ---- `composed_of` assignment ----
//
// `customer.address = value` writes every column the aggregate maps. A column is named by its
// typed marker (`Part::new(Customer::balance, 100)`), so a column of another model, a key or a
// read-only column does not compile; `allow_nil: true` is the trait `ComposedNil`, so assigning
// nil to an aggregate that does not allow it does not compile either.

/// One typed column write of an aggregate's decomposition.
pub struct Part<M> {
    pub(crate) column: &'static str,
    pub(crate) bind: Bind,
    _model: PhantomData<fn() -> M>,
}

impl<M> Clone for Part<M> {
    fn clone(&self) -> Self {
        Self {
            column: self.column,
            bind: self.bind.clone(),
            _model: PhantomData,
        }
    }
}

impl<M: Model> Part<M> {
    /// Write `value` to `column`.
    pub fn new<C>(_column: C, value: impl Into<C::Type>) -> Self
    where
        C: crate::model::Column<Model = M> + crate::write::Assignable,
    {
        Self {
            column: C::NAME,
            bind: SqlType::to_bind(&value.into()),
            _model: PhantomData,
        }
    }

    /// Write NULL to a nullable `column`.
    #[must_use]
    pub fn null<C>(_column: C) -> Self
    where
        C: crate::model::Column<Model = M, Null = Nullable> + crate::write::Assignable,
    {
        Self {
            column: C::NAME,
            bind: Bind::Null(<C::Type as SqlType>::LOGICAL),
            _model: PhantomData,
        }
    }

    /// Write the value, or NULL for `None`, to a nullable `column`.
    pub fn opt<C>(column: C, value: Option<C::Type>) -> Self
    where
        C: crate::model::Column<Model = M, Null = Nullable> + crate::write::Assignable,
    {
        match value {
            Some(value) => Self::new(column, value),
            None => Self::null(column),
        }
    }
}

/// A value object a changeset can assign (`customer.address = address`): the write of every
/// column the aggregate maps.
pub trait ComposedWrite<M: Model>: Composed<M> {
    /// One [`Part`] per mapped column.
    fn decompose(&self) -> Vec<Part<M>>;
}

/// An aggregate with `allow_nil: true`: it can be assigned nil (every mapped column NULL).
pub trait ComposedNil<M: Model>: ComposedWrite<M> {
    /// One NULL [`Part`] per mapped column.
    fn nil() -> Vec<Part<M>>;
}

/// Rails `converter:`: build the value object from an input that is not one (a string, a hash).
/// One impl per input type.
pub trait Convert<M: Model, In>: ComposedWrite<M> {
    /// The value object `input` stands for.
    fn convert(input: In) -> Self;
}

/// A converter of an `allow_nil: true` aggregate: `None` assigns nil.
pub trait ConvertNil<M: Model, In>: ComposedNil<M> {
    /// The value object `input` stands for, or `None` for nil.
    fn convert(input: In) -> Option<Self>;
}
