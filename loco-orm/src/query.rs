//! Queries: `Query<M, S, L>` returns `M` rows, may mention the tables in
//! scope `S`, and loads the relations `L`.

mod alias;
mod batches;
pub mod collectors;
pub(crate) mod compose;
pub(crate) mod references;
#[doc(hidden)]
pub use compose::SameRows;
mod keyset;
pub(crate) mod listed;
pub use keyset::{KeyTerm, KeyTerms, Keyset, KeysetPage, KeysetQuery, Term};
pub(crate) mod disabled;
mod load_async;
mod loaded;
pub use loaded::Loaded;
mod merge;
mod partial;
pub use partial::{Partial, ReadAs, ReadAsAttribute};
mod readonly;
pub(crate) use merge::merge_terms;
pub use merge::{MergedInto, MergedIntoGroup};
pub use readonly::{LazyReads, Readonly, ReadonlyQuery};
mod scoping;
mod values;
pub use scoping::{Scoped, ScopedQuery};
pub use values::QueryValues;

pub use batches::{
    loaded_batches, loaded_batches_by, Batch, BatchOrder, Cursor, InBatches, LoadedBatches,
    PrimaryKey,
};
pub use load_async::Loading;

#[doc(hidden)]
pub use crate::exec::Lockable;
pub use alias::{correlate_alias, TableAlias};
pub use compose::{
    aggregate_of, exists, not_exists, select, AggregateInfo, Composed, ComposedNil, ComposedWrite,
    Convert, ConvertNil, Correlated, InQuery, Locked, Part,
};
pub use compose::{Exact, Optional, Shaped, Subquery, ValuesOf};

use std::collections::HashMap;
use std::fmt::Write as _;
use std::marker::PhantomData;

use crate::ast::{BinOp, JoinAst, Node, OrderAst, SelectAst};
use crate::driver::Row;
use crate::error::{Asked, Dialect, Error, Result};
use crate::exec::receive::records;
use crate::exec::{Executor, Suits};
use crate::expr::{
    self, avg, avg_distinct, sum, sum_distinct, ByExpr, ByGrouping, Cond, Expr, GroupingElement,
    IntoCond, IntoExpr, IntoOrder, NullSafe, Summable,
};
use crate::load::{LoadSet, Preload, Relation};
use crate::model::{Keyed, Model, Ordered, Writable};
use crate::names::Names;
use crate::scope::{InAgg, NoScope, Opt, Scope, Within};
use crate::types::{Bind, Nullability, SqlType};
use crate::write::{Changes, ManyRows, PartialRow};

/// The model's columns as select expressions, in `COLUMNS` order.
pub(crate) fn model_columns(model: &crate::facts::Facts) -> Vec<Node> {
    TargetMeta::of_facts(model).columns_nodes()
}

/// [`model_columns`] as part of a wider list: each named, also for a `select_star` model, so that
/// every column of the list has a position.
pub(crate) fn named_columns(model: &crate::facts::Facts) -> Vec<Node> {
    TargetMeta::of_facts(model).named_nodes()
}

/// What the preload statements read of a model, as plain data: one copy of the statement code
/// serves every model instead of one per `Relation`.
#[derive(Clone, Copy)]
pub(crate) struct TargetMeta {
    pub(crate) table: &'static str,
    pub(crate) columns: &'static [crate::model::ColumnInfo],
    pub(crate) select_star: bool,
}

impl TargetMeta {
    pub(crate) const fn of<M: Model>() -> Self {
        Self {
            table: M::TABLE,
            columns: M::COLUMNS,
            select_star: M::SELECT_STAR,
        }
    }

    const fn of_facts(model: &crate::facts::Facts) -> Self {
        Self {
            table: model.table,
            columns: model.columns,
            select_star: model.select_star,
        }
    }

    pub(crate) fn columns_nodes(self) -> Vec<Node> {
        if self.select_star {
            return vec![Node::TableStar(self.table, Some(self.columns))];
        }
        self.named_nodes()
    }

    /// The columns, each named: what a list with other columns beside them needs.
    pub(crate) fn named_nodes(self) -> Vec<Node> {
        self.columns
            .iter()
            .map(|c| crate::pg_func::read_node(Node::column(self.table, c.name), c.logical))
            .collect()
    }
}

/// Keep the model's implicit order on a query that is about to stop being one: `Select::reverse_order`
/// reverses it when the select has no order (Rails reverses `implicit_order_column`, then the key).
fn stash_reverse_fallback(model: &crate::facts::Facts, ast: &mut SelectAst) {
    let mut probe = SelectAst::new(model.table, Vec::new());
    default_order(model, &mut probe);
    ast.reverse_fallback = Some((model.name, probe.order));
}

/// Order by the primary key when the query has no order of its own, so that
/// `first`, `last` and `paginate` are deterministic. The rows of an ordered `disable_joins` link
/// have one: that of the ids, made in memory.
pub(crate) fn default_order(model: &crate::facts::Facts, ast: &mut SelectAst) {
    if ast.order.is_empty() && !ast.disabled.as_ref().is_some_and(|d| d.memory_order) {
        // `implicit_order_column` terms first, then the key's columns not already named.
        for name in model.implicit_order {
            ast.order.push(crate::ast::OrderAst {
                expr: Node::column(model.table, name),
                desc: false,
                nulls: None,
                bare: false,
            });
        }
        let mut keys: Vec<&'static str> = if model.composite_order.is_empty() {
            model
                .columns
                .iter()
                .filter(|c| c.primary_key)
                .map(|c| c.name)
                .collect()
        } else {
            model.composite_order.to_vec()
        };
        keys.retain(|name| !model.implicit_order.contains(name));
        for name in keys.into_iter().filter(|_| !model.implicit_order_only) {
            ast.order.push(crate::ast::OrderAst {
                expr: Node::column(model.table, name),
                desc: false,
                nulls: None,
                bare: false,
            });
        }
    }
}

/// Keep the first row of `ast`: in its own order, else in the model's.
pub(crate) fn only_first(model: &crate::facts::Facts, ast: &mut SelectAst) {
    default_order(model, ast);
    ast.cap(1);
}

/// The query read backwards: every ordering term reversed (NULL placement included), skipping
/// `skip` rows, at most `n` rows. A query with a limit or offset of its own is first turned into a
/// derived table that also returns its sort keys, so the window is the one being read backwards.
pub(crate) fn reversed_window(
    model: &crate::facts::Facts,
    mut ast: SelectAst,
    n: u64,
    skip: u64,
) -> SelectAst {
    // The order of these rows is made in memory, and so is its end.
    if let Some(disabled) = ast.disabled.as_mut().filter(|d| d.memory_order) {
        disabled.tail = Some((n, skip));
        return ast;
    }
    let terms = std::mem::take(&mut ast.order);
    if ast.limit.is_none() && ast.offset.is_none() {
        match compose::reverse_all(terms) {
            Ok(reversed) => ast.order = reversed,
            Err(order) => {
                ast.irreversible_text = Some(order);
                ast.irreversible = Some(model.name);
            }
        }
    } else {
        let mut reversed = Vec::with_capacity(terms.len());
        for (i, term) in terms.iter().enumerate() {
            ast.columns
                .push(Node::Keyed(Box::new(term.expr.clone()), i));
            reversed.push(
                OrderAst {
                    expr: Node::Key(i),
                    desc: term.desc,
                    nulls: term.nulls,
                    bare: false,
                }
                .reversed(),
            );
        }
        ast.order = terms;
        ast = ast.wrapped(model.table, model_columns(model));
        ast.order = reversed;
    }
    ast.limit = Some(n);
    ast.offset = (skip > 0).then_some(skip);
    ast
}

/// Run a select whose columns are the model's and decode the rows.
pub(crate) async fn fetch_models<M: Model, E: Executor>(
    mut ast: SelectAst,
    db: &E,
) -> Result<Vec<M>> {
    if ast.narrowed {
        return Err(narrowed_list());
    }
    let in_memory = disabled::resolve(&mut ast, db, disabled::Window::Memory).await?;
    if ast.is_empty_set() {
        return Ok(Vec::new());
    }
    if ast.repeated().is_some() {
        // Boxed: this rare branch would size every read's future.
        return Box::pin(fetch_once::<M, E>(ast, db)).await;
    }
    let listed = listed::in_table_order(&mut ast, db);
    let statement = render_shaped(&mut ast, db)?;
    let out = found(statement, ast.limit, listed, db).await?;
    Ok(match in_memory {
        Some(shape) => shape.arrange(out),
        None => out,
    })
}

/// The records of a query that keeps the joins of an eager load but not its loads (a batch of
/// one): each record once, and a window is of records.
async fn fetch_once<M: Model, E: Executor>(mut ast: SelectAst, db: &E) -> Result<Vec<M>> {
    let first = ast.limit == Some(1) && ast.offset.is_none();
    if (ast.limit.is_some() || ast.offset.is_some())
        && !first
        && !window_ids(
            &mut ast,
            TargetMeta::of::<M>(),
            &crate::exec::Erased::new(db),
        )
        .await?
    {
        return Ok(Vec::new());
    }
    let statement = render_shaped(&mut ast, db)?;
    let mut out: Vec<M> = found(statement, ast.limit, listed::Listed::Built, db).await?;
    let mut seen = std::collections::HashSet::new();
    out.retain(|row| {
        row.__key_bind()
            .is_none_or(|(_, key)| seen.insert(format!("{key:?}")))
    });
    Ok(out)
}

/// The rows of `ast`, each with what `loads` reads next to it.
pub(crate) async fn fetch_loaded<M: Model, L: LoadSet<M>, E: Executor>(
    ast: SelectAst,
    loads: L,
    db: &E,
) -> Result<Vec<L::Output>> {
    let query = Query::<M, M, L> {
        ast,
        loads,
        create_with: Vec::new(),
        _marker: PhantomData,
    };
    query.all_loaded(db).await
}

/// [`fetch_models`] for code that knows the model only by its functions: `found` builds a record
/// from its row and `bind` reads a column of it.
#[cfg(feature = "console")]
pub(crate) async fn fetch_as<T, E: Executor>(
    mut ast: SelectAst,
    model: &'static str,
    found: &(dyn Fn(&Row) -> Result<T> + Sync),
    bind: &(dyn Fn(&T, &str) -> Option<crate::types::Bind> + Sync),
    db: &E,
) -> Result<Vec<T>> {
    if ast.narrowed {
        return Err(narrowed_list());
    }
    let in_memory = disabled::resolve(&mut ast, db, disabled::Window::Memory).await?;
    if ast.is_empty_set() {
        return Ok(Vec::new());
    }
    let listed = listed::in_table_order(&mut ast, db);
    let statement = render_shaped(&mut ast, db)?;
    let rows = listed.rows(db.__fetch(statement).await?);
    let out = Names::of_list(&ast.columns)
        .rows(rows)?
        .into_iter()
        .map(|row| found(&row))
        .collect::<Result<Vec<T>>>()?;
    db.__instantiated(model, out.len());
    Ok(match in_memory {
        Some(shape) => shape.arrange_by(out, bind),
        None => out,
    })
}

/// The values of `columns` in each row of `ast`, read by the type each has in the database (Rails `pluck`).
#[cfg(feature = "console")]
pub(crate) async fn pluck_columns<E: Executor>(
    mut ast: SelectAst,
    model: &'static crate::facts::Facts,
    columns: Vec<&'static crate::model::ColumnInfo>,
    db: &E,
) -> Result<Vec<Vec<Bind>>> {
    ast.refined();
    stash_reverse_fallback(model, &mut ast);
    // A scope's own columns come first in the row.
    let skip = if std::mem::take(&mut ast.narrowed) {
        ast.columns.len()
    } else {
        ast.columns.clear();
        0
    };
    let wanted = columns.iter().map(|c| Node::column(model.table, c.name));
    ast.columns.extend(wanted);
    let select = Select::<(), Vec<Bind>> {
        ast,
        decode: std::sync::Arc::new(move |row: &Row, _: &mut usize| {
            let read = |(at, column): (usize, &&'static crate::model::ColumnInfo)| {
                column
                    .logical
                    .read(row, skip + at)
                    .map_err(|e| e.in_column(model.name, column.name))
            };
            columns.iter().enumerate().map(read).collect()
        }),
        _marker: PhantomData,
    };
    select.read(false, db).await
}

fn narrowed_list() -> Error {
    Error::Configuration(
        "the query's scope narrows its select list, so it cannot read whole records: read it with `select(..)` or `reselect(..)`"
            .to_owned(),
    )
}

/// Render a select, reusing the text of an earlier select of the same shape when it filters on one column.
fn render_shaped<E: Executor>(ast: &mut SelectAst, db: &E) -> Result<crate::ast::Statement> {
    Ok(if ast.strict_violation.is_none() {
        crate::render::select_shaped(ast, db.dialect())?
    } else {
        crate::render::select(&crate::exec::strict_checked(ast, db), db.dialect())?
    })
}

/// Send a rendered select and decode its rows as `M`.
pub(crate) async fn fetch_statement<M: Model, E: Executor>(
    statement: crate::ast::Statement,
    db: &E,
) -> Result<Vec<M>> {
    found(statement, None, listed::Listed::Built, db).await
}

async fn found<M: Model, E: Executor>(
    statement: crate::ast::Statement,
    limit: Option<u64>,
    listed: listed::Listed,
    db: &E,
) -> Result<Vec<M>> {
    let out = load(statement, limit, listed, db).await?;
    db.__instantiated(M::NAME, out.len());
    Ok(out)
}

/// Send `statement` and build its records.
pub(crate) async fn load<M: Model, E: Executor>(
    statement: crate::ast::Statement,
    limit: Option<u64>,
    mut listed: listed::Listed,
    db: &E,
) -> Result<Vec<M>> {
    let names = Names::whole::<M>();
    if M::HOOKED {
        // A callback is the application's code: it runs once the statement is over.
        let rows = names.rows(listed.rows(db.__fetch(statement).await?))?;
        return rows.into_iter().map(|row| M::__found(&row, 0)).collect();
    }
    records(statement, limit, names, db, move |row| {
        M::__found(&listed.row(row), 0)
    })
    .await
}

/// The rows of [`Query::stream`], one at a time.
pub struct RowStream<M: Model> {
    source: StreamSource<M>,
    model: PhantomData<fn() -> M>,
}

enum StreamSource<M> {
    Rows(crate::driver::RowCursor, listed::Listed, Names),
    Models(std::vec::IntoIter<M>),
}

impl<M: Model> Query<M> {
    /// Every row the model reads in the order of its key, if it has one: soft-deleted rows too, and without
    /// the default scope.
    pub(crate) fn whole_table() -> Self {
        let mut query = Self::raw().lifted();
        let keys = M::COLUMNS.iter().filter(|column| column.primary_key);
        query.ast.order = keys
            .map(|key| OrderAst {
                expr: Node::column(M::TABLE, key.name),
                desc: false,
                nulls: None,
                bare: false,
            })
            .collect();
        query
    }
}

impl<M: Model> RowStream<M> {
    /// The next record; `None` when the query has no more.
    pub async fn next(&mut self) -> Result<Option<M>> {
        match &mut self.source {
            StreamSource::Models(models) => Ok(models.next()),
            StreamSource::Rows(cursor, listed, names) => match cursor.next().await? {
                Some(row) => M::__found(&names.row(listed.row(row))?, 0).map(Some),
                None => Ok(None),
            },
        }
    }

    /// Hand every remaining record to `each`; answers how many were handed over.
    /// A closure that changes a local variable is written as for [`Query::find_each`].
    pub async fn each<Fut>(mut self, mut each: impl FnMut(M) -> Fut) -> Result<u64>
    where
        Fut: Future<Output = Result<()>>,
    {
        let mut n = 0;
        while let Some(record) = self.next().await? {
            each(record).await?;
            n += 1;
        }
        Ok(n)
    }
}

#[loco_orm_macros::terminals]
impl<M: Model> Query<M, M, ()> {
    /// The matching records one at a time, read from a database cursor as they are asked for
    /// (Rails `find_each` without batching). No `LIMIT`/key-order re-queries: one
    /// statement, in the query's own order.
    ///
    /// Over a pool (`Db`, a replica) the statement holds one connection until the stream is
    /// drained or dropped, so another operation on the same pool needs a second connection (a
    /// pool of one fails it with `PoolTimeout`). On a transaction or savepoint there is only one
    /// connection, so its rows are read before the first one is handed over.
    pub async fn stream<E: Executor>(self, db: &E) -> Result<RowStream<M>> {
        let mut ast = self.ast;
        if ast.narrowed {
            return Err(Error::Configuration(
                "the query's scope narrows its select list, so it cannot read whole records: read it with `select(..)` or `reselect(..)`"
                    .to_owned(),
            ));
        }
        let in_memory = disabled::resolve(&mut ast, db, disabled::Window::Memory).await?;
        let source = if ast.is_empty_set() {
            StreamSource::Models(Vec::new().into_iter())
        } else if let Some(shape) = in_memory {
            let rows = fetch_models_in::<M, E>(&ast, db).await?;
            StreamSource::Models(shape.arrange(rows).into_iter())
        } else {
            let listed = listed::in_table_order(&mut ast, db);
            let statement =
                crate::render::select(&crate::exec::strict_checked(&ast, db), db.dialect())?;
            StreamSource::Rows(db.__stream(statement).await?, listed, Names::whole::<M>())
        };
        Ok(RowStream {
            source,
            model: PhantomData,
        })
    }
}

async fn fetch_models_in<M: Model, E: Executor>(ast: &SelectAst, db: &E) -> Result<Vec<M>> {
    let statement = crate::render::select(&crate::exec::strict_checked(ast, db), db.dialect())?;
    load(statement, ast.limit, listed::Listed::Built, db).await
}

/// Resolve a `disable_joins` chain into the filter the statement carries (cache keys).
impl<S, T> Select<S, T> {
    /// The select, taken out.
    pub(crate) fn into_select_ast(self) -> SelectAst {
        self.ast
    }

    /// The select as built (cache keys rewrite a copy).
    pub(crate) const fn ast_ref(&self) -> &SelectAst {
        &self.ast
    }
}

impl<M, S, L> Query<M, S, L> {
    /// Extend the query with `E` (Rails `extending(Mod)`). The extension is a trait the
    /// application implements for `Query<M, S, L>`; this records which ones the query was extended
    /// with (`extending_values`), each once, in the order given. `()` adds none
    /// (Rails `extending` with no arguments), a tuple adds each member.
    #[must_use]
    pub fn extending<E: ExtensionSet>(mut self) -> Self {
        self.ast.refined();
        E::names(&mut self.ast.extending);
        self
    }

    /// Rails `extending_values` (alias `extensions`): the extensions this query carries.
    pub fn extensions(&self) -> &[&'static str] {
        &self.ast.extending
    }

    /// Rails `relation.is_a?(Mod)`: whether the query was extended with `E`.
    pub fn is_extended_by<E: ExtensionSet>(&self) -> bool {
        let mut names = Vec::new();
        E::names(&mut names);
        !names.is_empty() && names.iter().all(|n| self.ast.extending.contains(n))
    }

    /// The select as built (cache keys rewrite a copy).
    pub(crate) const fn ast_ref(&self) -> &SelectAst {
        &self.ast
    }
}

/// Rails `relation.explain(*options)` over one select: the statement is sent, then sent again
/// under `EXPLAIN`, and the plan is answered in Rails' layout ([`Query::explain_with`],
/// [`Select::explain_with`]).
async fn explain_ast<E: Executor>(
    ast: &SelectAst,
    db: &E,
    options: &crate::exec::ExplainOptions,
) -> Result<String> {
    let statement = crate::render::select(&crate::exec::strict_checked(ast, db), db.dialect())?;
    let mut binds = Vec::with_capacity(statement.binds.len());
    for (i, bind) in statement.binds.iter().enumerate() {
        let value = bind.to_value().ok_or(Error::Unsupported {
            feature: "explain over a bound array or row value",
            dialect: db.dialect(),
        })?;
        binds.push(crate::exec::ExplainBind::new(format!("${}", i + 1), value));
    }
    let sql = statement.sql.to_string();
    let prefix = options.prefix(db.dialect())?;
    // Rails' `relation.explain` runs the relation (collecting the queries it sends) and then
    // explains each: the SELECT goes out first, then the EXPLAIN.
    db.__fetch(crate::ast::Statement {
        skip_cache: true,
        ..crate::ast::Statement::new(sql.clone(), statement.binds.clone())
    })
    .await?;
    let rows = db
        .__fetch(crate::ast::Statement {
            skip_cache: true,
            label: Some(crate::ast::Label::new(
                "",
                crate::ast::StatementKind::Explain,
            )),
            ..crate::ast::Statement::new(format!("{prefix}{sql}"), statement.binds)
        })
        .await?;
    let plan = plan_text(db.dialect(), &rows)?;
    Ok(crate::exec::exec_explain_with(
        db.dialect(),
        &[(sql, binds)],
        options,
        |_, _| plan.clone(),
    ))
}

pub(crate) async fn resolve_disabled<E: Executor>(ast: &mut SelectAst, db: &E) -> Result<()> {
    disabled::resolve(ast, db, disabled::Window::Sql)
        .await
        .map(|_| ())
}

/// Read the links of a `disable_joins` relation a bulk write is made through.
pub(crate) async fn resolve_written<E: Executor>(ast: &mut SelectAst, db: &E) -> Result<()> {
    if ast.disabled.is_some() {
        Box::pin(disabled::resolve(ast, db, disabled::Window::Write)).await?;
    }
    Ok(())
}

pub(crate) use model_columns as model_columns_of;

/// What a count reads: the values of the selected column (Rails `count`), or the rows (Rails
/// `size`, which is `count(:all)`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Counting {
    /// The query's rows are whole records, or its values are not asked about.
    Rows,
    /// The select list was chosen: one selected column is counted, its NULLs left out.
    Values,
}

/// Whether the `includes(..)` of a query are read through joins: it joins one of them itself, or it refers to a table
/// it does not read (Rails `eager_loading?`).
fn joins_includes<M: Model, L: LoadSet<M>>(ast: &SelectAst, loads: &L) -> bool {
    loads.may_join()
        && ((!ast.joins.is_empty() && loads.joined_too(ast))
            || references::names_unjoined_table(ast))
}

/// Turn the `includes(..)` of a query into joins where Rails does ([`joins_includes`]).
pub(crate) fn promote_loads<M: Model, L: LoadSet<M>>(ast: &mut SelectAst, loads: &mut L) {
    if !joins_includes::<M, L>(ast, loads) {
        return;
    }
    let before = ast.join_count();
    loads.promote(ast, None);
    ast.eager_joined(crate::facts::facts::<M>(), before, loads.eager_many());
}

/// Join every include for a read of values (Rails `has_include?`).
fn join_loads<M: Model, L: LoadSet<M>>(ast: &mut SelectAst, loads: &mut L) {
    let before = ast.join_count();
    loads.join_values(ast, None);
    if ast.join_count() > before {
        ast.eager_joined(crate::facts::facts::<M>(), before, loads.eager_many());
    }
}

/// The number of records of the model whose table and columns are given: as [`count_ast`], and a
/// distinct query counts its keys.
pub(crate) async fn count_records<E: Executor>(
    mut ast: SelectAst,
    (table, columns): (&'static str, &'static [crate::model::ColumnInfo]),
    db: &E,
) -> Result<i64> {
    if ast.distinct
        && !ast.narrowed
        && ast.limit.is_none()
        && ast.offset.is_none()
        && ast.set_ops.is_empty()
        && ast.group_by.is_empty()
        && ast.having.is_none()
        && ast.disabled.is_none()
    {
        let mut keys = columns.iter().filter(|c| c.primary_key);
        if let (Some(key), None) = (keys.next(), keys.next()) {
            ast.columns = vec![Node::column(table, key.name)];
            ast.narrowed = true;
        }
    }
    count_ast::<E>(ast, Counting::Values, db).await
}

/// The rows of a query of records, or the values of its one column when a scope narrowed the
/// select list to it.
pub(crate) async fn count_rows<E: Executor>(ast: SelectAst, db: &E) -> Result<i64> {
    count_ast::<E>(ast, Counting::Rows, db).await
}

/// Whether the select has more than one row (or value, as `what` says), or exactly one, by its
/// count: at most two are counted.
pub(crate) async fn count_to_two<E: Executor>(
    mut ast: SelectAst,
    what: Counting,
    db: &E,
) -> Result<i64> {
    if ast.limit.is_none() && ast.set_ops.is_empty() {
        if ast.offset.is_none() && ast.repeated().is_some() {
            // Any two records will do, and the first two joined rows can be one record.
            ast.order.clear();
        }
        ast.limit = Some(2);
    } else if ast.repeated().is_none() && !counts_values(&ast, what) {
        ast.cap(2);
    }
    count_ast::<E>(ast, what, db).await
}

/// Whether the select list names a value to count: what is left counts its rows (`*`, an
/// aggregate, or whole records).
fn counts_values(ast: &SelectAst, what: Counting) -> bool {
    what == Counting::Values
        && ast.narrowed
        && match ast.columns.last() {
            Some(Node::Star | Node::TableStar(..) | Node::Row(_)) | None => false,
            Some(Node::Fragment { text, .. }) => text.trim() != "*",
            Some(last) => !last.is_aggregate(),
        }
}

/// Whether the select list is text that starts with a `DISTINCT` of its own.
fn distinct_text(ast: &SelectAst) -> bool {
    matches!(ast.columns.first(), Some(Node::Fragment { text, .. })
        if text
            .trim_start()
            .get(..8)
            .is_some_and(|word| word.eq_ignore_ascii_case("distinct"))
            && text.trim_start()[8..].starts_with([' ', '(', '\n', '\t']))
}

/// The select that counts `ast` (Rails `execute_simple_calculation`).
fn counting(mut ast: SelectAst, what: Counting, dialect: Dialect) -> SelectAst {
    let windowed = ast.limit.is_some() || ast.offset.is_some();
    if !ast.set_ops.is_empty() {
        return ast.counted_as(Node::CountStar);
    }
    if !ast.group_by.is_empty() || ast.having.is_some() {
        // The order never changes how many rows a window holds, so it goes.
        ast.order.clear();
        return ast.counted_as(Node::CountStar);
    }
    let values = counts_values(&ast, what);
    if let Some(parent) = ast.counted_once()
        && !(values && ast.distinct)
    {
        return counting_parents(ast, parent, windowed, dialect);
    }
    if values && windowed {
        return ast.counted_last(false);
    }
    if values && ast.distinct && ast.columns.len() > 1 {
        ast.order.clear();
        return ast.counted_last(false);
    }
    if values && ast.columns.len() == 1 {
        // `COUNT("t"."name")`, `COUNT(DISTINCT "t"."name")`: the name an alias gives is not read.
        let column = match ast.columns.remove(0) {
            Node::Aliased(inner, _) | Node::Keyed(inner, _) => *inner,
            other => other,
        };
        let func = if ast.distinct {
            crate::ast::Func::CountDistinct
        } else {
            crate::ast::Func::Count
        };
        ast.columns = vec![Node::Func(func, vec![column])];
        ast.distinct = false;
    } else if windowed || ast.distinct || distinct_text(&ast) {
        ast.order.clear();
        return ast.counted_as(Node::CountStar);
    } else {
        ast.columns = vec![Node::CountStar];
    }
    ast.order.clear();
    ast
}

/// [`counting`] for a select whose joins repeat the records of `parent`: its distinct keys.
fn counting_parents(
    mut ast: SelectAst,
    parent: crate::ast::EagerParent,
    windowed: bool,
    dialect: Dialect,
) -> SelectAst {
    let mut key = parent.key();
    if let [_] = key[..] {
        let only = key.remove(0);
        if windowed {
            // The window `all` reads the records through (Rails `limited_ids_for`).
            return crate::render::limited_ids_select(ast, only, dialect)
                .0
                .counted_last(true);
        }
        ast.columns = vec![Node::Func(crate::ast::Func::CountDistinct, vec![only])];
        ast.distinct = false;
        ast.order.clear();
        return ast;
    }
    if !key.is_empty() {
        ast.columns = key;
    }
    ast.distinct = true;
    ast.order.clear();
    ast.counted_as(Node::CountStar)
}

/// The number of rows, records or values `ast` returns, in one statement.
pub(crate) async fn count_ast<E: Executor>(
    mut ast: SelectAst,
    what: Counting,
    db: &E,
) -> Result<i64> {
    // Rails counts and probes an association of a strict record; only its rows are refused.
    ast.strict_violation = None;
    disabled::resolve(&mut ast, db, disabled::Window::Sql).await?;
    if ast.is_empty_set() {
        return Ok(0);
    }
    let mut ast = counting(ast, what, db.dialect());
    ast.narrowed = false;
    ast.kind = crate::ast::StatementKind::Count;
    let mut statement = render_shaped(&mut ast, db)?;
    statement.single = true;
    let rows = db.__fetch(statement).await?;
    match rows.first() {
        Some(row) => {
            <i64 as SqlType>::decode(row, 0)?.ok_or_else(|| Error::decode(0, "COUNT returned NULL"))
        }
        None => Ok(0),
    }
}

/// What a grouped count writes for each group (Rails `execute_grouped_calculation`): the records
/// an eager load or `distinct` names, the values of a select list of one column, or the rows.
fn counted_per_group(
    ast: &mut SelectAst,
    model: &'static crate::facts::Facts,
    dialect: Dialect,
) -> Result<Node> {
    let distinct = std::mem::take(&mut ast.distinct);
    if ast.repeated().is_none() {
        let values = counts_values(ast, Counting::Values);
        if let (true, [only]) = (values, ast.columns.as_slice()) {
            let func = if distinct {
                crate::ast::Func::CountDistinct
            } else {
                crate::ast::Func::Count
            };
            return Ok(Node::Func(func, vec![only.clone()]));
        }
        if !distinct {
            return Ok(Node::CountStar);
        }
    }
    let mut key = model.columns.iter().filter(|c| c.primary_key);
    match (key.next(), key.next()) {
        (Some(key), None) => Ok(Node::Func(
            crate::ast::Func::CountDistinct,
            vec![Node::column(model.table, key.name)],
        )),
        _ => Err(Error::Unsupported {
            feature: "a grouped count of distinct records without a one-column key",
            dialect,
        }),
    }
}

/// Whether the select returns a row: the select list is not read, the order is dropped
/// (unless an offset makes it matter), `DISTINCT` with an `OFFSET` keeps the list.
pub(crate) async fn exists_rows<E: Executor>(
    mut ast: SelectAst,
    keep_columns: bool,
    db: &E,
) -> Result<bool> {
    // Rails counts and probes an association of a strict record; only its rows are refused.
    ast.strict_violation = None;
    disabled::resolve(&mut ast, db, disabled::Window::Sql).await?;
    if ast.is_empty_set() {
        return Ok(false);
    }
    if !ast.set_ops.is_empty() || (ast.offset.is_some() && ast.repeated().is_some()) {
        // An offset skips records, not the joined rows that repeat them.
        // Boxed: this rare branch would size every `exists` future.
        return Ok(Box::pin(count_rows::<E>(ast, db)).await? > 0);
    }
    // `DISTINCT` with an `OFFSET` counts distinct whole rows, so the select list is
    // what is skipped over (Rails keeps it too, and drops the order); otherwise the
    // select list is not read.
    let distinct_page = ast.distinct && ast.offset.is_some();
    if !distinct_page && !keep_columns {
        ast.columns = Vec::new();
        ast.probe = true;
    }
    if ast.offset.is_none() || distinct_page {
        ast.order.clear();
    }
    ast.cap(1);
    ast.kind = crate::ast::StatementKind::Exists;
    let mut statement = render_shaped(&mut ast, db)?;
    statement.single = true;
    Ok(!db.__fetch(statement).await?.is_empty())
}

/// A query for `M` rows over scope `S` with the relations `L` loaded.
pub struct Query<M, S = M, L = ()> {
    ast: SelectAst,
    loads: L,
    create_with: Vec<(&'static str, Bind)>,
    _marker: PhantomData<fn() -> (M, S)>,
}

/// Rails `relation == other`: the same statement (the same model, conditions, order, joins, limits).
impl<M, S, L> PartialEq for Query<M, S, L> {
    fn eq(&self, other: &Self) -> bool {
        self.ast == other.ast
    }
}

impl<M, S, L> Eq for Query<M, S, L> {}

/// Rails `relation.hash`: equal queries hash alike (the statement's structure is hashed through its `Debug` text).
impl<M, S, L> std::hash::Hash for Query<M, S, L> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        format!("{:?}", self.ast).hash(state);
    }
}

impl<M, S, L: Clone> Clone for Query<M, S, L> {
    fn clone(&self) -> Self {
        Self {
            ast: self.ast.clone(),
            loads: self.loads.clone(),
            create_with: self.create_with.clone(),
            _marker: PhantomData,
        }
    }
}

pub use crate::ast::Clause;

/// A named query extension (Rails `extending(Mod)`): a marker the application declares next to the
/// trait it implements for `Query<M, S, L>`. `()` is no extension; a tuple is each of its members.
pub trait Extension {
    /// The name `extensions()` reports for this extension.
    const NAME: &'static str;
}

/// What [`Query::extending`] takes: one [`Extension`], a tuple of them, or `()`.
pub trait ExtensionSet {
    /// Append the names not already in `out`.
    fn names(out: &mut Vec<&'static str>);
}

impl ExtensionSet for () {
    fn names(_: &mut Vec<&'static str>) {}
}

impl<A: ExtensionSet, B: ExtensionSet> ExtensionSet for (A, B) {
    fn names(out: &mut Vec<&'static str>) {
        A::names(out);
        B::names(out);
    }
}

impl<E: Extension> ExtensionSet for E {
    fn names(out: &mut Vec<&'static str>) {
        if !out.contains(&E::NAME) {
            out.push(E::NAME);
        }
    }
}

/// What [`Query::eager_load`] takes: a relation (with its soft-delete ask), or `()` (an empty
/// list, Rails `eager_load([])`) that loads nothing.
#[doc(hidden)]
pub trait EagerArg<S, L, I> {
    /// The scope after the join.
    type Inner;
    /// The loads after adding this one.
    type Out;
    #[doc(hidden)]
    fn apply(&self, ast: &mut SelectAst);
    #[doc(hidden)]
    fn loads(self, loads: L, ast: &mut SelectAst) -> Self::Out;
}

/// Witness: a relation spec.
#[doc(hidden)]
pub struct EagerRel<I>(PhantomData<fn() -> I>);

impl<S, L, I, E> EagerArg<S, L, EagerRel<I>> for E
where
    E: crate::load::EagerSpec,
    E::Include: crate::load::Load<<E::Rel as Relation>::Source>,
    <E::Rel as Relation>::Source: Within<S, I>,
    S: Scope,
{
    type Inner = E::Scope<S>;
    type Out = (E::Include, L);

    fn apply(&self, ast: &mut SelectAst) {
        let (deleted, unsupported) = self.__spec();
        if unsupported {
            ast.invalid = Some(
                "`eager_load` reads the join: a `filter`, `order` or `available` on the relation needs `includes`"
                    .to_owned(),
            );
        }
        if <E::Rel as Relation>::OWNER_SCOPED {
            ast.invalid = Some(format!(
                "The association scope '{}' is instance dependent (the scope block takes an argument). Eager loading instance dependent scopes is not supported.",
                <E::Rel as Relation>::NAME
            ));
        }
        let _ = deleted;
    }

    fn loads(self, loads: L, ast: &mut SelectAst) -> Self::Out {
        let include = self.__into_include();
        let before = ast.join_count();
        crate::load::Load::eager_joins(&include, ast, None);
        ast.eager_joined(
            crate::facts::facts::<<E::Rel as Relation>::Source>(),
            before,
            crate::load::Load::eager_many(&include),
        );
        (include, loads)
    }
}

impl<S, L> EagerArg<S, L, ()> for () {
    type Inner = S;
    type Out = L;

    fn apply(&self, _ast: &mut SelectAst) {}

    fn loads(self, loads: L, _ast: &mut SelectAst) -> L {
        loads
    }
}

/// What [`Query::optimizer_hints`] and [`Query::annotate`] take: one string, or `()` (an empty list) that adds none.
#[doc(hidden)]
pub trait Hints {
    #[doc(hidden)]
    fn apply(self, ast: &mut SelectAst);
    #[doc(hidden)]
    fn annotate(self, ast: &mut SelectAst);
}

impl Hints for &'static str {
    fn apply(self, ast: &mut SelectAst) {
        ast.optimizer_hint(self);
    }

    fn annotate(self, ast: &mut SelectAst) {
        ast.annotate(self);
    }
}

impl Hints for () {
    fn apply(self, _ast: &mut SelectAst) {}

    fn annotate(self, _ast: &mut SelectAst) {}
}

/// What [`Query::references`] takes: a relation, or `()` (an empty list).
#[doc(hidden)]
pub trait References {
    #[doc(hidden)]
    fn tables(&self, out: &mut Vec<&'static str>);
}

impl References for () {
    fn tables(&self, _out: &mut Vec<&'static str>) {}
}
impl<R: Relation> References for R {
    fn tables(&self, out: &mut Vec<&'static str>) {
        out.push(<R::Target as Model>::TABLE);
    }
}

/// What [`Query::joins`] and [`Query::left_joins`] take: a relation, or `()` (an empty list,
/// Rails `joins([])`) that joins nothing.
#[doc(hidden)]
pub trait JoinArg<S, I> {
    /// The scope after an inner join.
    type Inner;
    /// The scope after a left join.
    type Outer;
    #[doc(hidden)]
    fn apply(self, ast: &mut SelectAst, left: bool);
}

/// Witness: a relation.
#[doc(hidden)]
pub struct JoinRel<I>(PhantomData<fn() -> I>);

impl<S, I, R> JoinArg<S, JoinRel<I>> for R
where
    R: Relation,
    R::Source: Within<S, I>,
    S: Scope,
{
    type Inner = S::Plus<R::Target>;
    type Outer = S::Plus<Opt<R::Target>>;

    fn apply(self, ast: &mut SelectAst, left: bool) {
        ast.joins_collection |= !<R::Card as crate::load::Cardinality>::SINGLE;
        crate::load::push_forward_joins::<R>(ast, left, true, None, None, None);
    }
}

impl<S> JoinArg<S, ()> for () {
    type Inner = S;
    type Outer = S;

    fn apply(self, _ast: &mut SelectAst, _left: bool) {}
}

/// What [`Query::includes`] takes: a preload, or `()` (an empty list) that loads nothing.
#[doc(hidden)]
pub trait PreloadArg<M: Model, L, I> {
    /// The loads after adding this one.
    type Out;
    #[doc(hidden)]
    fn add(self, loads: L) -> Self::Out;
    /// [`add`](Self::add), and the load stays a statement of its own (Rails `preload`).
    #[doc(hidden)]
    fn add_separate(self, loads: L, ast: &mut SelectAst) -> Self::Out;
}

/// Witness: a preload.
#[doc(hidden)]
pub struct PreloadOne;

impl<M: Model, L: crate::load::Adopt<M, P::Spec>, P: Preload<M>> PreloadArg<M, L, PreloadOne>
    for P
{
    type Out = (<L as crate::load::Adopt<M, P::Spec>>::Out, L);

    fn add(self, loads: L) -> Self::Out {
        (loads.adopt(self.into_load()), loads)
    }

    fn add_separate(self, loads: L, ast: &mut SelectAst) -> Self::Out {
        let mut load = self.into_load();
        crate::load::Load::separate(&mut load, ast);
        (loads.adopt(load), loads)
    }
}

impl<M: Model, L> PreloadArg<M, L, ()> for () {
    type Out = L;

    fn add(self, loads: L) -> L {
        loads
    }

    fn add_separate(self, loads: L, _ast: &mut SelectAst) -> L {
        loads
    }
}

/// What [`Query::unscope`] takes: a [`Clause`], or a column (its conditions go), or a
/// tuple of those.
#[doc(hidden)]
pub trait Unscope {
    #[doc(hidden)]
    fn apply(self, ast: &mut SelectAst);
}

impl Unscope for Clause {
    fn apply(self, ast: &mut SelectAst) {
        if !ast.unscoped.contains(&self) {
            ast.unscoped.push(self);
        }
        match self {
            Self::Where => ast.filter = None,
            Self::Order => ast.order.clear(),
            Self::Limit => ast.limit = None,
            Self::Offset => ast.offset = None,
            Self::Distinct => {
                ast.distinct = false;
                ast.distinct_on.clear();
            }
            Self::Lock => ast.lock = None,
            Self::Group => ast.group_by.clear(),
            Self::Having => ast.having = None,
            Self::Annotate => ast.annotations.clear(),
            Self::With => ast.ctes.clear(),
            Self::OptimizerHints => ast.optimizer_hints.clear(),
            Self::From => (ast.from, ast.from_table, ast.from_raw) = (None, None, None),
            Self::Select => {
                if ast.narrowed && !ast.narrowed_from.is_empty() {
                    ast.columns = std::mem::take(&mut ast.narrowed_from);
                    ast.narrowed = false;
                }
            }
        }
    }
}

impl<C: crate::model::Column> Unscope for C {
    fn apply(self, ast: &mut SelectAst) {
        let table = <C::Model as Model>::TABLE;
        if !ast.unscoped_columns.contains(&(table, C::NAME)) {
            ast.unscoped_columns.push((table, C::NAME));
        }
        if let Some(filter) = ast.filter.take() {
            ast.filter = filter.without_conditions_on(table, C::NAME);
        }
    }
}

macro_rules! unscope_tuple {
    ($($name:ident),+) => {
        impl<$($name: Unscope),+> Unscope for ($($name,)+) {
            #[allow(non_snake_case)]
            fn apply(self, ast: &mut SelectAst) {
                let ($($name,)+) = self;
                $($name.apply(ast);)+
            }
        }
    };
}
/// An empty list (`unscope([])`): nothing is removed.
impl Unscope for () {
    fn apply(self, _ast: &mut SelectAst) {}
}

unscope_tuple!(A);
unscope_tuple!(A, B);
unscope_tuple!(A, B, C);
unscope_tuple!(A, B, C, D);

/// The largest `LIMIT` and `OFFSET` either database takes: no result has a row past it.
const MAX_ROW_NUMBER: u64 = i64::MAX as u64;

/// One page of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<T> {
    /// The rows of this page.
    pub items: Vec<T>,
    /// The page number, starting at 1.
    pub page: u64,
    /// Rows per page.
    pub page_size: u64,
    /// Rows matching the query in total.
    pub total_items: u64,
    /// Pages in total.
    pub total_pages: u64,
}

impl<T> Page<T> {
    /// The same page with each item converted (the DTO of a model page).
    pub fn map<U>(self, f: impl FnMut(T) -> U) -> Page<U> {
        Page {
            items: self.items.into_iter().map(f).collect(),
            page: self.page,
            page_size: self.page_size,
            total_items: self.total_items,
            total_pages: self.total_pages,
        }
    }

    /// [`map`](Self::map) with a conversion that can fail; the first error is returned.
    pub fn try_map<U, E>(
        self,
        f: impl FnMut(T) -> std::result::Result<U, E>,
    ) -> std::result::Result<Page<U>, E> {
        Ok(Page {
            items: self
                .items
                .into_iter()
                .map(f)
                .collect::<std::result::Result<_, E>>()?,
            page: self.page,
            page_size: self.page_size,
            total_items: self.total_items,
            total_pages: self.total_pages,
        })
    }
}

/// The select an owner's relation scope builds on a blank query of the target: what a preload
/// compares to group owners whose scope renders equal.
pub(crate) fn owner_scope_ast<R: Relation>(owner: &R::Source) -> (SelectAst, SelectAst) {
    let blank = Query::<R::Target>::new();
    let scoped = match R::OWNER_SCOPE {
        Some(scope) => scope(Query::new(), owner),
        None => Query::new(),
    };
    (blank.ast, scoped.ast)
}

/// The query `M::query()` answers, which a `#[scope]` over `Query<M>` takes.
#[cfg(feature = "console")]
pub(crate) type Start<M> = Query<M, <M as Model>::QueryScope, <M as Model>::DefaultLoads>;

#[cfg(feature = "console")]
impl<M: Model> Start<M> {
    /// A finished select as the query a scope takes. Only its statement is read afterwards.
    pub(crate) fn started(ast: SelectAst) -> Self {
        Self {
            ast,
            loads: M::__default_loads(),
            create_with: Vec::new(),
            _marker: PhantomData,
        }
    }
}

impl<M: Model> Query<M, M, ()> {
    /// A query from a finished select (the batch relations of `in_batches`).
    #[inline(always)]
    pub(crate) fn from_ast(ast: SelectAst) -> Self {
        Self {
            ast,
            loads: (),
            create_with: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// A query over every row of `M`, with the model's default scope.
    #[must_use]
    #[inline(always)]
    pub fn new() -> Self {
        crate::encryption::declare_encrypted_attributes::<M>();
        let query = Self::raw();
        if M::SCOPED {
            M::__default_scope(query)
        } else {
            query
        }
    }

    /// This query with the load list `loads` (the model's `default_load`).
    #[must_use]
    #[inline(always)]
    pub(crate) fn with_loads<L: LoadSet<M>>(self, loads: L) -> Query<M, M, L> {
        let mut ast = self.ast;
        // `default_eager_load`: the relation is read from this statement, so its join
        // goes in with the load; a preload adds none.
        let before = ast.join_count();
        loads.eager_joins(&mut ast, None);
        if ast.join_count() > before || (before > 0 && !loads.eager_columns().is_empty()) {
            ast.eager_joined(crate::facts::facts::<M>(), before, loads.eager_many());
        }
        Query {
            ast,
            loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// A query over every row of `M` without the default scope: what `unscoped` returns
    /// and what a default scope function receives.
    #[must_use]
    #[inline(always)]
    pub(crate) fn raw() -> Self {
        let query = Self {
            ast: {
                let mut ast = SelectAst::new(M::TABLE, model_columns(crate::facts::facts::<M>()));
                ast.model = Some(M::NAME);
                ast
            },
            loads: (),
            create_with: Vec::new(),
            _marker: PhantomData,
        };
        // A single-table-inheritance subtype keeps its `type` condition even unscoped.
        let mut query = if M::STI { M::__sti_scope(query) } else { query };
        // A soft-delete model keeps `deleted_at IS NULL` even unscoped: only `with_deleted`
        // and `only_deleted` lift it.
        if let Some(term) = soft_term(crate::facts::facts::<M>()) {
            query.ast.and_filter(term);
        }
        query
    }
}

/// `deleted_at IS NULL`, the condition every query of a `#[soft_delete]` model carries.
pub(crate) fn soft_term(model: &crate::facts::Facts) -> Option<Node> {
    model
        .soft_delete
        .map(|column| Node::IsNull(Box::new(Node::column(model.table, column))))
}

pub(crate) use crate::ast::plain_join;

/// The forward joins of `R` without the target's default scope, `LEFT` as asked.
fn join_unscoped_of<R: Relation>(ast: &mut SelectAst, left: bool) {
    ast.joins_collection |= !<R::Card as crate::load::Cardinality>::SINGLE;
    crate::load::push_forward_joins::<R>(
        ast,
        left,
        true,
        Some(crate::load::Deleted::Unscoped),
        None,
        None,
    );
}

/// A join's `ON` with the soft-delete term of the joined model `N` read under `name` (an
/// explicit-condition join: the condition is the caller's, the filter is the model's).
pub(crate) fn with_soft_term(model: &crate::facts::Facts, on: Node, name: &'static str) -> Node {
    match model.soft_delete {
        Some(column) => on.and(Node::IsNull(Box::new(Node::column(name, column)))),
        None => on,
    }
}

/// A query's condition without the soft-delete term.
pub(crate) fn lift_soft_node(model: &crate::facts::Facts, filter: Option<Node>) -> Option<Node> {
    match (filter, soft_term(model)) {
        (Some(filter), Some(term)) => filter.without_term(&term),
        (filter, _) => filter,
    }
}

/// Take the soft-delete term off a select.
pub(crate) fn lift_soft_delete(model: &crate::facts::Facts, ast: &mut SelectAst) {
    ast.filter = lift_soft_node(model, ast.filter.take());
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Query<M, S, L> {
    /// The relation's `WHERE` as Rails prints it in a `RecordNotFound` message
    /// (`[WHERE "books"."title" = ?]`), `None` when it has none.
    pub(crate) fn conditions_text<E: Executor>(&self, db: &E) -> Option<String> {
        conditions_text_of(&self.ast, db)
    }

    /// The query without the terms `M`'s `default_scope` adds (the `type IN (..)` of a
    /// single-table-inheritance subtype and the soft-delete term stay).
    #[must_use]
    pub(crate) fn unscoped_default(mut self) -> Self {
        crate::load::lift_default_scope::<M>(&mut self.ast);
        self
    }

    /// The query cut to its first row, see [`only_first`].
    #[must_use]
    pub(crate) fn only_first(mut self) -> Self {
        only_first(crate::facts::facts::<M>(), &mut self.ast);
        self
    }

    /// The query reading soft-deleted rows too (the internal form of `with_deleted`).
    #[must_use]
    pub(crate) fn lifted(mut self) -> Self {
        lift_soft_delete(crate::facts::facts::<M>(), &mut self.ast);
        self
    }
}

impl<M: crate::model::SoftDelete, S, L> Query<M, S, L> {
    /// Read soft-deleted rows too: the query without `deleted_at IS NULL`.
    #[must_use]
    pub fn with_deleted(mut self) -> Self {
        self.ast.refined();
        self.lifted()
    }

    /// Read only the soft-deleted rows: `deleted_at IS NOT NULL`.
    #[must_use]
    pub fn only_deleted(mut self) -> Self {
        self.ast.refined();
        let column = M::SOFT_DELETE.unwrap_or("deleted_at");
        self = self.lifted();
        self.ast
            .and_filter(Node::IsNotNull(Box::new(Node::column(M::TABLE, column))));
        self
    }
}

#[loco_orm_macros::terminals]
impl<M: crate::model::SoftDelete + Writable, S, L> Query<M, S, L> {
    /// Really delete the matching rows: `DELETE … WHERE`, whatever `delete_all` would do for
    /// a soft-delete model. Rows already soft-deleted stay unless the query says `with_deleted()`.
    pub async fn force_delete_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        crate::write::force_delete_matching::<M, E>(self.ast, db).await
    }
}

#[loco_orm_macros::terminals]
impl<M: Model> Query<M, M, ()> {
    /// Rails' `Relation#inspect`: `#<ActiveRecord::Relation [#<Post id: 1, ..>, ..]>`. It reads at
    /// most eleven rows (fewer under a smaller `limit`), annotated `/* loading for inspect */`,
    /// and writes the eleventh as `...`. Records already loaded are written by
    /// [`inspect::relation`](crate::inspect::relation) without a query.
    pub async fn inspect<E: Executor>(self, db: &E) -> Result<String> {
        let rows = self.for_inspect("loading for inspect").__in_all(db).await?;
        Ok(crate::inspect::relation_text(
            rows.iter().map(Model::inspect).collect(),
        ))
    }

    /// Ruby's `PP.pp` of the relation (Rails' `Relation#pretty_print`): at most eleven rows,
    /// annotated `/* loading for pp */`, the eleventh written as `"..."`.
    pub async fn pretty_print<E: Executor>(self, db: &E) -> Result<String> {
        let rows = self.for_inspect("loading for pp").__in_all(db).await?;
        Ok(crate::inspect::relation_pretty(
            rows.iter()
                .map(|r| crate::inspect::Entry::Record(r.__pretty_at(1)))
                .collect(),
        ))
    }

    /// The query `inspect` / `pretty_print` read: annotated, at most eleven rows.
    #[doc(hidden)]
    #[must_use]
    pub fn for_inspect(self, note: &'static str) -> Self {
        let take = crate::inspect::take_for_inspect(self.ast.limit);
        let mark = self.ast.strict_violation;
        let mut query = self.annotate(note).limit(take);
        query.ast.strict_violation = mark;
        query
    }

    /// This query read as another model over the same table, conditions, order and limits
    /// kept (Rails `Post.where(..).or(SpecialPost.all)`: a subtype's relation joins its
    /// base's). The subtype's `type IN (..)` condition travels with it, so
    /// `Post::filter(..).or(SpecialPost::query().widen())` is `id = 1 OR type = 'SpecialPost'`.
    /// `N` must be this model or an ancestor it declares (`sti(.., within = [Base])`), so
    /// `Hound::query().widen::<Mutt>()` does not compile. `N`'s default scope applies too.
    /// A `StiWithin` implemented by hand for a model over another table is
    /// `Error::Configuration` when the query runs.
    #[must_use]
    pub fn widen<N: Model>(self) -> Query<N, N, ()>
    where
        M: crate::model::StiWithin<N>,
    {
        let mut ast = self.ast;
        ast.columns = model_columns(crate::facts::facts::<N>());
        if N::SCOPED
            && N::TABLE == M::TABLE
            && let Some(scope) = N::__default_scope(Query::<N>::raw()).into_ast().filter
        {
            ast.filter = Some(match ast.filter.take() {
                Some(filter) => filter.and(scope),
                None => scope,
            });
        }
        if N::TABLE != M::TABLE {
            ast.invalid = Some(format!(
                "`widen` reads a query of `{}` as `{}`, which is over another table",
                M::NAME,
                N::NAME
            ));
        }
        Query {
            ast,
            loads: (),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }
}

impl<M: Model> Default for Query<M, M, ()> {
    fn default() -> Self {
        Self::new()
    }
}

/// A scope's result as a query over `M` again: a relation scope may join, which
/// widens its scope type; the owner-only read keeps the rows of `M`.
#[doc(hidden)]
#[must_use]
pub fn requery<M, S>(query: Query<M, S>) -> Query<M> {
    Query {
        ast: query.ast,
        loads: (),
        create_with: query.create_with,
        _marker: PhantomData,
    }
}

/// Apply a default scope `scope` (a `fn` or a closure written in `#[model(default_scope = ..)]`)
/// to a blank query of `M`. The scope may join (`|q| q.joins(Post::comments)`): the joined table
/// is read by the scope only, so the result is a query of `M` again.
#[doc(hidden)]
#[must_use]
pub fn scoped<M: Model, S>(
    scope: impl FnOnce(Query<M>) -> Query<M, S>,
    query: Query<M>,
) -> Query<M> {
    requery(scope(query))
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Query<M, S, L> {
    /// The same query without its load list: what is read comes back as plain records, without
    /// the owner a relation's inverse would have seeded.
    #[must_use]
    pub fn unloaded(self) -> Query<M, S, ()> {
        Query {
            ast: self.ast,
            loads: (),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    #[inline(always)]
    pub(crate) fn into_ast(self) -> SelectAst {
        self.ast
    }

    /// The statement and the loads a scope asked for (`-> { with(..) }`).
    pub(crate) fn into_ast_and_loads(self) -> (SelectAst, L) {
        (self.ast, self.loads)
    }

    pub(crate) fn filter_node(mut self, node: Node) -> Self {
        self.ast.and_filter(node);
        self
    }

    #[inline(always)]
    pub(crate) fn rescope<S2>(self) -> Query<M, S2, L> {
        Query {
            ast: self.ast,
            loads: self.loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Keep the rows matching a condition (`AND` with earlier filters). The condition
    /// may only read tables that are part of the query.
    pub fn filter<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        self.ast.refined();
        let (node, lifts) = condition.into_cond_parts();
        and_cond(&mut self.ast, node, lifts);
        self
    }

    /// Keep the rows whose join-model row matches a condition on a table the relation's links
    /// already joined (Rails `company.special_developers.where.not("contracts.id": nil)`).
    /// `K` is a link model of the relation this query came from (`record.related(..)` of a
    /// `through`); the condition reads `K`'s columns, which a plain `filter` over the target cannot.
    ///
    /// # Panics
    /// When no join of the query reads `K`'s table: the query did not come from a relation
    /// that passes through `K`.
    #[must_use]
    pub fn filter_link<K: Model>(mut self, condition: Cond<K>) -> Self {
        self.ast.refined();
        assert!(
            self.ast
                .joins
                .iter()
                .any(|j| j.alias.unwrap_or(j.table) == K::TABLE),
            "`filter_link` names a model no link of the relation joins"
        );
        self.ast.and_filter(condition.node());
        self
    }

    /// Remove part of the query: a whole clause (`Clause::Order`) or the conditions on one
    /// column (`Post::title`). The default scope is part of the query, so it goes too
    /// (Rails `unscope`). A tuple removes several.
    pub fn unscope<U: Unscope>(mut self, what: U) -> Self {
        self.ast.refined();
        what.apply(&mut self.ast);
        self
    }

    /// Add an optimizer hint (Rails `optimizer_hints`): `/*+ hint */` right after `SELECT`.
    /// Repeats and blank hints are dropped, a merge appends the other query's hints, and the comment
    /// delimiters inside a hint are spaced apart or stripped as `annotate` does.
    #[must_use]
    pub fn optimizer_hints<H: Hints>(mut self, hint: H) -> Self {
        self.ast.refined();
        hint.apply(&mut self.ast);
        self
    }

    /// Add a comment to the statement (Rails `annotate`): `/* note */` after the select's
    /// clauses and before `ORDER BY`. Repeats and blank notes are dropped and a merge appends the other
    /// query's notes. `/*` and `*/` inside the note are spaced apart (`/ *`, `* /`), and a
    /// comment's own delimiters are stripped, as Rails does.
    #[must_use]
    pub fn annotate<A: Hints>(mut self, note: A) -> Self {
        self.ast.refined();
        note.annotate(&mut self.ast);
        self
    }

    /// Name a table the query refers to (Rails `references`): an `includes(..)` include of that table is then read through a
    /// join, as Rails turns `includes` into an eager load (`eager_loading`). `()` is the empty list, as in Rails
    /// `references([])`.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn references<R: References>(mut self, tables: R) -> Self {
        self.ast.refined();
        let mut names = Vec::new();
        tables.tables(&mut names);
        for name in names {
            if !self.ast.references.iter().any(|t| t == name) {
                self.ast.references.push(name.to_owned());
            }
        }
        self
    }

    /// The row limit (Rails `limit_value`, Arel `taken`): `None` without one.
    #[must_use]
    pub const fn limit_value(&self) -> Option<u64> {
        self.ast.limit
    }

    /// The query with what a row created through it needs.
    pub(crate) fn created_via(mut self, via: crate::write::CreateVia) -> Self {
        self.ast.create_via = via;
        self
    }

    /// Whether the query is of a relation whose scope takes one owner, built without it.
    pub(crate) fn is_owner_only(&self) -> bool {
        self.ast.pending == Some(crate::load::OWNER_ONLY)
    }

    /// The row offset (Rails `offset_value`, Arel `offset`): `None` without one.
    #[must_use]
    pub const fn offset_value(&self) -> Option<u64> {
        self.ast.offset
    }

    /// Take the terms the default scope of `J` adds off this query (Rails `FirstPost.unscoped { .. }` around a read that
    /// reaches `J` through a link): the scope of a model the query joins, not of the query's own.
    #[must_use]
    pub fn unscope_default_of<J: Model>(mut self) -> Self {
        self.ast.refined();
        crate::load::lift_default_scope::<J>(&mut self.ast);
        self
    }

    /// Rails `order_values`: each order term as text. A raw text term is its text with its values written in
    /// (`Arel.sql("title LIKE ?", "%suffix")` is `title LIKE '%suffix'`); a column is `"table"."column"` (`DESC` when
    /// descending).
    ///
    /// # Errors
    /// `Error::Unsupported` for a term that is neither raw text nor a column.
    pub fn order_values(&self, dialect: Dialect) -> Result<Vec<String>> {
        self.ast
            .order
            .iter()
            .map(|term| match &term.expr {
                Node::Fragment { text, binds, .. } => {
                    crate::render::sanitize_fragment(text, binds, dialect)
                }
                Node::Column { table, column } => Ok(format!(
                    "{}.{}{}",
                    crate::render::quote::ident(table),
                    crate::render::quote::ident(column),
                    if term.desc { " DESC" } else { "" }
                )),
                _ => Err(Error::Unsupported {
                    feature: "order_values of an expression term",
                    dialect,
                }),
            })
            .collect()
    }

    /// Rails `references_values`: the tables named with `references`, those a typed condition, `HAVING` or order term of
    /// another table names, and the table a raw order text starts with.
    #[must_use]
    pub fn references_values(&self) -> Vec<String> {
        references::values(&self.ast)
    }

    /// Rails `eager_loading?`: an `eager_load`, or `includes(..)` includes while the query `joins` one of them itself or
    /// refers to a table it does not read (`references`, a raw order or a condition on that table). Such includes are read through a join when the
    /// query runs.
    #[must_use]
    pub fn eager_loading(&self) -> bool
    where
        L: LoadSet<M>,
    {
        !self.loads.eager_columns().is_empty() || joins_includes::<M, L>(&self.ast, &self.loads)
    }

    /// The query with its `includes(..)` includes turned into joins when it refers to a table it does not read.
    pub(crate) fn resolved(mut self) -> Self
    where
        L: LoadSet<M>,
    {
        promote_loads::<M, L>(&mut self.ast, &mut self.loads);
        self
    }

    /// `HAVING` on a query that is not grouped (Rails `having`): `AND` with earlier ones.
    /// <code>[unscope](Self::unscope)(Clause::Having)</code> takes it off again.
    #[must_use]
    pub fn having<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        self.ast.refined();
        self.ast.and_having(condition.into_cond_node());
        self
    }

    /// Define a named window (Rails/Arel `window(name)`): `WINDOW "name" AS (..)`. Reference it
    /// from a column with `Window::named(name)`.
    #[must_use]
    pub fn window(mut self, name: &'static str, window: crate::expr::Window<S>) -> Self {
        self.ast.refined();
        self.ast.windows.push((name, window.into_ast()));
        self
    }

    /// Render the select with no projection at all (`SELECT FROM ..`), as Arel does for a
    /// manager that never had `project` called. Compile-only: databases reject it.
    #[must_use]
    pub const fn bare_select(mut self) -> Self {
        self.ast.bare = true;
        self
    }

    /// Remove every join, one written as text included (Rails `unscope(:joins,
    /// :left_outer_joins)`); the scope is the model again. An `eager_load` keeps its join.
    pub fn unscope_joins(mut self) -> Query<M, M, L> {
        self.ast.refined();
        self.ast.joins.retain_mut(|join| {
            // What is left is the `LEFT JOIN` the load reads.
            join.asked = false;
            join.left |= join.eager;
            join.eager
        });
        self.ast.raw_joins.clear();
        self.ast.joins_collection = false;
        self.rescope()
    }

    /// Forget the relations asked for with `includes`, `preload` and `eager_load`, whose joins
    /// go too (Rails `unscope(:preload, :includes, :eager_load)`).
    pub fn unscope_loads(mut self) -> Query<M, S, ()> {
        self.ast.refined();
        self.ast.joins.retain_mut(|join| {
            join.eager = false;
            join.asked
        });
        self.ast.eager_parent = None;
        Query {
            ast: self.ast,
            loads: (),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Match nothing; the query then sends no SQL.
    pub fn none(mut self) -> Self {
        self.ast.refined();
        self.ast.strict_violation = None;
        self.ast.match_nothing();
        self
    }

    /// Only the rows whose `column` is one of `values`, in that order (Rails
    /// `in_order_of(column, values)`): `column IN (..)` and `ORDER BY CASE WHEN column =
    /// v1 THEN 1 WHEN column = v2 THEN 2 .. END`, after any order already set. A `None` value
    /// is the NULL rows (`column IS NULL`). No values match no row.
    ///
    /// ```
    /// # use loco_orm::prelude::*; #[model] struct Post { id: Id<Post> } #[model] struct Book { id: Id<Book>, format: Option<String> } fn main() {
    /// Post::query().in_order_of(Post::id, [3, 4, 1].map(Id::new));
    /// Book::query().in_order_of(Book::format, [Some("ebook"), None, Some("paperback")]);
    /// # }
    /// ```
    pub fn in_order_of<X, V, W, I>(mut self, column: X, values: V) -> Self
    where
        X: IntoExpr,
        X::Scope: Within<S, I>,
        V: IntoIterator,
        V::Item: NullSafe<X, W>,
    {
        self.ast.refined();
        self.in_order_values(column, values, true)
    }

    /// [`in_order_of`](Self::in_order_of) with no `WHERE`: a row whose value is not listed
    /// stays and sorts after the listed ones (Rails `in_order_of(.., filter: false)`).
    pub fn in_order_of_unfiltered<X, V, W, I>(mut self, column: X, values: V) -> Self
    where
        X: IntoExpr,
        X::Scope: Within<S, I>,
        V: IntoIterator,
        V::Item: NullSafe<X, W>,
    {
        self.ast.refined();
        self.in_order_values(column, values, false)
    }

    #[allow(clippy::cast_possible_wrap, reason = "count or index, far below max")]
    fn in_order_values<X, V, W>(mut self, column: X, values: V, filter: bool) -> Self
    where
        X: IntoExpr,
        V: IntoIterator,
        V::Item: NullSafe<X, W>,
    {
        let column = column.into_node();
        let values: Vec<Node> = values
            .into_iter()
            .map(|v| NullSafe::null_safe_node(v).0)
            .collect();
        if values.is_empty() {
            return self.none();
        }
        let is_null = |node: &Node| matches!(node, Node::Bind(Bind::Null(_)));
        if filter {
            let listed: Vec<Node> = values.iter().filter(|v| !is_null(v)).cloned().collect();
            let mut keep = (!listed.is_empty()).then(|| Node::In {
                expr: Box::new(column.clone()),
                list: listed,
                negated: false,
            });
            if values.iter().any(is_null) {
                let null = Node::IsNull(Box::new(column.clone()));
                keep = Some(match keep {
                    Some(k) => k.or(null),
                    None => null,
                });
            }
            if let Some(keep) = keep {
                self.ast.and_filter(keep);
            }
        }
        let arms: Vec<(Node, Node)> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let test = if is_null(v) {
                    Node::IsNull(Box::new(column.clone()))
                } else {
                    column.clone().binary(BinOp::Eq, v.clone())
                };
                (test, Node::Bind(Bind::I64(i as i64 + 1)))
            })
            .collect();
        let otherwise = (!filter).then(|| Box::new(Node::Bind(Bind::I64(arms.len() as i64 + 1))));
        self.ast.order.push(OrderAst {
            expr: Node::Case {
                operand: None,
                arms,
                otherwise,
            },
            desc: false,
            nulls: None,
            bare: false,
        });
        self
    }

    /// Add ordering terms after the existing ones.
    pub fn order<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<S, I>,
    {
        self.ast.refined();
        order.into_orders(&mut self.ast.order);
        dedup_order(&mut self.ast.order);
        self
    }

    /// Replace the ordering.
    pub fn reorder<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<S, I>,
    {
        self.ast.refined();
        self.ast.order.clear();
        self.ast.reordering = true;
        order.into_orders(&mut self.ast.order);
        dedup_order(&mut self.ast.order);
        self
    }

    /// At most `n` rows. `limit(0)` sends no SQL.
    pub const fn limit(mut self, n: u64) -> Self {
        self.ast.refined();
        self.ast.limit = Some(n);
        self
    }

    /// Rows per batch for `in_batches`, `find_in_batches` and `find_each` (Rails `batch_size:`);
    /// 1000 unless set.
    pub const fn batch_size(mut self, n: u64) -> Self {
        self.ast.batch_size = Some(n);
        self
    }

    /// Skip `n` rows.
    pub const fn offset(mut self, n: u64) -> Self {
        self.ast.refined();
        self.ast.offset = Some(n);
        self
    }

    /// `SELECT DISTINCT`.
    pub const fn distinct(mut self) -> Self {
        self.ast.refined();
        self.ast.distinct = true;
        self
    }

    /// PostgreSQL `SELECT DISTINCT ON (cols)`: the first row of each group of `cols`. When the
    /// ordering does not start with `cols` they are prepended to it, ascending (what PostgreSQL
    /// requires and Rails' `columns_for_distinct` arranges). SQLite answers `Error::Unsupported`.
    pub fn distinct_on<P, I>(mut self, cols: P) -> Self
    where
        P: Projection<S, I>,
    {
        self.ast.refined();
        cols.nodes(&mut self.ast.distinct_on);
        self
    }

    /// `INNER JOIN` the target of a relation; its columns join the scope.
    pub fn joins<J, I>(mut self, relation: J) -> Query<M, J::Inner, L>
    where
        J: JoinArg<S, I>,
    {
        self.ast.refined();
        relation.apply(&mut self.ast, false);
        self.rescope()
    }

    /// `INNER JOIN` the target of a relation without the target's default scope (Rails
    /// `Target.unscoped { Source.joins(:assoc) }`): the `ON` keeps the relation's own scope and the
    /// single-table-inheritance `type IN (..)`, not the `default_scope`. [`left_join_unscoped`](Self::left_join_unscoped) is the `LEFT` form.
    pub fn join_unscoped<R, I>(mut self, _relation: R) -> Query<M, S::Plus<R::Target>, L>
    where
        R: Relation,
        R::Source: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        join_unscoped_of::<R>(&mut self.ast, false);
        self.rescope()
    }

    /// `LEFT JOIN` the target of a relation without the target's default scope: the
    /// `left_outer_joins` form of [`join_unscoped`](Self::join_unscoped). The `ON` keeps
    /// the relation's own scope, the single-table-inheritance `type IN (..)` and the soft-delete
    /// term, not the `default_scope`; the target's columns are nullable in projections.
    pub fn left_join_unscoped<R, I>(mut self, _relation: R) -> Query<M, S::Plus<Opt<R::Target>>, L>
    where
        R: Relation,
        R::Source: Within<S, I>,
        S: Scope,
    {
        self.ast.refined();
        join_unscoped_of::<R>(&mut self.ast, true);
        self.rescope()
    }

    /// `LEFT JOIN` the target of a relation; its columns are nullable in projections.
    pub fn left_joins<J, I>(mut self, relation: J) -> Query<M, J::Outer, L>
    where
        J: JoinArg<S, I>,
    {
        self.ast.refined();
        relation.apply(&mut self.ast, true);
        self.rescope()
    }

    /// [`left_joins`](Self::left_joins) under Rails' other name for it.
    pub fn left_outer_joins<J, I>(mut self, relation: J) -> Query<M, J::Outer, L>
    where
        J: JoinArg<S, I>,
    {
        self.ast.refined();
        self.left_joins(relation)
    }

    /// `INNER JOIN (select) AS <N::TABLE> ON <condition>` (Arel `join(Arel.sql(..).as(..))`):
    /// join a select as a derived table named by the shape model `N`, whose fields are the
    /// select's row (types, in order, as for [`derived`](Self::derived)). The condition reads the
    /// tables in scope and the derived table's columns: per-author counts joined to the authors
    /// is `Author::query().join_derived::<Counts, _, _, _>(Comment::query().select((Comment::author_id,
    /// count())).group(Comment::author_id).., Counts::author_id.eq_col(Author::id))`.
    pub fn join_derived<N, S2, T, I>(
        mut self,
        select: Select<S2, N::Row>,
        condition: Cond<T>,
    ) -> Query<M, S::Plus<N>, L>
    where
        N: Model + compose::Shaped,
        S: Scope,
        T: Within<S::Plus<N>, I>,
    {
        self.ast.refined();
        self.join_select(select.ast, N::TABLE, condition.node(), false, false)
    }

    /// Join `select` read as `alias` on `on`, `LEFT` and `LATERAL` as asked.
    fn join_select<S2>(
        mut self,
        select: SelectAst,
        alias: &'static str,
        on: Node,
        left: bool,
        lateral: bool,
    ) -> Query<M, S2, L> {
        let source = Some(Box::new(select));
        self.ast.joins.push(JoinAst {
            source,
            left,
            lateral,
            alias: Some(alias),
            ..plain_join(alias, on)
        });
        self.rescope()
    }

    /// `LEFT OUTER JOIN (select) AS <N::TABLE> ON <condition>`: as [`join_derived`](Self::join_derived),
    /// and the derived table's columns are nullable in a projection.
    pub fn left_join_derived<N, S2, T, I>(
        mut self,
        select: Select<S2, N::Row>,
        condition: Cond<T>,
    ) -> Query<M, S::Plus<Opt<N>>, L>
    where
        N: Model + compose::Shaped,
        S: Scope,
        T: Within<S::Plus<Opt<N>>, I>,
    {
        self.ast.refined();
        self.join_select(select.ast, N::TABLE, condition.node(), true, false)
    }

    /// `INNER JOIN LATERAL (select) AS <N::TABLE> ON <condition>` (Arel `Nodes::Lateral`): as
    /// [`join_derived`](Self::join_derived), and the select may read the tables joined before it.
    /// Arel writes `LATERAL (..)` on every dialect; PostgreSQL runs it and SQLite rejects it when
    /// the statement runs, as in Rails.
    pub fn join_lateral<N, S2, T, I>(
        mut self,
        select: Select<S2, N::Row>,
        condition: Cond<T>,
    ) -> Query<M, S::Plus<N>, L>
    where
        N: Model + compose::Shaped,
        S: Scope,
        T: Within<S::Plus<N>, I>,
    {
        self.ast.refined();
        self.join_select(select.ast, N::TABLE, condition.node(), false, true)
    }

    /// `LEFT OUTER JOIN LATERAL (select) AS <N::TABLE> ON <condition>`: as
    /// [`join_lateral`](Self::join_lateral), and the derived table's columns are nullable.
    pub fn left_join_lateral<N, S2, T, I>(
        mut self,
        select: Select<S2, N::Row>,
        condition: Cond<T>,
    ) -> Query<M, S::Plus<Opt<N>>, L>
    where
        N: Model + compose::Shaped,
        S: Scope,
        T: Within<S::Plus<Opt<N>>, I>,
    {
        self.ast.refined();
        self.join_select(select.ast, N::TABLE, condition.node(), true, true)
    }

    /// Join written as SQL text (Rails `joins("LEFT JOIN developers_projects ON developers.id = developers_projects.developer_id")`
    /// and `joins(", projects")`): written after the typed joins as given. Blank text adds nothing (Rails `compact_blank`).
    /// It names tables the typed scope does not know, so a condition on them is raw text too.
    #[must_use]
    pub fn joins_sql(mut self, text: &str) -> Self {
        self.ast.refined();
        if !text.trim().is_empty() && !self.ast.raw_joins.iter().any(|j| j == text) {
            // Rails `joins_values |= args`: the same text twice is one join.
            self.ast.raw_joins.push(text.to_owned());
        }
        self
    }

    /// Adds `text` to the query as SQL, unchecked: never build it from user input.
    /// [`joins_sql`](Self::joins_sql) as Arel's `SelectManager#join` / `Table#join` take a string: blank text is
    /// refused, as `Arel::EmptyJoinError` (Rails' `joins("")` adds nothing; Arel's `join("")` raises).
    ///
    /// # Errors
    /// `Error::Configuration` ("`Arel::EmptyJoinError`") when `text` is blank.
    pub fn joins_text(mut self, text: &str) -> crate::error::Result<Self> {
        self.ast.refined();
        if text.trim().is_empty() {
            return Err(crate::error::Error::Configuration(
                "Arel::EmptyJoinError".to_owned(),
            ));
        }
        Ok(self.joins_sql(text))
    }

    /// `INNER JOIN` a model on an explicit condition. The condition may read the
    /// tables already in scope and the joined one.
    pub fn join_on<N, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<N>, L>
    where
        N: Model,
        S: Scope,
        T: Within<S::Plus<N>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(plain_join(
            N::TABLE,
            with_soft_term(crate::facts::facts::<N>(), condition.node(), N::TABLE),
        ));
        self.rescope()
    }

    /// `LEFT JOIN` a model on an explicit condition.
    pub fn left_join_on<N, T, I>(mut self, condition: Cond<T>) -> Query<M, S::Plus<Opt<N>>, L>
    where
        N: Model,
        S: Scope,
        T: Within<S::Plus<N>, I>,
    {
        self.ast.refined();
        self.ast.joins.push(JoinAst {
            left: true,
            ..plain_join(
                N::TABLE,
                with_soft_term(crate::facts::facts::<N>(), condition.node(), N::TABLE),
            )
        });
        self.rescope()
    }

    /// Load a relation with the rows (Rails `includes`): one extra statement, and the result
    /// type gains the accessor.
    pub fn includes<P, I>(mut self, preload: P) -> Query<M, S, P::Out>
    where
        P: PreloadArg<M, L, I>,
    {
        self.ast.refined();
        Query {
            ast: self.ast,
            loads: preload.add(self.loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Load a relation with the rows in a separate statement (Rails `preload`): as
    /// [`includes`](Self::includes), but never through a join, whatever the query refers to.
    pub fn preload<P, I>(mut self, preload: P) -> Query<M, S, P::Out>
    where
        P: PreloadArg<M, L, I>,
    {
        self.ast.refined();
        let loads = preload.add_separate(self.loads, &mut self.ast);
        Query {
            ast: self.ast,
            loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Load the number of rows a `has_many` relation reaches from each row, next to the rows: one
    /// extra statement whatever the number of rows, and the result type gains the accessor
    /// `<relation>_count() -> i64`. A row with no related row counts `0`. The count
    /// follows the relation's own links and scope, so `through`, scoped and composite-key
    /// relations count what `related` would read.
    ///
    /// `with_count(Post::comments.filter(Comment::approved.eq(true)))` counts only the related rows
    /// matching the condition.
    pub fn with_count<A, I>(
        mut self,
        relation: A,
    ) -> Query<M, S, (crate::load::WithCount<A::Rel>, L)>
    where
        A: crate::load::CountArg<M, I>,
    {
        self.ast.refined();
        Query {
            ast: self.ast,
            loads: (relation.into_count(), self.loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// [`with_count`](Self::with_count) under a name of its own: the same relation can be
    /// counted whole and filtered in one query, each count answered by its own accessor. `A` is a
    /// marker declared with [`count_alias!`](crate::count_alias); the count is read with
    /// `row.count_as::<A, _, _>()` and serializes as `A`'s name.
    ///
    /// `Post::query().with_count(Post::comments).with_count_as::<Open, _, _>(Post::comments.filter(..))`
    #[allow(clippy::type_complexity)]
    pub fn with_count_as<A, X, I>(
        mut self,
        relation: X,
    ) -> Query<M, S, (crate::load::WithCount<X::Rel, A>, L)>
    where
        A: crate::load::CountAlias,
        X: crate::load::CountArg<M, I>,
    {
        self.ast.refined();
        Query {
            ast: self.ast,
            loads: (relation.into_count().named::<A>(), self.loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Mark the rows `strict_loading` (Rails `relation.strict_loading`): each row comes back
    /// strict, and its `related(..)` / `related_unscoped(..)` / `related_through(..)` fail with
    /// [`Error::StrictLoading`] while what the query preloaded with `includes(..)` reads as usual.
    /// The mark propagates into the includes the query holds when it is called (Rails marks the
    /// preloaded records too), including includes added after the call. A relation loaded by
    /// `with(Rel.strict_loading())` marks its rows in turn.
    pub fn strict_loading(mut self) -> Query<M, S, (crate::load::StrictMark, L::Out)>
    where
        L: crate::load::MarkSet<M, crate::load::StrictMark>,
    {
        self.ast.refined();
        let loads = self.loads.mark_set(&crate::load::StrictMark);
        Query {
            ast: self.ast,
            loads: (crate::load::StrictMark, loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Switch strict loading off for the rows (Rails `relation.strict_loading(false)`): each
    /// row comes back not strict, even for a model that is strict by default or after
    /// `.strict_loading()`. What the query preloads keeps the marks it has.
    pub fn strict_loading_off(mut self) -> Query<M, S, (crate::load::LooseMark, L)> {
        self.ast.refined();
        Query {
            ast: self.ast,
            loads: (crate::load::LooseMark, self.loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// The query refuses to run: a strict record read an association it did not preload.
    pub(crate) const fn strict_violation(
        mut self,
        model: &'static str,
        association: &'static str,
        target: &'static str,
    ) -> Self {
        self.ast.strict_violation = Some((model, association, target));
        self
    }

    /// Hand the rows the record they were read through, for the `inverse_of` that names it: the
    /// `human.interests.find(id)` of Rails, whose child answers `child.human` without a statement
    /// (`human.related(Human::interests).with_owner(Interest::human, &human)`). The relation
    /// is the inverse side, `Interest::human`, and it must reach one row. A row whose key names
    /// another record gets that one, in one more read.
    pub fn with_owner<I>(
        self,
        _inverse: I,
        owner: &I::Target,
    ) -> Query<M, S, (crate::load::Seeded<I>, L)>
    where
        I: Relation<Source = M>,
        I::Card: crate::load::SingleCard,
    {
        Query {
            ast: self.ast,
            loads: (crate::load::Seeded::lazy(Some(owner)), self.loads),
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Hand every row a polymorphic reference answered from a record in hand. A
    /// `related(..)` read of an `as =` relation does it by itself (Rails `inverse_of` on a polymorphic
    /// `has_many as:`), so this keeps the query as it is and `note.subject()` is the plain call after
    /// either spelling; it stays so code written for the explicit form compiles.
    #[must_use]
    pub fn with_seeded<F>(self, _seeded: F) -> Self {
        self
    }

    /// Narrow the select list from a scope (Rails `default_scope { select(:author_id) }`, a
    /// relation scope `-> { select(:id, :name) }`): the query stays a query of `M`, so a
    /// scope is still `fn(Query<M>) -> Query<M>`, but it no longer reads whole records.
    /// `all` and `first` report an error; `select` adds to the list, `reselect` replaces it,
    /// `count` counts its column, NULLs left out (`size` counts rows), and a merge or a join ignores it.
    /// <code>[unscope](Self::unscope)(Clause::Select)</code> takes the list off again.
    #[must_use]
    pub fn narrow_select<P, I>(mut self, projection: P) -> Self
    where
        P: Projection<S, I>,
    {
        self.ast.refined();
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        // Rails `select_values.compact_blank`: a blank text selects nothing.
        nodes.retain(|node| !node.is_blank());
        if nodes.is_empty() {
            return self;
        }
        if !self.ast.narrowed {
            self.ast.narrowed_from = std::mem::take(&mut self.ast.columns);
        }
        self.ast.columns.extend(nodes);
        self.ast.narrowed = true;
        self
    }

    /// The select list as Rails' `select_values` reads it: empty for a query that reads whole records, else the list
    /// [`narrow_select`](Self::narrow_select) set.
    #[must_use]
    pub fn select_values(&self) -> Vec<String> {
        if self.ast.narrowed {
            select_names(&self.ast)
        } else {
            Vec::new()
        }
    }

    /// Replace the select list (Rails `reselect`), a scope's included.
    pub fn reselect<P, I>(mut self, projection: P) -> Select<S, P::Output>
    where
        P: Projection<S, I>,
        M: Model,
        L: LoadSet<M>,
    {
        self.ast.refined();
        let mut ast = self.resolved().ast;
        stash_reverse_fallback(crate::facts::facts::<M>(), &mut ast);
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        let read = decoder::<S, I, P>(&nodes);
        if nodes.is_empty() {
            nodes = model_columns(crate::facts::facts::<M>());
        }
        ast.columns = nodes;
        ast.narrowed = false;
        Select {
            ast,
            decode: read,
            _marker: PhantomData,
        }
    }

    /// Select expressions instead of whole rows. A select list a scope narrowed stays, and
    /// these follow it (Rails `PostWithDefaultSelect.select(:title)`: `author_id, title`).
    ///
    /// An `includes(..)` the query refers to by then (`references`) is joined, so a condition on its table
    /// can be answered; nothing is loaded.
    pub fn select<P, I>(self, projection: P) -> Select<S, P::Output>
    where
        P: Projection<S, I>,
        L: LoadSet<M>,
    {
        let mut ast = self.resolved().ast;
        ast.refined();
        stash_reverse_fallback(crate::facts::facts::<M>(), &mut ast);
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        let read = decoder::<S, I, P>(&nodes);
        if ast.narrowed {
            // The scope's columns come first in the row; the projection reads after them.
            let skip = ast.columns.len();
            ast.columns.extend(nodes);
            ast.narrowed = false;
            let inner = read;
            return Select {
                ast,
                decode: std::sync::Arc::new(move |row: &Row, index: &mut usize| {
                    *index += skip;
                    inner(row, index)
                }),
                _marker: PhantomData,
            };
        }
        ast.columns = nodes;
        Select {
            ast,
            decode: read,
            _marker: PhantomData,
        }
    }

    /// The values of columns or expressions, one per matching row, without building records
    /// (Rails `pluck`): `Post::query().pluck(Post::title).on(&db)` is `Vec<String>`, a tuple
    /// reads several. The query's order, limit and grouping stay.
    ///
    /// As in Rails, relations of `includes` and `eager_load` are read through a `LEFT JOIN`, so
    /// `Post::query().includes(Post::comments).pluck(Post::title)` has a title for each comment (and one for a post
    /// without comments); a limit counts the posts. `preload` and [`select`](Self::select) join nothing.
    pub async fn pluck<P, I, E>(mut self, projection: P, db: &E) -> Result<Vec<P::Output>>
    where
        L: LoadSet<M>,
        P: Projection<S, I>,
        E: Executor,
    {
        // The association's own values, not a query built on it: a strict record refuses.
        let mark = self.ast.strict_violation;
        join_loads::<M, L>(&mut self.ast, &mut self.loads);
        if !self.window_joined(db).await? {
            return Ok(Vec::new());
        }
        let mut select = self.select(projection);
        select.ast.strict_violation = mark;
        select.read(false, db).await
    }

    /// The values of the first matching row, or `None` (Rails `pick`, which is
    /// `limit(1).pluck(..).first`): `LIMIT 1` and no order added, so without an order of its
    /// own the row is whichever the database returns.
    pub async fn pick<P, I, E>(mut self, projection: P, db: &E) -> Result<Option<P::Output>>
    where
        L: LoadSet<M>,
        P: Projection<S, I>,
        E: Executor,
    {
        let mark = self.ast.strict_violation;
        join_loads::<M, L>(&mut self.ast, &mut self.loads);
        if self.loads.eager_many() {
            self.ast.cap(1);
            return Ok(self.__in_pluck(projection, db).await?.into_iter().next());
        }
        let mut select = self.select(projection);
        select.ast.strict_violation = mark;
        select.ast.cap_rows(1);
        Ok(select.read(false, db).await?.into_iter().next())
    }

    /// The rows of the model alone, each once, whatever the query loads.
    async fn parents<E: Executor>(self, db: &E) -> Result<Vec<M>>
    where
        L: LoadSet<M>,
    {
        let mut this = self.resolved();
        if !this.window_joined(db).await? {
            return Ok(Vec::new());
        }
        fetch_models::<M, E>(this.ast, db).await
    }

    /// [`window_to_parents`](Self::window_to_parents) for a query that reads values: only its loaded relations count, and a
    /// grouped query keeps its limit (Rails `apply_join_dependency(eager_loading: group_values.empty?)`).
    async fn window_joined<E: Executor>(&mut self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        if self.loads.eager_columns().is_empty() || !self.ast.group_by.is_empty() {
            return Ok(true);
        }
        self.window_to_parents(db).await
    }

    /// Select the columns and expressions a `#[projection(M)]` struct declares, and read each row
    /// into it (Rails `select(:a, :b)`, as a type of its own):
    /// `Book::query().select_as::<BookLine>().all().on(&db)`.
    pub fn select_as<T: ProjectionOf<M>>(self) -> Select<S, T>
    where
        L: LoadSet<M>,
    {
        self.select::<AsProjection<M, T>, ByProjection>(AsProjection(PhantomData))
    }
    /// `GROUP BY` on a query that still reads whole records, with its loads (Rails
    /// `Developer.includes(projects: :developers).group("developers.id, ..")`). Each call adds
    /// its keys after the earlier ones, so a grouping wider than one tuple is several calls;
    /// group by every column the statement reads, as PostgreSQL requires.
    #[must_use]
    pub fn group_records<G, I>(mut self, keys: G) -> Self
    where
        G: Projection<S, I>,
    {
        self.ast.refined();
        let mut nodes = Vec::new();
        keys.nodes(&mut nodes);
        // Rails `group_values.compact_blank`.
        nodes.retain(|node| !node.is_blank());
        self.ast.group_by.extend(nodes);
        self
    }

    /// `GROUP BY` one expression or a tuple of expressions.
    // The type does not check that every selected plain column is grouped: the database
    // reports it.
    pub fn group<G, I>(mut self, keys: G) -> Grouped<S, M, G::Output>
    where
        L: LoadSet<M>,
        G: Projection<S, I>,
    {
        self = self.resolved();
        if self.loads.may_join() {
            let mut joined = self.ast.clone();
            self.loads.join_values(&mut joined, None);
            let added = joined.joins.split_off(self.ast.joins.len());
            self.ast.value_joins = Some(Box::new((added, joined.invalid)));
        }
        let mut ast = self.ast;
        ast.refined();
        let mut nodes = Vec::new();
        keys.nodes(&mut nodes);
        let read = decoder::<S, I, G>(&nodes);
        ast.group_by.clone_from(&nodes);
        Grouped {
            ast,
            key: nodes,
            decode_key: read,
            _marker: PhantomData,
        }
    }

    /// `GROUP BY` the foreign key of a `belongs_to` and answer the *associated records* with
    /// their counts (Rails `Model.group(:association).count`): one grouped `COUNT(*)`, then
    /// the records the keys name, in the order of the groups. A composite foreign key groups
    /// by each of its columns. The relation's key must be the target's key (a `belongs_to`
    /// with `primary_key = ..` pointing elsewhere is not supported). A group whose key is NULL
    /// or names no record is under `None`, as Rails answers it under `nil`; keys that name no
    /// record are a group each, where Rails' hash keeps the count of the last one only.
    #[allow(
        clippy::no_effect_underscore_binding,
        clippy::used_underscore_binding,
        reason = "`_relation`/`_column` is a type witness, never read"
    )]
    pub async fn group_by_relation<R, E>(
        self,
        _relation: R,
        db: &E,
    ) -> Result<Vec<(Option<R::Target>, i64)>>
    where
        R: Relation<Source = M>,
        R::Target: Keyed + Clone,
        M: Model,
        L: LoadSet<M>,
        E: Executor,
    {
        let mut ast = self.resolved().ast;
        let count = counted_per_group(&mut ast, crate::facts::facts::<M>(), db.dialect())?;
        Self::per_target::<R, i64, E>(
            ast,
            vec![count],
            |row, at| Ok(<i64 as SqlType>::decode(row, at)?.unwrap_or(0)),
            db,
        )
        .await
    }

    /// `GROUP BY` the foreign key of a `belongs_to` and answer the *associated records* with an
    /// aggregate of their group (Rails `Model.group(:association).sum(:column)`):
    /// `calculate_by_relation(Account::firm, sum(Account::credit_limit))`, or a tuple of
    /// aggregates. The rest is as [`group_by_relation`](Self::group_by_relation) has it.
    #[allow(
        clippy::no_effect_underscore_binding,
        clippy::used_underscore_binding,
        reason = "`_relation` is a type witness, never read"
    )]
    pub async fn calculate_by_relation<R, P, I, E>(
        mut self,
        _relation: R,
        aggregate: P,
        db: &E,
    ) -> Result<Vec<(Option<R::Target>, P::Output)>>
    where
        R: Relation<Source = M>,
        R::Target: Keyed + Clone,
        M: Model,
        L: LoadSet<M>,
        P: Projection<S, I>,
        E: Executor,
    {
        self = self.resolved();
        join_loads::<M, L>(&mut self.ast, &mut self.loads);
        let mut nodes = Vec::new();
        aggregate.nodes(&mut nodes);
        let read = decoder::<S, I, P>(&nodes);
        Self::per_target::<R, P::Output, E>(self.ast, nodes, |row, at| read(row, &mut { at }), db)
            .await
    }

    /// The groups of `R`'s foreign key, each with its record and what `read` finds in the columns
    /// `values` add, which start at the index it is given.
    async fn per_target<R, T, E>(
        mut ast: SelectAst,
        values: Vec<Node>,
        read: impl Fn(&Row, usize) -> Result<T> + Send,
        db: &E,
    ) -> Result<Vec<(Option<R::Target>, T)>>
    where
        R: Relation<Source = M>,
        R::Target: Keyed + Clone,
        M: Model,
        T: Send,
        E: Executor,
    {
        let hops = R::hops();
        let [hop] = hops.as_slice() else {
            return Err(Error::Unsupported {
                feature: "group_by_relation over a through relation",
                dialect: db.dialect(),
            });
        };
        let mut columns = match hop.source_node(M::TABLE) {
            Node::Row(parts) => parts,
            one => vec![one],
        };
        let width = columns.len();
        ast.group_by.clone_from(&columns);
        columns.extend(values);
        ast.columns = columns;
        let statement =
            crate::render::select(&crate::exec::strict_checked(&ast, db), db.dialect())?;
        let rows = db.__fetch(statement).await?;
        let mut groups: Vec<(Option<Bind>, T)> = Vec::new();
        for row in &rows {
            let key = hop.key.map(|key| key(row, 0)).transpose()?.flatten();
            groups.push((key, read(row, width)?));
        }
        let keys: Vec<Bind> = groups.iter().filter_map(|(key, _)| key.clone()).collect();
        let targets = if keys.is_empty() {
            Vec::new()
        } else {
            let filter =
                crate::load::in_keys(hop.to_node(<R::Target as Model>::TABLE), keys.into_iter());
            Query::<R::Target>::new()
                .filter_node(filter)
                .__in_all(db)
                .await?
        };
        Ok(groups
            .into_iter()
            .map(|(key, value)| {
                let target = key.and_then(|key| targets.iter().find(|t| t.key().to_bind() == key));
                (target.cloned(), value)
            })
            .collect())
    }

    /// Apply a query scope, a function from a query to a query (Rails `relation.scope_name`):
    /// `Book::filter(..).scope(Book::recent)` is `Book::recent(Book::filter(..))`, read left to
    /// right.
    #[must_use]
    pub fn scope(mut self, scope: impl FnOnce(Self) -> Self) -> Self {
        self.ast.refined();
        scope(self)
    }

    /// At most `n` rows for each value of `partition`, the first `n` in `order`
    /// (Active Record has no counterpart): the query's rows are numbered
    /// `ROW_NUMBER() OVER (PARTITION BY partition ORDER BY order)` in a derived table named for
    /// the model, so the rows keep the model's own columns, and the numbers `<= n` are kept.
    /// The result is ordered by `partition`, then by `order`. Call it after the filters and
    /// joins; an `order` or `limit` set earlier applies inside the derived table.
    ///
    /// ```
    /// # use loco_orm::prelude::*; #[model] struct Like { id: Id<Like>, post_id: i64, created_at: Timestamp }
    /// # fn main() {} async fn run(post_ids: [i64; 3], db: &Db) -> Result<()> {
    /// // The three newest likes of each of three posts, newest first.
    /// Like::filter(Like::post_id.in_list(post_ids))
    ///     .limit_per(Like::post_id, (Like::created_at.desc(), Like::id.desc()), 3)
    ///     .all().on(db)
    ///     .await?;
    /// # Ok(()) }
    /// ```
    #[must_use]
    pub fn limit_per<P, O, I, J>(self, partition: P, order: O, n: u64) -> Self
    where
        P: Projection<S, I>,
        O: IntoOrder<S, J>,
    {
        use crate::ast::{Func, WindowAst};
        const NUMBER: &str = "__rn";
        let mut window = WindowAst {
            partition: Vec::new(),
            order: Vec::new(),
            frame: None,
            named: None,
        };
        partition.nodes(&mut window.partition);
        order.into_orders(&mut window.order);
        let mut outer_order: Vec<OrderAst> = window
            .partition
            .iter()
            .cloned()
            .map(|expr| OrderAst {
                expr,
                desc: false,
                nulls: None,
                bare: false,
            })
            .collect();
        outer_order.extend(window.order.iter().cloned());
        let mut inner = self.ast;
        inner.columns.push(Node::Aliased(
            Box::new(Node::Over {
                func: Box::new(Node::Func(Func::RowNumber, Vec::new())),
                window: Box::new(window),
            }),
            NUMBER,
        ));
        let mut ast = SelectAst::new(M::TABLE, model_columns(crate::facts::facts::<M>()));
        ast.model = Some(M::NAME);
        ast.from = Some(Box::new(inner));
        ast.and_filter(Node::AliasRef(NUMBER).binary(
            BinOp::Le,
            Node::Bind(Bind::I64(i64::try_from(n).unwrap_or(i64::MAX))),
        ));
        ast.order = outer_order;
        Self {
            ast,
            loads: self.loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// Read the rows of this query from another query of the same model instead of its table
    /// (Rails `Model.from(relation, Model.quoted_table_name)`): the derived table is
    /// aliased as the model's table, so the conditions, joins and projection of this query
    /// still name `table.column`. An `includes(..)` of `inner` that `inner` refers to is joined there.
    #[must_use]
    pub fn from_query<S2, L2: LoadSet<M>>(mut self, inner: Query<M, S2, L2>) -> Self {
        self.ast.refined();
        self.ast.from = Some(Box::new(inner.resolved().ast));
        self
    }

    /// The database's plan for this query (Rails `relation.explain`): `EXPLAIN for: <sql>
    /// [[bind, value], ..]` and a newline, then the plan the database gives for the statement
    /// the query sends. SQLite answers `EXPLAIN QUERY PLAN` (`id|parent|notused|detail` per
    /// row); PostgreSQL answers `EXPLAIN` (`QUERY PLAN`, then one line per plan row). The
    /// binds are named by position (`$1`, `$2`, ..): a bound value carries no column name.
    pub async fn explain<E: Executor>(self, db: &E) -> Result<String>
    where
        L: LoadSet<M>,
    {
        self.__in_explain_with(db, &crate::exec::ExplainOptions::new())
            .await
    }

    /// [`explain`](Self::explain) with options, Rails' `relation.explain(:analyze, :buffers)`:
    /// `EXPLAIN (ANALYZE, BUFFERS) <sql>` on PostgreSQL. SQLite ignores the options, as Rails'
    /// SQLite adapter does. `ANALYZE` runs the statement.
    pub async fn explain_with<E: Executor>(
        self,
        db: &E,
        options: &crate::exec::ExplainOptions,
    ) -> Result<String>
    where
        L: LoadSet<M>,
    {
        explain_ast(&self.sent(), db, options).await
    }

    /// Do not answer this query, or the relations it loads, from a query cache, and do not
    /// remember them (Rails' `skip_query_cache!`). Without a cache it changes nothing.
    pub const fn skip_query_cache(mut self) -> Self {
        self.ast.skip_cache = true;
        self
    }

    /// Whether [`skip_query_cache`](Self::skip_query_cache) was applied (Rails'
    /// `skip_query_cache_value`).
    #[must_use]
    pub const fn skips_query_cache(&self) -> bool {
        self.ast.skip_cache
    }

    /// The matching rows.
    pub async fn all<E: Executor>(mut self, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        self = self.resolved();
        self.loads.read_all(self.ast, db).await
    }

    /// [`all`](Self::all) for a query that loads relations.
    async fn all_loaded<E: Executor>(self, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        let extra = self.loads.eager_columns();
        if !extra.is_empty() {
            let rows = self
                .all_joined(extra, Vec::new(), &|_, _| Ok(()), db)
                .await?;
            return Ok(rows.into_iter().map(|(out, ())| out).collect());
        }
        let skip = self.ast.skip_cache;
        let models = fetch_models::<M, E>(self.ast, db).await?;
        let values = if skip {
            self.loads
                .load_together(&models, &crate::exec::Skipping(crate::exec::By::Ref(db)))
                .await?
        } else {
            self.loads.load_together(&models, db).await?
        };
        Ok(models
            .into_iter()
            .zip(values)
            .map(|(m, v)| L::wrap(m, v))
            .collect())
    }

    /// Load this query's `includes(..)` relations for rows already in hand (Rails
    /// `Preloader.new(records: rows, associations: ..).call`): the query's own
    /// conditions are not run, one statement per relation reads the rows' targets, and the
    /// rows come back wrapped with them, in the order given.
    pub async fn preload_onto<E: Executor>(self, rows: Vec<M>, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        let values = self.loads.load_together(&rows, db).await?;
        Ok(rows
            .into_iter()
            .zip(values)
            .map(|(m, v)| L::wrap(m, v))
            .collect())
    }

    /// Under a `limit` or `offset` over joined rows, narrow the statement to the parents the
    /// window picks. `false` when the window picks none (no rows to read).
    async fn window_to_parents<E: Executor>(&mut self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        if (self.ast.limit.is_some() || self.ast.offset.is_some())
            && (self.loads.eager_many() || self.ast.joins_collection)
        {
            return window_ids(
                &mut self.ast,
                TargetMeta::of::<M>(),
                &crate::exec::Erased::new(db),
            )
            .await;
        }
        Ok(true)
    }

    /// `all` for a query with `eager_load`s: one statement whose rows carry the parent and
    /// the joined targets; a parent that appears on several rows is one record.
    async fn all_joined<E: Executor, T>(
        mut self,
        extra: Vec<Node>,
        lead: Vec<Node>,
        read_lead: &(dyn Fn(&Row, &mut usize) -> Result<T> + Sync),
        db: &E,
    ) -> Result<Vec<(L::Output, T)>>
    where
        L: LoadSet<M>,
    {
        let lead_len = lead.len();
        disabled::resolve(&mut self.ast, db, disabled::Window::Ordered).await?;
        if self.ast.is_empty_set() {
            return Ok(Vec::new());
        }
        if !self.window_to_parents(db).await? {
            return Ok(Vec::new());
        }
        let rows = fetch_joined(
            &mut self.ast,
            lead,
            extra,
            TargetMeta::of::<M>(),
            M::NAME,
            &crate::exec::Erased::new(db),
        )
        .await?;
        let (parents, groups) = group_parents::<M>(&rows, lead_len)?;
        let values = self
            .loads
            .load_rows(&parents, &groups, &rows, lead_len + M::COLUMNS.len(), db)
            .await?;
        let mut out = Vec::with_capacity(parents.len());
        for ((m, v), group) in parents.into_iter().zip(values).zip(&groups) {
            let first = group.first().and_then(|i| rows.get(*i));
            let read = match first {
                Some(row) => read_lead(row, &mut 0)?,
                None => return Err(Error::decode(0, "a joined parent has no row")),
            };
            out.push((L::wrap(m, v), read));
        }
        Ok(out)
    }

    /// `all` with an extra projection read beside each record (Rails `Post.select("posts.id * 1.1
    /// AS foo").eager_load(:comments)`, where each record carries the extra attribute): the
    /// projection leads the select list, the records and their `eager_load`ed targets follow, and
    /// each result is the loaded record with the projected value of its first row. Needs an
    /// `eager_load` (the joined statement is the one that carries both).
    pub async fn all_with<P, I, E>(
        mut self,
        projection: P,
        db: &E,
    ) -> Result<Vec<(L::Output, P::Output)>>
    where
        L: LoadSet<M>,
        P: Projection<S, I>,
        E: Executor,
    {
        self = self.resolved();
        let extra = self.loads.eager_columns();
        let mut lead = Vec::new();
        projection.nodes(&mut lead);
        let read = decoder::<S, I, P>(&lead);
        self.all_joined(extra, lead, &*read, db).await
    }

    /// `LEFT JOIN` the target of a relation and read it from the same statement, so the
    /// result carries the accessor with no further statement (Rails' `eager_load`). The
    /// target's columns join the scope, nullable, for conditions and order. A parent that
    /// the join repeats is one record. A limit or offset over a `has_many` would cut the
    /// joined rows rather than the parents, so the parents' keys are picked in a subquery first
    /// (grouped by key, in the query's order: an order on a joined column needs `includes`).
    ///
    /// `eager_load(Author::posts.with_deleted())` (or `only_deleted()`) lifts (or flips) the
    /// soft-delete term in the join's `ON`; a `filter` or `order` on the relation
    /// is not a join and is an error here (use `includes`).
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn eager_load<E, I>(mut self, spec: E) -> Query<M, E::Inner, E::Out>
    where
        E: EagerArg<S, L, I>,
    {
        self.ast.refined();
        spec.apply(&mut self.ast);
        let loads = spec.loads(self.loads, &mut self.ast);
        Query {
            ast: self.ast,
            loads,
            create_with: self.create_with,
            _marker: PhantomData,
        }
    }

    /// The first row; in primary-key order when the query has no order. A model with no
    /// key and no `implicit_order_column` has no such order and is not [`Ordered`]: Rails raises
    /// `MissingRequiredOrderError` at run time, here the call does not compile. Read such a
    /// model with [`Query::first_in_order`].
    pub async fn first<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.first_unchecked(db).await
    }

    pub(crate) async fn first_unchecked<E: Executor>(mut self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        default_order(crate::facts::facts::<M>(), &mut self.ast);
        self.ast.cap(1);
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// The first row in the given order, after the query's own order terms. The form of
    /// `first` for a model with no key (`primary_key = none`, a view): the order is an argument,
    /// so the query is never unordered.
    pub async fn first_in_order<O, I, E>(self, order: O, db: &E) -> Result<Option<L::Output>>
    where
        O: IntoOrder<S, I>,
        E: Executor,
        L: LoadSet<M>,
    {
        self.order(order).first_unchecked(db).await
    }

    /// The last row in the given order (see [`Query::first_in_order`]): the order read
    /// backwards, NULL placement included.
    pub async fn last_in_order<O, I, E>(self, order: O, db: &E) -> Result<Option<L::Output>>
    where
        O: IntoOrder<S, I>,
        E: Executor,
        L: LoadSet<M>,
    {
        self.order(order).last_unchecked(db).await
    }

    /// The last row: the first one with every ordering term reversed, NULL placement included. A
    /// limit or offset is applied first, so this is the last row of that window.
    pub async fn last<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.last_unchecked(db).await
    }

    pub(crate) async fn last_unchecked<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        Ok(self.last_n_unchecked(1, db).await?.pop())
    }

    /// The first `n` rows, in primary-key order when the query has no order
    /// (`first(n)`). An existing limit is the upper bound.
    pub async fn first_n<E: Executor>(mut self, n: u64, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        default_order(crate::facts::facts::<M>(), &mut self.ast);
        self.ast.cap(n);
        self.__in_all(db).await
    }

    /// The last `n` rows, in the order the query returns them (`last(n)`): read
    /// backwards with a `LIMIT`, then put back in order. A limit or offset is applied
    /// first, so these are the last rows of that window.
    pub async fn last_n<E: Executor>(self, n: u64, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.last_n_unchecked(n, db).await
    }

    pub(crate) async fn last_n_unchecked<E: Executor>(
        mut self,
        n: u64,
        db: &E,
    ) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        default_order(crate::facts::facts::<M>(), &mut self.ast);
        self.ast = reversed_window(crate::facts::facts::<M>(), self.ast, n, 0);
        let mut rows = self.__in_all(db).await?;
        rows.reverse();
        Ok(rows)
    }

    /// The row at `index` (0 is `first`), in primary-key order when the query has no order: Rails'
    /// `second`, `third`, `fourth` and `fifth` are `nth(1)` to `nth(4)`. An existing offset is
    /// counted from, an existing limit is the window the row is counted in.
    pub async fn nth<E: Executor>(self, index: u64, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.nth_unchecked(index, db).await
    }

    pub(crate) async fn nth_unchecked<E: Executor>(
        mut self,
        index: u64,
        db: &E,
    ) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
    {
        default_order(crate::facts::facts::<M>(), &mut self.ast);
        // A limit is the window the row is counted in: past its end there is no row.
        if self.ast.limit.is_some_and(|limit| limit <= index) {
            return Ok(None);
        }
        self.ast.offset = Some(self.ast.offset.unwrap_or(0).saturating_add(index));
        self.ast.limit = Some(1);
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// The row `index` places from the end (0 is `last`): Rails' `second_to_last` is
    /// `nth_last(1)` and `third_to_last` is `nth_last(2)`.
    pub async fn nth_last<E: Executor>(mut self, index: u64, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        default_order(crate::facts::facts::<M>(), &mut self.ast);
        self.ast = reversed_window(crate::facts::facts::<M>(), self.ast, 1, index);
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// The second row (Rails `second`): [`nth(1)`](Self::nth).
    pub async fn second<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth(1, db).await
    }

    /// The third row (Rails `third`): [`nth(2)`](Self::nth).
    pub async fn third<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth(2, db).await
    }

    /// The fourth row (Rails `fourth`): [`nth(3)`](Self::nth).
    pub async fn fourth<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth(3, db).await
    }

    /// The fifth row (Rails `fifth`): [`nth(4)`](Self::nth).
    pub async fn fifth<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth(4, db).await
    }

    /// The row before the last (Rails `second_to_last`): [`nth_last(1)`](Self::nth_last).
    pub async fn second_to_last<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth_last(1, db).await
    }

    /// The row two before the last (Rails `third_to_last`): [`nth_last(2)`](Self::nth_last).
    pub async fn third_to_last<E: Executor>(self, db: &E) -> Result<Option<L::Output>>
    where
        L: LoadSet<M>,
        M: Ordered,
    {
        self.__in_nth_last(2, db).await
    }

    /// Any `n` rows, with no ordering added (Rails `take(n)`): `LIMIT n`, where
    /// [`first_n`](Self::first_n) adds `ORDER BY` the primary key. As in Rails
    /// (`limit(n).to_a`), `n` replaces any limit already on the query; an offset stays.
    pub async fn take_n<E: Executor>(mut self, n: u64, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.ast.limit = Some(n);
        self.__in_all(db).await
    }

    /// Any one row matching a condition, with no ordering added (Rails `find_by` is
    /// `where(..).take`): `LIMIT 1`, where `first` adds `ORDER BY` the primary key. The
    /// query's own order stays.
    pub async fn find_by<C, I, E>(self, condition: C, db: &E) -> Result<Option<L::Output>>
    where
        C: IntoCond<S, I>,
        E: Executor,
        L: LoadSet<M>,
    {
        let mut query = self.filter(condition);
        // Rails `record.assoc.find_by(..)` reads one row of a strict record's association.
        query.ast.strict_violation = None;
        query.__in_take(db).await
    }

    /// The query [`find_by`](Self::find_by) reads one row of, or `None` when `condition` names no
    /// record: every row passes it.
    pub(crate) fn identified_by<C, I>(self, condition: C) -> Option<Self>
    where
        C: IntoCond<S, I>,
    {
        let (node, lifts) = condition.into_cond_parts();
        if lifts.is_empty() && !node.narrows() {
            return None;
        }
        let mut query = self;
        query.ast.refined();
        and_cond(&mut query.ast, node, lifts);
        query.ast.strict_violation = None;
        Some(query)
    }

    /// Exactly one row (Rails `sole`): `Error::NotFound` for none, `Error::MultipleRows`
    /// (`SoleRecordExceeded`) for more.
    pub async fn sole<E: Executor>(mut self, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let asked = self.ast.clone();
        self.ast.cap(2);
        let mut rows = self.__in_all(db).await?;
        match rows.len() {
            0 => Err(Error::not_found_where(
                M::NAME,
                conditions_text_of(&asked, db),
            )),
            1 => rows.pop().ok_or(Error::not_found(M::NAME)),
            _ => Err(Error::MultipleRows {
                model: M::NAME,
                query: Asked::new::<M>(asked),
            }),
        }
    }

    /// The one row matching a condition (Rails `find_sole_by`): `Error::NotFound` for none,
    /// `Error::MultipleRows` for more.
    pub async fn find_sole_by<C, I, E>(self, condition: C, db: &E) -> Result<L::Output>
    where
        C: IntoCond<S, I>,
        E: Executor,
        L: LoadSet<M>,
    {
        self.filter(condition).__in_sole(db).await
    }

    /// The number of matching rows. A distinct query, or one that eager-loads a `has_many`
    /// (its join repeats each parent), counts distinct primary keys: `COUNT(DISTINCT t.id)`. A
    /// select list a scope narrowed to one column counts that column, its NULLs left out.
    pub async fn count<E: Executor>(self, db: &E) -> Result<i64>
    where
        L: LoadSet<M>,
    {
        count_records(self.resolved().ast, (M::TABLE, M::COLUMNS), db).await
    }

    /// Whether any row matches.
    pub async fn exists<E: Executor>(self, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        exists_rows::<E>(self.resolved().ast, false, db).await
    }

    /// One page of rows and the total (two statements). Pages start at 1: page 0 is
    /// page 1 and a page size of 0 is 1 (kaminari), never an error. A page past the last one, however
    /// large its number, has no rows and still reports the total.
    pub async fn paginate<E: Executor>(
        mut self,
        page: u64,
        page_size: u64,
        db: &E,
    ) -> Result<Page<L::Output>>
    where
        L: LoadSet<M>,
    {
        self = self.resolved();
        let page = page_window::<E>(
            &mut self.ast,
            crate::facts::facts::<M>(),
            page,
            page_size,
            db,
        )
        .await?;
        let items = if self.ast.offset > Some(MAX_ROW_NUMBER) {
            Vec::new()
        } else {
            self.__in_all(db).await?
        };
        Ok(Page {
            items,
            page: page.page,
            page_size: page.page_size,
            total_items: page.total_items,
            total_pages: page.total_pages,
        })
    }

    /// `SUM(expr)` over the matching rows (Rails `sum(:col)`); zero over no rows, as Rails.
    pub async fn sum<X, I, E>(
        mut self,
        expr: X,
        db: &E,
    ) -> Result<Option<<X::Type as Summable>::Sum>>
    where
        L: LoadSet<M>,
        X: IntoExpr,
        X::Type: Summable,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        // Rails `distinct.sum(:col)` is `SUM(DISTINCT col)`.
        let d = std::mem::take(&mut self.ast.distinct);
        let agg = if d { sum_distinct(expr) } else { sum(expr) };
        let sum = self.aggregate(agg, db).await?;
        Ok(<X::Type as Summable>::read_sum::<X>(
            sum,
            db.dialect() == Dialect::Sqlite,
        ))
    }

    /// `MIN(expr)` over the matching rows (Rails `minimum(:col)`); `None` over no rows.
    pub async fn minimum<X, I, E>(self, expr: X, db: &E) -> Result<Option<X::Type>>
    where
        L: LoadSet<M>,
        X: IntoExpr,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        Ok(self.aggregate(expr::min(expr), db).await?.map(X::post))
    }

    /// `MAX(expr)` over the matching rows (Rails `maximum(:col)`); `None` over no rows.
    pub async fn maximum<X, I, E>(self, expr: X, db: &E) -> Result<Option<X::Type>>
    where
        L: LoadSet<M>,
        X: IntoExpr,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        Ok(self.aggregate(expr::max(expr), db).await?.map(X::post))
    }

    /// `AVG(expr)` over the matching rows as a double (Rails `average(:col)`); `None` over no rows.
    pub async fn average<X, I, E>(mut self, expr: X, db: &E) -> Result<Option<f64>>
    where
        L: LoadSet<M>,
        X: IntoExpr,
        X::Type: Summable,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        // `distinct.average(:col)` is `AVG(DISTINCT col)`.
        let d = std::mem::take(&mut self.ast.distinct);
        self.aggregate(if d { avg_distinct(expr) } else { avg(expr) }, db)
            .await
    }

    /// Any one aggregate over the matching rows (Rails `calculate(:sum, :votes)`):
    /// `calculate(sum(Post::votes)).on(&db)`, `calculate(count()).on(&db)`. The order goes, a limit
    /// or offset bounds the single aggregate row as in Rails, and a query that can match no
    /// row sends no statement and is `None`.
    pub async fn calculate<Sc, T, N, I, E>(
        self,
        aggregate: Expr<crate::scope::Agg<Sc>, T, N>,
        db: &E,
    ) -> Result<Option<T>>
    where
        L: LoadSet<M>,
        Sc: Within<S, I>,
        T: SqlType,
        N: crate::types::Nullability,
        E: Executor,
    {
        // Read as nullable whatever the aggregate's own nullability: an empty window has no row.
        self.aggregate::<Sc, T, I, E>(Expr::from_node(aggregate.into_node()), db)
            .await
    }

    /// One aggregate over the whole query: the order goes (a grouped database rejects it).
    async fn aggregate<Sc, T, I, E>(
        mut self,
        agg: Expr<crate::scope::Agg<Sc>, T, crate::types::Nullable>,
        db: &E,
    ) -> Result<Option<T>>
    where
        L: LoadSet<M>,
        Sc: Within<S, I>,
        T: SqlType,
        E: Executor,
    {
        // Rails `has_include?`: a calculation on a column joins what the query includes, under a limit for the rows the
        // limit leaves. `COUNT(*)` does not.
        if agg.is_count_star() {
            self = self.resolved();
        } else {
            join_loads::<M, L>(&mut self.ast, &mut self.loads);
        }
        if !self.window_joined(db).await? {
            return Ok(None);
        }
        // One aggregate over the matching rows: a limit, offset or order would change
        // which rows (or break the statement on a grouped database).
        self.ast.order.clear();
        self.ast.strict_violation = None;
        // Rails keeps the limit and offset on the statement, where they bound the single
        // aggregate row: `limit(0)` and any offset leave no row, a larger limit all of them
        // (`SELECT SUM(x) FROM t LIMIT 0` / `OFFSET 1`, calculations.rb `execute_simple_calculation`).
        let no_row = self.ast.limit == Some(0) || self.ast.offset.is_some_and(|o| o > 0);
        self.ast.limit = None;
        self.ast.offset = None;
        if no_row {
            return Ok(None);
        }
        // Rails `calculate` over a relation that matches nothing sends no statement.
        if self.ast.is_empty_set() {
            return Ok(None);
        }
        let row = self.select((agg,)).__in_first(db).await?;
        Ok(row.and_then(|(value,)| value))
    }
}

/// Bulk writes: only a model that can be written (not a `#[model(view)]`).
#[loco_orm_macros::terminals]
impl<M: Writable, S, L> Query<M, S, L> {
    /// A changeset for every matching row (`UPDATE … WHERE`).
    pub fn change(self) -> M::Changes<ManyRows>
    where
        L: LoadSet<M>,
    {
        Changes::for_query(self.resolved().ast).into()
    }

    /// Say that a following `delete_all` or `update_all` means every row. Without
    /// it, a bulk write on a query with no filter is `Error::UnfilteredWrite`.
    pub const fn all_rows(mut self) -> Self {
        self.ast.all_rows = true;
        self
    }

    /// Delete every matching row and return how many were deleted.
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        L: LoadSet<M>,
        E: Executor + Suits<M::Write>,
    {
        crate::write::delete_matching::<M, E>(self.resolved().ast, db).await
    }

    /// Delete the rows matching a condition in one statement, without loading them or running
    /// hooks (Rails `delete_by`): `filter(condition).delete_all().on(&db)`. An `Option` that is
    /// `None` is no condition: every row of the query goes, as for Rails `delete_by(nil)`.
    pub async fn delete_by<C, I, E>(self, condition: C, db: &E) -> Result<u64>
    where
        L: LoadSet<M>,
        C: IntoCond<S, I>,
        E: Executor + Suits<M::Write>,
    {
        self.filter(condition).__in_delete_all(db).await
    }
}

/// Record-by-record deletes: each row is loaded and goes through its own `destroy`.
#[loco_orm_macros::terminals]
impl<M: crate::model::Record + Writable, S, L> Query<M, S, L> {
    /// Load the matching rows and delete each through its own [`destroy`](crate::model::Record::destroy), hooks
    /// and `dependent:` relations included (Rails `destroy_all`). Answers the records that were
    /// deleted; a row a `before_destroy` hook aborts stays and is left out (Rails returns it too,
    /// unfrozen). Preloads on the query are not read.
    pub async fn destroy_all<E>(self, db: &E) -> Result<Vec<M>>
    where
        L: LoadSet<M>,
        E: Executor + Suits<M::Write>,
    {
        let rows = self.parents(db).await?;
        let mut destroyed = Vec::with_capacity(rows.len());
        for row in rows {
            // A row the destroy of an earlier one took with it counts as destroyed, as in Rails.
            match crate::write::delete_record(&row, db).await {
                Ok(()) => destroyed.push(row),
                // `throw :abort` in `before_destroy`: the row stays.
                Err(Error::Aborted { .. } | Error::NotDestroyed { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(destroyed)
    }

    /// [`destroy_all`](Self::destroy_all) of the rows matching a condition (Rails `destroy_by`).
    /// An `Option` that is `None` is no condition: every row of the query goes, as for Rails
    /// `destroy_by(nil)`.
    pub async fn destroy_by<C, I, E>(self, condition: C, db: &E) -> Result<Vec<M>>
    where
        L: LoadSet<M>,
        C: IntoCond<S, I>,
        E: Executor + Suits<M::Write>,
    {
        self.filter(condition).__in_destroy_all(db).await
    }
}

/// The walk of [`Query::find_in_batches`] and [`Query::find_each`]: each batch with the values
/// its loads read.
struct LoadedWalk<M: Keyed, S, L> {
    walk: batches::Walk<M, S, (), batches::PrimaryKey>,
    loads: L,
    /// A joined load reads the batch's rows again, through the batch's relation.
    eager: bool,
}

impl<M: Keyed, S, L: LoadSet<M>> Query<M, S, L> {
    async fn walk_loaded<E: Executor>(self, db: &E) -> Result<LoadedWalk<M, S, L>> {
        let this = self.resolved();
        let eager = !this.loads.eager_columns().is_empty();
        let query = Query::<M, S, ()> {
            ast: this.ast,
            loads: (),
            create_with: Vec::new(),
            _marker: PhantomData,
        };
        Ok(LoadedWalk {
            walk: query.in_batches().load(!eager).walk(db).await?,
            loads: this.loads,
            eager,
        })
    }
}

impl<M: Keyed, S, L: LoadSet<M>> LoadedWalk<M, S, L> {
    async fn next<E: Executor>(&mut self, db: &E) -> Result<Option<Vec<L::Output>>> {
        let Some(batch) = self.walk.next(db).await? else {
            return Ok(None);
        };
        if self.eager {
            let mut relation = Query::<M, S, L> {
                ast: batch.relation().ast,
                loads: self.loads.clone(),
                create_with: Vec::new(),
                _marker: PhantomData,
            };
            // The batch is handed over in key order, as the walk reads it.
            default_order(crate::facts::facts::<M>(), &mut relation.ast);
            return relation.__in_all(db).await.map(Some);
        }
        let rows = batch.__in_all(db).await?;
        let values = self.loads.load_together(&rows, db).await?;
        Ok(Some(
            rows.into_iter()
                .zip(values)
                .map(|(m, v)| L::wrap(m, v))
                .collect(),
        ))
    }
}

#[loco_orm_macros::terminals]
impl<M: Keyed, S, L> Query<M, S, L> {
    /// Hand the matching rows to `each` in batches of `size`, in key order
    /// (Rails `find_in_batches`, which is `in_batches(load: true)`): every batch is its own
    /// `SELECT .. WHERE <past the last key> ORDER BY key LIMIT size`, the cursor condition of a
    /// composite key being Rails' `a > ? OR a = ? AND b > ?`. The query's own order is ignored
    /// (with a warning, or an error when the `Db` has `set_error_on_ignored_order(true)`). A
    /// limit on the query bounds the total. The relations the query loads (`includes`, `eager_load`)
    /// are loaded for each batch, as Rails' `includes(..).find_in_batches` does, and the batch
    /// holds the loaded values (`L::Output`: the plain model when nothing is loaded). Answers how
    /// many batches ran. A closure that changes a local variable is written as for
    /// [`find_each`](Self::find_each).
    pub async fn find_in_batches<Fut, E>(
        self,
        db: &E,
        mut each: impl FnMut(Vec<L::Output>) -> Fut,
    ) -> Result<u64>
    where
        Fut: Future<Output = Result<()>>,
        E: Executor,
        L: LoadSet<M>,
    {
        let mut walk = self.walk_loaded(db).await?;
        let mut batches = 0;
        while let Some(rows) = walk.next(db).await? {
            batches += 1;
            crate::exec::in_caller(|| each(rows)).await?;
        }
        Ok(batches)
    }

    /// [`find_in_batches`](Self::find_in_batches), one row at a time (Rails `find_each`).
    /// Answers how many rows were handed over.
    ///
    /// `each` may read what is around it. To change a local variable, do it before the future:
    /// `|row| { total += row.n; async { Ok(()) } }`.
    pub async fn find_each<Fut, E>(
        self,
        db: &E,
        mut each: impl FnMut(L::Output) -> Fut,
    ) -> Result<u64>
    where
        Fut: Future<Output = Result<()>>,
        E: Executor,
        L: LoadSet<M>,
    {
        let mut walk = self.walk_loaded(db).await?;
        let mut n = 0;
        while let Some(rows) = walk.next(db).await? {
            // One scope for the whole batch, not one per row.
            crate::exec::in_caller(|| async {
                for row in rows {
                    each(row).await?;
                    n += 1;
                }
                Ok::<_, Error>(())
            })
            .await?;
        }
        Ok(n)
    }

    /// Only the rows with one of these keys (Rails `where(primary_key => ids)`, and so
    /// `Model.delete(ids)`): `key IN (..)`, or `(a = ? AND b = ?) OR (..)` for a composite key.
    /// No keys match no row.
    #[must_use]
    pub fn filter_keys<K: Into<M::Key>>(mut self, keys: impl IntoIterator<Item = K>) -> Self {
        self.ast.refined();
        let keys: Vec<M::Key> = keys.into_iter().map(Into::into).collect();
        if keys.is_empty() {
            return self.none();
        }
        self.ast.and_filter(crate::model::keys_filter::<M>(&keys));
        self
    }

    /// Leave these rows out (Rails `excluding(*records)` / `without`): `key != ?` for
    /// one, `key NOT IN (..)` for several, `NOT (a = ? AND b = ?)` per record of a composite
    /// key. No records exclude nothing. A loaded query is its rows: pass them.
    #[must_use]
    pub fn excluding<'r>(mut self, records: impl IntoIterator<Item = &'r M>) -> Self
    where
        M: 'r,
    {
        self.ast.refined();
        let keys: Vec<M::Key> = records.into_iter().map(Keyed::key).collect();
        let Some(filter) = crate::model::keys_excluded::<M>(&keys) else {
            return self;
        };
        self.ast.and_filter(filter);
        self
    }

    /// Leave out the rows another query selects, in one statement: `key NOT IN (SELECT key
    /// FROM ..)` (Rails `excluding(query)`).
    #[must_use]
    pub fn excluding_query<S2, L2>(mut self, other: Query<M, S2, L2>) -> Self {
        self.ast.refined();
        let mut inner = other.ast;
        inner.columns = crate::model::key_select_columns::<M>();
        inner.order.clear();
        self.ast.and_filter(Node::InQuery {
            expr: Box::new(crate::model::key_node::<M>()),
            query: Box::new(inner),
            negated: true,
        });
        self
    }

    /// The first row by key order, or `Error::NotFound` (Rails `first!`).
    pub async fn first_or_fail<E: Executor>(self, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let conditions = self.conditions_text(db);
        self.__in_first(db)
            .await?
            .ok_or_else(|| Error::not_found_where(M::NAME, conditions))
    }

    /// The last row by key order, or `Error::NotFound` (Rails `last!`).
    pub async fn last_or_fail<E: Executor>(self, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let conditions = self.conditions_text(db);
        self.__in_last(db)
            .await?
            .ok_or_else(|| Error::not_found_where(M::NAME, conditions))
    }

    /// Any one row, or `Error::NotFound` (Rails `take!`, `find_by!` with a `filter`).
    pub async fn take_or_fail<E: Executor>(self, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let conditions = self.conditions_text(db);
        self.__in_take(db)
            .await?
            .ok_or_else(|| Error::not_found_where(M::NAME, conditions))
    }

    /// The matching row with this key, or `Error::NotFound`.
    pub async fn find<E: Executor>(mut self, key: impl Into<M::Key>, db: &E) -> Result<L::Output>
    where
        L: LoadSet<M>,
    {
        let key: M::Key = key.into();
        let conditions = self.conditions_text(db);
        self.ast.and_filter(crate::model::key_filter::<M>(&key));
        self.ast.cap(1);
        // Rails `record.assoc.find(id)` reads one row of a strict record's association.
        self.ast.strict_violation = None;
        self.__in_all(db)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| crate::model::key_not_found_where::<M>(&[&key], 0, conditions))
    }

    /// The rows with these keys (Rails `find([a, b, c])`). A repeated key counts once and no
    /// keys is no rows (no statement). Without an order the rows come back in the order of `keys`,
    /// `offset` and `limit` slice the keys first; with an order the database's order wins and the
    /// window applies to the statement. A key with no row is `Error::NotFound`.
    pub async fn find_many<E, K, I>(mut self, wanted: I, db: &E) -> Result<Vec<L::Output>>
    where
        E: Executor,
        K: Into<M::Key>,
        I: IntoIterator<Item = K>,
        L: LoadSet<M>,
        L::Output: std::borrow::Borrow<M>,
    {
        use std::borrow::Borrow;
        let mut seen = std::collections::HashSet::new();
        let keys: Vec<M::Key> = wanted
            .into_iter()
            .map(Into::into)
            .filter(|key: &M::Key| seen.insert(key.clone()))
            .collect();
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let conditions = self.conditions_text(db);
        let not_found = |keys: &[M::Key], found| {
            let asked: Vec<&M::Key> = keys.iter().collect();
            crate::model::key_not_found_where::<M>(&asked, found, conditions.clone())
        };
        let in_list = |keys: &[M::Key]| crate::model::keys_filter::<M>(keys);
        if self.ast.order.is_empty() {
            let (offset, limit) = (self.ast.offset.take(), self.ast.limit.take());
            let skip = usize::try_from(offset.unwrap_or(0)).unwrap_or(usize::MAX);
            let take = limit.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
            let keys: Vec<M::Key> = keys.into_iter().skip(skip).take(take).collect();
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let per_statement = crate::model::keys_per_statement::<M>(keys.len());
            let mut rows = Vec::new();
            for chunk in keys.chunks(per_statement) {
                let mut part = self.clone();
                part.ast.and_filter(in_list(chunk));
                rows.append(&mut part.__in_all(db).await?);
            }
            let found = rows.len();
            if found != keys.len() {
                return Err(not_found(&keys, found));
            }
            let mut by_key: HashMap<M::Key, L::Output> = rows
                .into_iter()
                .map(|row| (Borrow::<M>::borrow(&row).key(), row))
                .collect();
            keys.iter()
                .map(|k| by_key.remove(k).ok_or_else(|| not_found(&keys, found)))
                .collect()
        } else {
            let expected = expected_rows(keys.len() as u64, self.ast.offset, self.ast.limit);
            self.ast.and_filter(in_list(&keys));
            let rows = self.__in_all(db).await?;
            if rows.len() as u64 == expected {
                Ok(rows)
            } else {
                Err(not_found(&keys, rows.len()))
            }
        }
    }

    /// Whether the row with this key is among the matching rows (Rails `include?` and
    /// `member?`). A query with a `limit` or `offset` is a page, so the keys of the
    /// page are read and searched; any other query asks the database `exists` for that key.
    pub async fn contains<E: Executor>(mut self, key: impl Into<M::Key>, db: &E) -> Result<bool>
    where
        L: LoadSet<M>,
    {
        let key: M::Key = key.into();
        if self.ast.limit.is_some() || self.ast.offset.is_some() {
            return Ok(self.__in_ids(db).await?.contains(&key));
        }
        self.ast.and_filter(crate::model::key_filter::<M>(&key));
        exists_rows::<E>(self.resolved().ast, false, db).await
    }

    /// The keys of the matching rows. A query with `includes` or `eager_load` returns each key once, as Rails
    /// groups by it; joins alone repeat it.
    pub async fn ids<E: Executor>(mut self, db: &E) -> Result<Vec<M::Key>>
    where
        L: LoadSet<M>,
    {
        let once = self.loads.may_join() || !self.loads.eager_columns().is_empty();
        join_loads::<M, L>(&mut self.ast, &mut self.loads);
        let mut ast = self.ast;
        if ast.disabled.is_some() {
            // A `disable_joins` chain keeps the order of its ids: read the rows, in memory order.
            let rows = fetch_models::<M, E>(ast, db).await?;
            return rows
                .iter()
                .map(|row| {
                    row.__key_bind()
                        .and_then(|(_, bind)| <M::Key as SqlType>::from_bind(&bind))
                        .ok_or_else(|| Error::decode(0, "NULL primary key"))
                })
                .collect();
        }
        if ast.is_empty_set() {
            return Ok(Vec::new());
        }
        // The join repeats each parent: a key is listed once, at its first row, so an order on
        // a joined column still holds (a `DISTINCT` key list cannot order by one on Postgres).
        let dedupe = once || ast.repeated().is_some();
        let cut = ast.limit.is_some() || ast.offset.is_some();
        let own_rows =
            ast.from.is_some() || ast.from_raw.is_some() || ast.joins.iter().any(|join| join.asked);
        if once && cut && ast.repeated().is_none() && own_rows {
            // The query's own source or joins can repeat a record, and a limit counts records.
            ast.group_by = crate::model::key_select_columns::<M>();
        }
        if ast.repeated().is_some()
            && cut
            && !window_ids(
                &mut ast,
                TargetMeta::of::<M>(),
                &crate::exec::Erased::new(db),
            )
            .await?
        {
            return Ok(Vec::new());
        }
        ast.columns = crate::model::key_select_columns::<M>();
        ast.strict_violation = None;
        ast.kind = crate::ast::StatementKind::Ids;
        let statement =
            crate::render::select(&crate::exec::strict_checked(&ast, db), db.dialect())?;
        let rows = db.__fetch(statement).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            match <M::Key as SqlType>::decode(row, 0) {
                Ok(Some(key)) => {
                    if !(dedupe && out.contains(&key)) {
                        out.push(key);
                    }
                }
                Ok(None) => {
                    return Err(
                        Error::decode(0, "NULL primary key").in_column(M::NAME, M::KEY_COLUMNS[0])
                    );
                }
                Err(e) => return Err(e.in_column(M::NAME, M::KEY_COLUMNS[0])),
            }
        }
        Ok(out)
    }
}

/// The rows a relation reaches from the record with key `key`: the target, joined back
/// along the links, filtered on the first link's column.
pub(crate) fn related_query<R: Relation>(key: &R::Key) -> Query<R::Target> {
    let facts = const { crate::load::RelationFacts::of::<R>() };
    Query::from_ast(related_select(facts, key.to_bind(), &(facts.hops)()))
}

/// [`related_query`] over links built once: a default scope is a function, and a read applies it
/// once, however many parts of the statement look at the links.
fn related_select(
    relation: &crate::load::RelationFacts,
    key: Bind,
    hops: &[crate::load::Hop],
) -> SelectAst {
    let target = relation.target;
    if relation.disable_joins {
        return disabled_related_select(target, key, hops);
    }
    let (chain, first) = crate::load::chain_select_hops(hops, target.table, Vec::new());
    let mut ast = SelectAst::new(chain.table, model_columns(target));
    ast.model = Some(target.name);
    ast.joins = chain.joins;
    ast.pending = chain.pending;
    // Rails writes the owner's key first, then the scopes of the links.
    ast.and_filter(crate::load::eq_key(first, key));
    if let Some(scopes) = chain.filter {
        ast.and_filter(scopes);
    }
    crate::load::apply_scope_shape(&mut ast, hops);
    lead_with_default_scope(&mut ast, hops);
    ast
}

/// Rails reads a relation as the target's default scope, then the owner's key, then the link's
/// own scope (`target_scope.merge!(association_scope)`): move the default scope's terms of a
/// one-link relation to the front of the `WHERE`.
pub(crate) fn lead_with_default_scope(ast: &mut SelectAst, hops: &[crate::load::Hop]) {
    let [hop] = hops else { return };
    let Some(lead) = hop.scope.lead.clone() else {
        return;
    };
    let mut rest = ast.filter.take().map(Node::terms).unwrap_or_default();
    let mut front = Vec::new();
    for term in lead.terms() {
        if let Some(at) = rest.iter().position(|t| *t == term) {
            front.push(rest.remove(at));
        }
    }
    front.extend(rest);
    ast.filter = Node::from_terms(front);
}

/// The rows a relation reaches from an owner that is only values (a create shape, Rails'
/// `Cpk::Book.new(id: [1, 10]).chapters`): `owner` holds the columns the first link reads, in link
/// order. A column the draft does not set reaches nothing, as a NULL key does.
pub(crate) fn related_query_of_values<R: Relation>(
    owner: &[(&'static str, Bind)],
) -> Query<R::Target> {
    let query = unsaved_related_query::<R>(owner);
    if R::KIND == "belongs_to" {
        return query;
    }
    // Rails refuses to create through an owner that is not saved, whatever key it was given.
    query.created_via(crate::write::CreateVia::Unsaved {
        model: <R::Source as Model>::NAME,
        association: R::NAME,
    })
}

fn unsaved_related_query<R: Relation>(owner: &[(&'static str, Bind)]) -> Query<R::Target> {
    let hops = R::hops();
    let Some(first) = hops.first() else {
        return Query::<R::Target>::new().none();
    };
    let mut parts = Vec::new();
    for column in first.source_cols() {
        // A column set twice holds the later value.
        match owner.iter().rev().find(|(name, _)| *name == column) {
            Some((_, bind)) if !matches!(bind, Bind::Null(_)) => parts.push(bind.clone()),
            _ => return unowned_related_query::<R>(&hops, owner),
        }
    }
    let bind = if parts.len() == 1 {
        parts.remove(0)
    } else {
        Bind::Row(parts)
    };
    // The link's own key type reads the values back, so a `disable_joins` relation (one statement per
    // link) is read as it is from a record.
    match <R::Key as SqlType>::from_bind(&bind) {
        Some(key) => Query::from_ast(related_select(
            const { crate::load::RelationFacts::of::<R>() },
            key.to_bind(),
            &hops,
        )),
        None => Query::<R::Target>::new().none(),
    }
}

/// The relation of an owner that has no key yet (Rails `Car.new.tires`): the link's column
/// `IS NULL` and `1=0`, so it reads nothing and `to_sql` shows what Rails shows. A composite link
/// binds the columns the draft sets and `IS NULL`s the others (`author_id = 1 AND book_id IS NULL`).
fn unowned_related_query<R: Relation>(
    hops: &[crate::load::Hop],
    owner: &[(&'static str, Bind)],
) -> Query<R::Target> {
    if R::DISABLE_JOINS {
        return Query::<R::Target>::new().none();
    }
    let (chain, first) =
        crate::load::chain_select_hops(hops, <R::Target as Model>::TABLE, Vec::new());
    let mut ast = SelectAst::new(
        chain.table,
        model_columns(crate::facts::facts::<R::Target>()),
    );
    ast.model = Some(<R::Target as Model>::NAME);
    ast.joins = chain.joins;
    ast.pending = chain.pending;
    let names = hops
        .first()
        .map(super::load::Hop::source_cols)
        .unwrap_or_default();
    let items = match first {
        Node::Row(items) if items.len() == names.len() => items,
        Node::Row(_) => return Query::<R::Target>::new().none(),
        one => vec![one],
    };
    let key_terms = items.into_iter().enumerate().map(|(at, item)| {
        match names
            .get(at)
            .and_then(|n| owner.iter().rev().find(|(name, _)| name == n))
        {
            Some((_, bind)) if !matches!(bind, Bind::Null(_)) => {
                item.binary(BinOp::Eq, Node::Bind(bind.clone()))
            }
            _ => Node::IsNull(Box::new(item)),
        }
    });
    if let Some(key) = key_terms.reduce(Node::and) {
        ast.and_filter(key);
    }
    if let Some(scopes) = chain.filter {
        ast.and_filter(scopes);
    }
    crate::load::apply_scope_shape(&mut ast, hops);
    lead_with_default_scope(&mut ast, hops);
    Query {
        ast,
        loads: (),
        create_with: Vec::new(),
        _marker: PhantomData,
    }
    .none()
}

/// A `disable_joins` relation: the target's rows, found by the ids the links before the
/// last produce when the query runs (`query/disabled.rs`).
fn disabled_related_select(
    target: &crate::facts::Facts,
    key: Bind,
    hops: &[crate::load::Hop],
) -> SelectAst {
    let mut disabled = crate::load::disabled_joins(hops, key);
    let mut ast = SelectAst::new(target.table, model_columns(target));
    ast.model = Some(target.name);
    if let Some(last) = disabled.links.last_mut() {
        // The scope's condition is one of the query's own, which `merge`, `rewhere` and `unscope` replace.
        ast.filter = last.filter.take();
        ast.order.clone_from(&last.order);
        ast.distinct = last.distinct;
    }
    ast.pending = hops.iter().find_map(|hop| hop.scope.pending);
    ast.disabled = Some(Box::new(disabled));
    ast
}

/// [`related_query`] for a record in hand: the owner-only parts of the relation's scopes
/// (limit, offset, group, a scope that takes the owner) apply.
#[inline(always)]
pub(crate) fn related_query_of<R: Relation>(owner: &R::Source, key: &R::Key) -> Query<R::Target> {
    let mut query = Query::from_ast(related_select_of(
        const { crate::load::RelationFacts::of::<R>() },
        key.to_bind(),
    ));
    if let Some(merge) = R::LINK_SCOPE_MERGE {
        query = merge(query, owner);
    }
    if let Some(scope) = R::OWNER_SCOPE {
        query = scope(query, owner);
    }
    if const { R::THROUGH || R::LINKS.is_some() } {
        query = query.created_via(crate::write::create_via::<R>(owner, key));
    }
    query
}

/// [`related_query_of`] for an association's own reads and writes, which report the method that
/// ran them and not a read.
pub(crate) fn members_of<R: Relation>(owner: &R::Source, key: &R::Key) -> Query<R::Target> {
    let mut query = related_query_of::<R>(owner, key);
    query.ast.reports.clear();
    query
}

/// What [`related_query_of`] reads before the scopes that take the owner.
fn related_select_of(relation: &crate::load::RelationFacts, key: Bind) -> SelectAst {
    let hops = (relation.hops)();
    let mut ast = related_select(relation, key, &hops);
    if ast.pending == Some(crate::load::OWNER_ONLY) {
        ast.pending = None;
    }
    for hop in &hops {
        ast.limit = hop.scope.limit.or(ast.limit);
        ast.offset = hop.scope.offset.or(ast.offset);
    }
    ast.reports
        .extend(relation.uses(crate::ast::UseContext::Method(crate::ast::MethodKind::Read)));
    ast
}

/// The rows of one owner's read of `R` for a preload of an owner-dependent scope: the
/// relation as `related` reads it, plus the include's own filter and order.
pub(crate) async fn owner_scope_rows<R: Relation, E: Executor>(
    owner: &R::Source,
    key: &R::Key,
    filter: Option<&Node>,
    order: &[OrderAst],
    db: &E,
) -> Result<Vec<R::Target>> {
    let mut query = related_query_of::<R>(owner, key);
    if let Some(filter) = filter {
        query.ast.and_filter(filter.clone());
    }
    query.ast.order.extend(order.iter().cloned());
    query.__in_all(db).await
}

/// The distinct parents of the joined `rows` (by key; a keyless parent is its own), and for each
/// the indexes of the rows that carry it.
fn group_parents<M: Model>(rows: &[Row], lead_len: usize) -> Result<(Vec<M>, Vec<Vec<usize>>)> {
    let mut parents: Vec<M> = Vec::new();
    let mut unkept: Option<M> = None;
    let groups = group_rows(rows, M::COLUMNS, lead_len, &mut |row, step| {
        Ok(match step {
            Step::Read => {
                let parent = M::__from_row(row, lead_len)?;
                let key = parent.__key_bind().map(|(_, bind)| bind);
                unkept = Some(parent);
                key
            }
            Step::KeepRead => {
                // The callbacks of a loaded row run for the parent kept, not for each row.
                parents.extend(unkept.take().inspect(M::__run_found));
                None
            }
            Step::ReadAndKeep => {
                parents.push(M::__found(row, lead_len)?);
                None
            }
        })
    })?;
    Ok((parents, groups))
}

/// What [`group_rows`] asks for a row's parent.
#[derive(Clone, Copy)]
enum Step {
    /// Build it and answer its key.
    Read,
    /// Keep the one built last.
    KeepRead,
    /// Build it and keep it.
    ReadAndKeep,
}

/// The rows of each parent, by index, in the order the parents were first read.
fn group_rows(
    rows: &[Row],
    columns: &[crate::model::ColumnInfo],
    lead_len: usize,
    parent: &mut dyn FnMut(&Row, Step) -> Result<Option<crate::types::Bind>>,
) -> Result<Vec<Vec<usize>>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut keys: Vec<(crate::types::Bind, usize)> = Vec::new();
    // With a single primary-key column, read just that cell and build each parent once, on its
    // first row (Rails' `parents[parent_key] ||= instantiate`). A keyless parent is its own.
    let mut pk = columns.iter().enumerate().filter(|(_, c)| c.primary_key);
    let key_at = match (pk.next(), pk.next()) {
        (Some((at, _)), None) => Some(lead_len + at),
        _ => None,
    };
    for (index, row) in rows.iter().enumerate() {
        let (key, keep) = if let Some(key) = key_at.and_then(|at| row.get_key(at).ok()) {
            (key, Step::ReadAndKeep)
        } else {
            (parent(row, Step::Read)?, Step::KeepRead)
        };
        if let Some(key) = &key
            && let Some((_, slot)) = keys.iter().rev().find(|(k, _)| k == key)
        {
            groups[*slot].push(index);
            continue;
        }
        if let Some(key) = key {
            keys.push((key, groups.len()));
        }
        parent(row, keep)?;
        groups.push(vec![index]);
    }
    Ok(groups)
}

/// Put the window of a page on `ast` and count the rows of the query without it: a page that has
/// no items yet.
async fn page_window<E: Executor>(
    ast: &mut SelectAst,
    model: &crate::facts::Facts,
    page: u64,
    page_size: u64,
    db: &E,
) -> Result<Page<()>> {
    let page = page.max(1);
    let page_size = page_size.clamp(1, MAX_ROW_NUMBER);
    // The page owns limit and offset; the total is of the query without them.
    let mut whole = ast.clone();
    whole.limit = None;
    whole.offset = None;
    let total = count_rows::<E>(whole, db).await?;
    let total_items = u64::try_from(total).unwrap_or(0);
    default_order(model, ast);
    ast.limit = Some(page_size);
    ast.offset = Some((page - 1).saturating_mul(page_size));
    Ok(Page {
        items: Vec::new(),
        page,
        page_size,
        total_items,
        total_pages: total_items.div_ceil(page_size),
    })
}

/// How many rows `total` keys give under the window `offset` and `limit`.
const fn expected_rows(total: u64, offset: Option<u64>, limit: Option<u64>) -> u64 {
    let mut expected = match (limit, offset) {
        (Some(l), _) if total > l => l,
        (_, Some(o)) if total > o => total - o,
        _ => total,
    };
    if let Some(o) = offset
        && total.saturating_sub(o) < expected
    {
        expected = total.saturating_sub(o);
    }
    expected
}

/// A window over joined rows would cut rows, not parents (Rails' `limited_ids_for`): read the
/// distinct parents, with the order's columns beside them, under the window, then narrow the
/// statement to those parents. `false` when the window picks none.
async fn window_ids<E: Executor>(ast: &mut SelectAst, t: TargetMeta, db: &E) -> Result<bool> {
    let keys: Vec<&str> = t
        .columns
        .iter()
        .filter(|c| c.primary_key)
        .map(|c| c.name)
        .collect();
    let [name] = keys[..] else {
        ast.pending =
            Some("`eager_load` of a `has_many` under limit or offset needs a one-column key");
        return Ok(true);
    };
    let key = Node::column(t.table, name);
    // `limited_ids_for`: the key and the order's columns, `DISTINCT` (never the whole row,
    // which a `json` column cannot be compared in).
    let (statement, key_at) = crate::render::limited_ids(ast, key.clone(), db.dialect())?;
    let logical = t.columns.iter().find(|c| c.name == name).map(|c| c.logical);
    let mut ids: Vec<crate::types::Bind> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in db.__fetch(statement).await? {
        if let Some(bind) = logical
            .and_then(|l| key_bind_of(&row, key_at, l).transpose())
            .transpose()?
            && seen.insert(format!("{bind:?}"))
        {
            ids.push(bind);
        }
    }
    if ids.is_empty() {
        return Ok(false);
    }
    ast.limit = None;
    ast.offset = None;
    // One key reads `= ?`, as Rails' array handler writes a single value.
    let condition = if ids.len() == 1 {
        key.binary(BinOp::Eq, Node::Bind(ids.remove(0)))
    } else {
        Node::In {
            expr: Box::new(key),
            list: ids.into_iter().map(Node::Bind).collect(),
            negated: false,
        }
    };
    ast.and_filter(condition);
    Ok(true)
}

/// The first row of each key, `width` columns from `at` on, read by `read`.
fn once_per_key<T>(
    rows: &[Row],
    at: usize,
    width: usize,
    read: impl Fn(&Row) -> Result<T>,
) -> Result<Vec<T>> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let key = (at..at + width)
            .map(|index| row.get_key(index))
            .collect::<Result<Vec<_>>>()?;
        if seen.insert(format!("{key:?}")) {
            out.push(read(row)?);
        }
    }
    Ok(out)
}

/// The joined statement of an `eager_load`: lead columns, the parent's, then `extra`.
async fn fetch_joined<E: Executor>(
    ast: &mut SelectAst,
    lead: Vec<Node>,
    extra: Vec<Node>,
    t: TargetMeta,
    name: &'static str,
    db: &E,
) -> Result<Vec<Row>> {
    ast.eager_lead = lead.len();
    let mut columns = lead;
    columns.extend(t.named_nodes());
    columns.extend(extra);
    ast.columns = columns;
    ast.kind = crate::ast::StatementKind::EagerLoad;
    let statement = crate::render::select(&crate::exec::strict_checked(ast, db), db.dialect())?;
    let rows = db.__fetch(statement).await?;
    db.__instantiated(name, rows.len());
    Ok(rows)
}

/// A key cell of `row` as a bind, by the column's logical type (the window's key read).
fn key_bind_of(
    row: &Row,
    index: usize,
    logical: crate::types::LogicalType,
) -> Result<Option<Bind>> {
    use crate::types::LogicalType as L;
    Ok(match logical {
        L::SmallInt => row.get_i16(index)?.map(Bind::I16),
        L::Integer => row.get_i32(index)?.map(Bind::I32),
        L::BigInt => row.get_i64(index)?.map(Bind::I64),
        L::Text => row.get_string(index)?.map(Bind::Text),
        L::Uuid => row.get_uuid(index)?.map(Bind::Uuid),
        L::Date => row.get_date(index)?.map(Bind::Date),
        L::Decimal => row.get_decimal(index)?.map(Bind::Decimal),
        L::Timestamp => row.get_timestamp(index)?.map(Bind::Timestamp),
        L::NaiveDateTime => row.get_naive_datetime(index)?.map(Bind::NaiveDateTime),
        _ => return Err(Error::Configuration(
            "an `eager_load` window needs an integer, text, uuid, date, decimal or timestamp key"
                .into(),
        )),
    })
}

/// A struct declared with `#[projection(M)]`: the select list it stands for and the way it
/// reads one row of it, by position. `Query::select_as::<T>()` selects it.
#[doc(hidden)]
pub trait ProjectionOf<M>: Sized + Send + 'static {
    /// The select list: one node per field, in field order.
    fn __nodes(out: &mut ProjectionNodes);
    /// Read the fields from `index` on, advancing it.
    fn __decode(row: &Row, index: &mut usize) -> Result<Self>;
}

/// The select list a `#[projection]` struct builds.
#[doc(hidden)]
pub type ProjectionNodes = Vec<Node>;

/// Marks the [`Projection`] impl of a `#[projection]` struct.
#[doc(hidden)]
pub struct ByProjection;

/// A `#[projection(M)]` struct as something [`Query::select`] can take.
#[doc(hidden)]
pub struct AsProjection<M, T>(PhantomData<fn() -> (M, T)>);

impl<S, M, T: ProjectionOf<M>> Projection<S, ByProjection> for AsProjection<M, T> {
    type Output = T;

    fn nodes(self, out: &mut Vec<Node>) {
        T::__nodes(out);
    }

    fn decode(row: &Row, index: &mut usize) -> Result<T> {
        T::__decode(row, index)
    }
}

/// One field of a `#[projection]` struct: the expression's node, pushed (the macro's `__nodes`).
#[doc(hidden)]
pub fn __projection_node<S, I, X: Projection<S, I>>(expr: X, out: &mut ProjectionNodes) {
    expr.nodes(out);
}

/// A `#[select(expr)]` field of a `#[projection]` struct: the expression is selected under the
/// field's name (Rails `select("COUNT(*) AS total_posts")`: the record's attribute is
/// `total_posts`, and `having("total_posts > 2")` can name it). A column read under its own name,
/// or an expression already aliased, is left as it is.
#[doc(hidden)]
pub fn __projection_node_named<S, I, X: Projection<S, I>>(
    expr: X,
    name: &'static str,
    out: &mut ProjectionNodes,
) {
    let mut nodes = Vec::new();
    expr.nodes(&mut nodes);
    if let [node] = nodes.as_slice() {
        let keep = match node {
            Node::Aliased(..) => true,
            Node::Column { column, .. } => *column == name,
            _ => false,
        };
        if !keep {
            out.push(Node::Aliased(Box::new(node.clone()), name));
            return;
        }
    }
    out.extend(nodes);
}

/// One field of a `#[projection]` struct, read at the expression's own type (the macro's
/// `__decode`); the struct's field type must equal it.
#[doc(hidden)]
pub fn __projection_read<S, I, X: Projection<S, I>>(
    _expr: X,
    row: &Row,
    index: &mut usize,
) -> Result<X::Output> {
    X::decode(row, index)
}

/// Something that can be selected: an expression or a tuple of expressions. The
/// output is the Rust type of the row: `T`, `Option<T>` where the expression can be
/// NULL (a nullable column, or a column of a left-joined table), or a tuple of those.
// A whole record cannot be part of a projection: `(Post, User)` does not implement this.
#[doc(hidden)]
pub trait Projection<S, I> {
    /// The Rust type of one result row.
    type Output: Send + 'static;
    #[doc(hidden)]
    fn nodes(self, out: &mut Vec<Node>);
    #[doc(hidden)]
    fn decode(row: &Row, index: &mut usize) -> Result<Self::Output>;
}

impl<S, I, X> Projection<S, ByExpr<I>> for X
where
    X: IntoExpr,
    X::Scope: Within<S, I>,
{
    type Output =
        <<X::Null as Nullability>::Or<<X::Scope as Within<S, I>>::Null> as Nullability>::Wrap<
            X::Type,
        >;

    fn nodes(self, out: &mut Vec<Node>) {
        out.push(crate::pg_func::read_node(
            self.into_node(),
            <X::Type as SqlType>::LOGICAL,
        ));
    }

    fn decode(row: &Row, index: &mut usize) -> Result<Self::Output> {
        let at = *index;
        *index += 1;
        #[allow(clippy::items_after_statements, reason = "helper by its single use")]
        type Nullish<X, S, I> = <<X as IntoExpr>::Null as Nullability>::Or<
            <<X as IntoExpr>::Scope as Within<S, I>>::Null,
        >;
        // A nullable enum projection reads a value that names no variant as NULL.
        let value = if <Nullish<X, S, I> as Nullability>::NULLABLE {
            <X::Type as SqlType>::decode_optional(row, at)?
        } else {
            <X::Type as SqlType>::decode(row, at)?
        };
        <Nullish<X, S, I> as Nullability>::wrap(value.map(X::post))
            .ok_or_else(|| Error::decode(at, "NULL in an expression typed NOT NULL"))
    }
}

/// A `CUBE`, `ROLLUP` or `GROUPING SETS` element of a `GROUP BY`. It reads no
/// column of its own, so a select decodes nothing from it.
impl<S, I, G> Projection<S, ByGrouping<I>> for GroupingElement<G>
where
    G: Within<S, I>,
{
    type Output = ();

    fn nodes(self, out: &mut Vec<Node>) {
        out.push(self.node);
    }

    fn decode(_row: &Row, _index: &mut usize) -> Result<Self::Output> {
        Ok(())
    }
}

macro_rules! projection_tuple {
    ($(($p:ident, $i:ident)),+) => {
        impl<S, $($p, $i),+> Projection<S, ($($i,)+)> for ($($p,)+)
        where
            $($p: Projection<S, $i>),+
        {
            type Output = ($($p::Output,)+);

            #[allow(non_snake_case)]
            fn nodes(self, out: &mut Vec<Node>) {
                let ($($p,)+) = self;
                $($p.nodes(out);)+
            }

            fn decode(row: &Row, index: &mut usize) -> Result<Self::Output> {
                Ok(($(<$p as Projection<S, $i>>::decode(row, index)?,)+))
            }
        }
    };
}

/// An empty list of expressions (`group([])`, `reselect([])`): nothing is selected or grouped.
impl<S> Projection<S, ()> for () {
    type Output = ();

    fn nodes(self, _out: &mut Vec<Node>) {}

    fn decode(_row: &Row, _index: &mut usize) -> Result<()> {
        Ok(())
    }
}

/// `projection_tuple!` for every arity up to the list's length: each step implements the whole
/// list and recurses on its tail, so the impls are for 1, 2, .. n entries (the names only label
/// generic parameters). Up to 16.
macro_rules! projection_tuples {
    () => {};
    (($p:ident, $i:ident) $(, ($ps:ident, $is:ident))*) => {
        projection_tuples!($(($ps, $is)),*);
        projection_tuple!(($p, $i) $(, ($ps, $is))*);
    };
}

projection_tuples!(
    (P1, I1),
    (P2, I2),
    (P3, I3),
    (P4, I4),
    (P5, I5),
    (P6, I6),
    (P7, I7),
    (P8, I8),
    (P9, I9),
    (P10, I10),
    (P11, I11),
    (P12, I12),
    (P13, I13),
    (P14, I14),
    (P15, I15),
    (P16, I16)
);

/// How a row of the select list `nodes`, which `P` built, is read.
fn decoder<S, I, P: Projection<S, I>>(nodes: &[Node]) -> DecodeFn<P::Output> {
    let scales: Vec<Option<u32>> = nodes.iter().map(Node::sum_scale).collect();
    if scales.iter().any(Option::is_some) {
        let scales: std::sync::Arc<[Option<u32>]> = scales.into();
        return std::sync::Arc::new(move |row, index| {
            row.scaled(*index, &scales);
            decode_row::<S, I, P>(row, index)
        });
    }
    let f: fn(&Row, &mut usize) -> Result<P::Output> = decode_row::<S, I, P>;
    std::sync::Arc::new(f)
}

fn decode_row<S, I, P: Projection<S, I>>(row: &Row, index: &mut usize) -> Result<P::Output> {
    P::decode(row, index)
}

/// The `WHERE` of a query, as the text a "not found" error quotes.
fn conditions_text_of<E: Executor>(ast: &SelectAst, db: &E) -> Option<String> {
    let mut ast = ast.clone();
    ast.order.clear();
    ast.limit = None;
    ast.offset = None;
    let statement = crate::render::select(&ast, db.dialect()).ok()?;
    let sql = statement.sql.as_str();
    let rest = &sql[sql.find(" WHERE ")? + 1..];
    let end = [
        " GROUP BY ",
        " HAVING ",
        " ORDER BY ",
        " LIMIT ",
        " OFFSET ",
    ]
    .iter()
    .filter_map(|k| rest.find(k))
    .min()
    .unwrap_or(rest.len());
    Some(format!("[{}]", &rest[..end]))
}

/// A grouped query waiting for its projection.
pub struct Grouped<S, M = S, K = ()> {
    ast: SelectAst,
    /// The select-list nodes of the grouping keys and how a row reads them.
    key: Vec<Node>,
    decode_key: DecodeFn<K>,
    _marker: PhantomData<fn() -> (S, M)>,
}

/// `update_all` over groups: `UPDATE t SET .. WHERE key IN (SELECT key .. GROUP BY ..
/// HAVING ..)`, as Rails rewrites a grouped relation.
#[loco_orm_macros::terminals]
impl<S, M: Writable, K> Grouped<S, M, K> {
    /// A changeset for every row of every group that survives `HAVING`.
    #[must_use]
    pub fn change(self) -> M::Changes<ManyRows> {
        Changes::for_query(self.ast).into()
    }

    /// Delete every row of every group that survives `HAVING`, and answer how many rows
    /// went: `DELETE FROM t WHERE key IN (SELECT key .. GROUP BY .. HAVING ..)`. Group by
    /// the key (or a column the key follows): grouping by another column selects an arbitrary
    /// row of each group on SQLite and is refused by Postgres, as it is in Rails.
    pub async fn delete_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        crate::write::delete_matching::<M, E>(self.ast, db).await
    }
}

#[loco_orm_macros::terminals]
impl<S, M: crate::model::SoftDelete + Writable, K> Grouped<S, M, K> {
    /// Really delete every row of every group that survives `HAVING`: the grouped
    /// `delete_all` as a `DELETE`, for a soft-delete model.
    pub async fn force_delete_all<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        crate::write::force_delete_matching::<M, E>(self.ast, db).await
    }
}

#[loco_orm_macros::terminals]
impl<S, M, K> Grouped<S, M, K> {
    /// Whether any group survives `HAVING` (Rails `group(..).exists?`): `SELECT 1 AS one ..
    /// GROUP BY .. HAVING .. LIMIT 1`, the select list and order dropped.
    pub async fn exists<E: Executor>(self, db: &E) -> Result<bool> {
        exists_rows::<E>(self.ast, false, db).await
    }

    /// Whether no group survives `HAVING` (Rails `group(..).empty?`, which is `!exists?`).
    pub async fn is_empty<E: Executor>(self, db: &E) -> Result<bool> {
        Ok(!exists_rows::<E>(self.ast, false, db).await?)
    }

    /// Rails `group_values`: the columns the query groups by, by name.
    #[must_use]
    pub fn group_values(&self) -> Vec<String> {
        self.ast
            .group_by
            .iter()
            .filter_map(|node| match node {
                Node::Column { column, .. } => Some((*column).to_owned()),
                _ => None,
            })
            .collect()
    }

    /// Replace the grouping (Rails `regroup`): `group(a).regroup(b)` groups by `b` only.
    /// `HAVING` stays.
    #[must_use]
    pub fn regroup<G, I>(mut self, keys: G) -> Grouped<S, M, G::Output>
    where
        G: Projection<S, I>,
    {
        let mut nodes = Vec::new();
        keys.nodes(&mut nodes);
        let read = decoder::<S, I, G>(&nodes);
        self.ast.group_by.clone_from(&nodes);
        Grouped {
            ast: self.ast,
            key: nodes,
            decode_key: read,
            _marker: PhantomData,
        }
    }

    /// The query with the joins of its includes (Rails `has_include?` of a calculation on a column).
    fn with_value_joins(mut self) -> Self {
        if let Some(added) = self.ast.value_joins.take() {
            let (joins, invalid) = *added;
            self.ast.joins.extend(joins);
            self.ast.invalid = self.ast.invalid.or(invalid);
        }
        self
    }

    /// One aggregate per group, keyed by the grouping.
    async fn per_group<A, I, V, E>(
        self,
        aggregate: A,
        db: &E,
        value: fn(A::Output) -> V,
    ) -> Result<HashMap<K, V>>
    where
        K: Eq + std::hash::Hash + Send + 'static,
        V: Send + 'static,
        A: Projection<S, I>,
        E: Executor,
    {
        let mut ast = self.ast;
        // The aggregate comes first, as in Rails' statement.
        let mut columns = Vec::new();
        aggregate.nodes(&mut columns);
        let read = decoder::<S, I, A>(&columns);
        columns.extend(self.key);
        ast.columns = columns;
        let (key, one) = (self.decode_key, read);
        let rows = Select::<S, (K, V)> {
            ast,
            decode: std::sync::Arc::new(move |row, at| {
                let value = value(one(row, at)?);
                Ok((key(row, at)?, value))
            }),
            _marker: PhantomData,
        };
        Ok(rows.__in_all(db).await?.into_iter().collect())
    }

    /// The rows in each group (Rails `Order.group(:status).count`). A select list narrowed to
    /// one column counts that column in each group (`COUNT("orders"."total")`, NULLs left out),
    /// and `distinct` or the `eager_load` of a `has_many` counts the distinct records.
    pub async fn count<E: Executor>(mut self, db: &E) -> Result<HashMap<K, i64>>
    where
        M: Model,
        K: Eq + std::hash::Hash + Send + 'static,
    {
        let count = counted_per_group(&mut self.ast, crate::facts::facts::<M>(), db.dialect())?;
        let count = Expr::<crate::scope::Agg<()>, i64, crate::types::NotNull>::from_node(count);
        self.per_group::<_, (ByExpr<InAgg<NoScope>>,), _, E>((count,), db, |(n,)| n)
            .await
    }

    /// The rows in each group (Rails `count(:all)` and `size` of a grouped relation): `COUNT(*)`,
    /// a narrowed select list not read, where [`count`](Self::count) counts its column.
    pub async fn size<E: Executor>(mut self, db: &E) -> Result<HashMap<K, i64>>
    where
        M: Model,
        K: Eq + std::hash::Hash + Send + 'static,
    {
        self.ast.columns.clear();
        self.ast.narrowed = false;
        self.__in_count(db).await
    }

    /// `SUM(expr)` in each group (Rails `Order.group(:status).sum(:total)`), `SUM(DISTINCT expr)` after `distinct`.
    pub async fn sum<X, I, E>(
        mut self,
        expr: X,
        db: &E,
    ) -> Result<HashMap<K, Option<<X::Type as Summable>::Sum>>>
    where
        K: Eq + std::hash::Hash + Send + 'static,
        X: IntoExpr,
        X::Type: Summable,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        let sqlite = db.dialect() == Dialect::Sqlite;
        let d = std::mem::take(&mut self.ast.distinct);
        let sum = if d { sum_distinct(expr) } else { sum(expr) };
        let sums = self
            .with_value_joins()
            .per_group::<_, (ByExpr<InAgg<I>>,), _, E>((sum,), db, |(v,)| v);
        let read = |(k, v)| (k, <X::Type as Summable>::read_sum::<X>(v, sqlite));
        Ok(sums.await?.into_iter().map(read).collect())
    }

    /// `AVG(expr)` in each group, as a double (Rails `group(:status).average(:total)`).
    pub async fn average<X, I, E>(mut self, expr: X, db: &E) -> Result<HashMap<K, Option<f64>>>
    where
        K: Eq + std::hash::Hash + Send + 'static,
        X: IntoExpr,
        X::Type: Summable,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        let d = std::mem::take(&mut self.ast.distinct);
        let avg = if d { avg_distinct(expr) } else { avg(expr) };
        self.with_value_joins()
            .per_group::<_, (ByExpr<InAgg<I>>,), _, E>((avg,), db, |(v,)| v)
            .await
    }

    /// `MIN(expr)` in each group (Rails `group(:status).minimum(:total)`).
    pub async fn minimum<X, I, E>(self, expr: X, db: &E) -> Result<HashMap<K, Option<X::Type>>>
    where
        K: Eq + std::hash::Hash + Send + 'static,
        X: IntoExpr,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        let rows = self
            .with_value_joins()
            .per_group::<_, (ByExpr<InAgg<I>>,), _, E>((expr::min(expr),), db, |(v,)| v);
        let post = |(k, v): (K, Option<_>)| (k, v.map(X::post));
        Ok(rows.await?.into_iter().map(post).collect())
    }

    /// `MAX(expr)` in each group (Rails `group(:status).maximum(:total)`).
    pub async fn maximum<X, I, E>(self, expr: X, db: &E) -> Result<HashMap<K, Option<X::Type>>>
    where
        K: Eq + std::hash::Hash + Send + 'static,
        X: IntoExpr,
        X::Scope: Within<S, I>,
        E: Executor,
    {
        let rows = self
            .with_value_joins()
            .per_group::<_, (ByExpr<InAgg<I>>,), _, E>((expr::max(expr),), db, |(v,)| v);
        let post = |(k, v): (K, Option<_>)| (k, v.map(X::post));
        Ok(rows.await?.into_iter().map(post).collect())
    }

    /// Remove part of the grouped query (Rails `unscope(:having)`, `unscope(:order)`): a clause
    /// (`Clause::Having`, `Clause::Order`, `Clause::Where`) or the conditions on one column. The
    /// grouping stays; [`unscope_group`](Self::unscope_group) takes it off.
    #[must_use]
    pub fn unscope<U: Unscope>(mut self, what: U) -> Self {
        what.apply(&mut self.ast);
        self
    }

    /// The query without its grouping (Rails `unscope(:group)`): the rows again, with the
    /// conditions, order and `HAVING` it had.
    #[must_use]
    pub fn unscope_group(mut self) -> Query<M, S> {
        self.ast.group_by.clear();
        self.records()
    }

    /// The grouped query as a query of whole records (Rails `Post.group(:id)`: `SELECT posts.* ..
    /// GROUP BY posts.id`). The grouping and `HAVING` stay; a database that needs every selected
    /// column grouped (PostgreSQL) accepts it only when the grouping covers the key.
    #[must_use]
    pub fn records(self) -> Query<M, S> {
        Query {
            ast: self.ast,
            loads: (),
            create_with: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Add ordering terms (an aggregate or a grouped column), before or after `select`.
    pub fn order<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<S, I>,
    {
        order.into_orders(&mut self.ast.order);
        self
    }

    /// At most `n` groups.
    #[must_use]
    pub const fn limit(mut self, n: u64) -> Self {
        self.ast.limit = Some(n);
        self
    }

    /// Skip the first `n` groups (Rails `group(..).offset(n)`).
    #[must_use]
    pub const fn offset(mut self, n: u64) -> Self {
        self.ast.offset = Some(n);
        self
    }

    /// `HAVING`: a condition over the groups.
    pub fn having<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        self.ast.and_having(condition.into_cond_node());
        self
    }

    /// What to return per group, read into a `#[projection(M)]` struct.
    #[must_use]
    pub fn select_as<T: ProjectionOf<M>>(self) -> Select<S, T> {
        self.select::<AsProjection<M, T>, ByProjection>(AsProjection(PhantomData))
    }

    /// What to return per group: grouped expressions and aggregates.
    pub fn select<P, I>(self, projection: P) -> Select<S, P::Output>
    where
        P: Projection<S, I>,
    {
        let mut ast = self.ast;
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        let read = decoder::<S, I, P>(&nodes);
        ast.columns = nodes;
        Select {
            ast,
            decode: read,
            _marker: PhantomData,
        }
    }
}

/// How a [`Select`] reads one row.
pub(crate) type DecodeFn<T> = std::sync::Arc<dyn Fn(&Row, &mut usize) -> Result<T> + Send + Sync>;

/// A query returning typed rows that are not whole records.
pub struct Select<S, T> {
    ast: SelectAst,
    decode: DecodeFn<T>,
    _marker: PhantomData<fn() -> S>,
}

/// Two projections are equal when their statements are, as two [`Query`]s are.
impl<S, T> PartialEq for Select<S, T> {
    fn eq(&self, other: &Self) -> bool {
        self.ast == other.ast
    }
}

impl<S, T> Eq for Select<S, T> {}

/// Equal projections hash alike, as [`Query`]s do.
impl<S, T> std::hash::Hash for Select<S, T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        format!("{:?}", self.ast).hash(state);
    }
}

impl<S, T> Clone for Select<S, T> {
    fn clone(&self) -> Self {
        Self {
            ast: self.ast.clone(),
            decode: self.decode.clone(),
            _marker: PhantomData,
        }
    }
}

impl<S, T> Select<S, T> {
    /// The select list as Rails' `select_values` reads it: a column by its name, an alias by
    /// its alias, a SQL fragment by its text, anything else by `"?"`.
    #[must_use]
    pub fn select_values(&self) -> Vec<String> {
        select_names(&self.ast)
    }
}

/// The select list of `ast` as text, one entry each.
fn select_names(ast: &SelectAst) -> Vec<String> {
    fn name(node: &Node) -> String {
        match node {
            Node::Column { column, .. } => (*column).to_string(),
            Node::Aliased(_, alias) => (*alias).to_string(),
            Node::Fragment { text, .. } => text.clone(),
            Node::Keyed(inner, _) => name(inner),
            _ => "?".to_string(),
        }
    }
    ast.columns.iter().map(name).collect()
}

impl<S, T> Select<S, T> {
    /// `LEFT JOIN` the target of a relation under a projection (Rails
    /// `Post.select("UPPER(title) AS title").eager_load(:comments)`). A projection has no
    /// record to hold the loaded target, so the join only joins: the target's columns join the
    /// scope, nullable, for conditions and order, and the rows are the projection's. A record
    /// that a `has_many` matches several times is one row, as in Rails.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // reason: the argument is consumed by value as in Rails; the taker does not need ownership.
    pub fn eager_load<E, I>(mut self, spec: E) -> Select<Added<S, <E::Rel as Relation>::Target>, T>
    where
        E: crate::load::EagerSpec,
        <E::Rel as Relation>::Source: Within<S, I>,
        S: Scope,
    {
        let (deleted, unsupported) = spec.__spec();
        if unsupported {
            self.ast.invalid = Some(
                "`eager_load` reads the join: a `filter`, `order` or `available` on the relation needs `includes`"
                    .to_owned(),
            );
        }
        let before = self.ast.join_count();
        crate::load::push_forward_joins::<E::Rel>(&mut self.ast, true, false, deleted, None, None);
        if <<E::Rel as Relation>::Source as Model>::TABLE == self.ast.table {
            self.ast.eager_joined(
                crate::facts::facts::<<E::Rel as Relation>::Source>(),
                before,
                !<<E::Rel as Relation>::Card as crate::load::Cardinality>::SINGLE,
            );
        }
        Select {
            ast: self.ast,
            decode: self.decode,
            _marker: PhantomData,
        }
    }

    /// Preload a relation under a projection (Rails `Post.select("UPPER(title) AS title")
    /// .preload(:comments)`). A projection row is a value, not a record, so there is nothing
    /// to attach the loaded rows to and no statement is sent; the call keeps a query's shape
    /// when the same chain reads records elsewhere.
    #[must_use]
    pub const fn includes<R, I>(self, _relation: R) -> Self
    where
        R: Relation,
        R::Source: Within<S, I>,
    {
        self
    }

    /// [`includes`](Self::includes) under Rails' `preload` name.
    #[must_use]
    pub const fn preload<R, I>(self, relation: R) -> Self
    where
        R: Relation,
        R::Source: Within<S, I>,
    {
        self.includes(relation)
    }
}

impl<S, T> Select<S, T> {
    #[doc(hidden)]
    #[inline(always)]
    pub(crate) fn into_ast(self) -> SelectAst {
        self.ast
    }

    /// Replace the select list (Rails `reselect`): `select((a, b)).reselect(a)` reads `a` only.
    /// Conditions, order and grouping stay.
    #[must_use]
    pub fn reselect<P, I>(self, projection: P) -> Select<S, P::Output>
    where
        P: Projection<S, I>,
    {
        let mut ast = self.ast;
        let mut nodes = Vec::new();
        projection.nodes(&mut nodes);
        let read = decoder::<S, I, P>(&nodes);
        if !nodes.is_empty() {
            ast.columns = nodes;
        }
        Select {
            ast,
            decode: read,
            _marker: PhantomData,
        }
    }
}

#[loco_orm_macros::terminals]
impl<S, T: Send + 'static> Select<S, T> {
    /// Keep the rows matching a condition.
    pub fn filter<C, I>(mut self, condition: C) -> Self
    where
        C: IntoCond<S, I>,
    {
        let (node, lifts) = condition.into_cond_parts();
        and_cond(&mut self.ast, node, lifts);
        self
    }

    /// Add ordering terms.
    pub fn order<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<S, I>,
    {
        order.into_orders(&mut self.ast.order);
        self
    }

    /// At most `n` rows.
    #[must_use]
    pub const fn limit(mut self, n: u64) -> Self {
        self.ast.limit = Some(n);
        self
    }

    /// Skip `n` rows.
    #[must_use]
    pub const fn offset(mut self, n: u64) -> Self {
        self.ast.offset = Some(n);
        self
    }

    /// `SELECT DISTINCT`.
    #[must_use]
    pub const fn distinct(mut self) -> Self {
        self.ast.distinct = true;
        self
    }

    /// Each row with the record its `belongs_to` key names (Rails `select(..).group(..).includes(:author)`: the relation is
    /// preloaded under a projection, one extra statement, and reading it later sends none). `key` reads the foreign key out of
    /// a row (`None` is no record); a key that names no record is no record, not an error.
    #[allow(
        clippy::no_effect_underscore_binding,
        clippy::used_underscore_binding,
        reason = "`_relation`/`_column` is a type witness, never read"
    )]
    pub async fn with_related<R, K, E>(
        self,
        _relation: R,
        key: impl Fn(&T) -> Option<K>,
        db: &E,
    ) -> Result<Vec<(T, Option<R::Target>)>>
    where
        R: crate::load::Relation,
        R::Target: crate::model::Keyed + Clone,
        K: Into<<R::Target as crate::model::Keyed>::Key>,
        E: Executor,
    {
        let rows = self.__in_all(db).await?;
        let keys: Vec<<R::Target as crate::model::Keyed>::Key> =
            rows.iter().filter_map(&key).map(Into::into).collect();
        let found = <R::Target as crate::model::Keyed>::__in_find_present(keys, db).await?;
        let by_key: HashMap<_, _> = found
            .into_iter()
            .map(|record| (crate::model::Keyed::key(&record), record))
            .collect();
        Ok(rows
            .into_iter()
            .map(|row| {
                let related = key(&row)
                    .map(Into::into)
                    .and_then(|k: <R::Target as crate::model::Keyed>::Key| by_key.get(&k).cloned());
                (row, related)
            })
            .collect())
    }

    /// The database's plan for this select (Rails `relation.select(:id).explain`), as
    /// [`Query::explain`] answers it: the statement goes out first, then its `EXPLAIN`.
    pub async fn explain<E: Executor>(self, db: &E) -> Result<String> {
        self.__in_explain_with(db, &crate::exec::ExplainOptions::new())
            .await
    }

    /// [`explain`](Self::explain) with options (`explain(:analyze)`), as [`Query::explain_with`].
    pub async fn explain_with<E: Executor>(
        self,
        db: &E,
        options: &crate::exec::ExplainOptions,
    ) -> Result<String> {
        explain_ast(&self.ast, db, options).await
    }

    /// The rows. Under the `eager_load` of a `has_many`, whose join repeats each record, a record
    /// is one row, at its first place in the order, and a limit or offset is of records.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<T>> {
        self.read(true, db).await
    }

    /// The rows of the select, each record once when `records` (a `pluck` reads the joined rows).
    async fn read<E: Executor>(mut self, records_once: bool, db: &E) -> Result<Vec<T>> {
        // `group(:status).count` is a `Count`, `sum(:n)` a `Sum`; every other projection is a `pluck`.
        let calculated = self.ast.columns.iter().find_map(Node::calculation);
        let window = if calculated.is_some() {
            disabled::Window::Value
        } else {
            disabled::Window::List
        };
        disabled::resolve(&mut self.ast, db, window).await?;
        // A statement that is one aggregate row (`COUNT(*)` over nothing is `0`) is still sent.
        if self.ast.answers_nothing() {
            return Ok(Vec::new());
        }
        if calculated.is_some() && !self.ast.group_by.is_empty() {
            self.ast.strict_violation = None;
        }
        self.ast.kind = calculated.unwrap_or(crate::ast::StatementKind::Pluck);
        let mut keyed = None;
        if let Some(parent) = self.ast.repeated()
            && self.ast.group_by.is_empty()
            && self.ast.set_ops.is_empty()
            && !self.ast.columns.iter().any(Node::is_aggregate)
        {
            if (self.ast.offset.is_some() || self.ast.limit.is_some_and(|n| !records_once || n > 1))
                && !window_ids(
                    &mut self.ast,
                    TargetMeta::of_facts(parent.model),
                    &crate::exec::Erased::new(db),
                )
                .await?
            {
                return Ok(Vec::new());
            }
            let key = parent.key();
            if records_once && !key.is_empty() {
                // The key follows the projection's columns, which read by position. The rows
                // are one per record then, so `DISTINCT` has nothing left to do.
                keyed = Some((self.ast.columns.len(), key.len()));
                self.ast.columns.extend(key);
                self.ast.distinct = false;
            }
        }
        let statement =
            crate::render::select(&crate::exec::strict_checked(&self.ast, db), db.dialect())?;
        let decode = self.decode;
        if let Some((at, width)) = keyed {
            // Boxed with its set: only an eager load of a collection pays for it.
            return once_per_key(&db.__fetch(statement).await?, at, width, |row| {
                decode(row, &mut 0)
            });
        }
        records(statement, self.ast.limit, Names::listed(), db, move |row| {
            decode(&row, &mut 0)
        })
        .await
    }

    /// The first row.
    pub async fn first<E: Executor>(mut self, db: &E) -> Result<Option<T>> {
        self.ast.cap_rows(1);
        Ok(self.__in_all(db).await?.into_iter().next())
    }

    /// How many values this select returns (Rails `select(:rank).count`): one selected column is
    /// counted, `COUNT("t"."rank")`, so its NULLs are left out, and `distinct` counts its distinct
    /// values; [`size`](Self::size) counts the rows. Under a limit or offset, or `distinct`, the last of
    /// several columns is counted; without them several columns count rows.
    pub async fn count<E: Executor>(mut self, db: &E) -> Result<i64> {
        self.ast.narrowed = true;
        count_ast::<E>(self.ast, Counting::Values, db).await
    }

    /// How many rows this select returns (Rails `select(..).size` on an unloaded relation):
    /// `COUNT(*)` over the select as it is, a distinct, window or group included. A row whose
    /// columns are NULL counts.
    pub async fn size<E: Executor>(self, db: &E) -> Result<usize> {
        let rows = count_ast::<E>(self.ast, Counting::Rows, db).await?;
        Ok(usize::try_from(rows).unwrap_or(0))
    }

    /// Whether this select returns no row (Rails `select(..).empty?`): one `SELECT 1 .. LIMIT 1`.
    pub async fn is_empty<E: Executor>(self, db: &E) -> Result<bool> {
        Ok(!exists_rows::<E>(self.ast, false, db).await?)
    }

    /// Whether this select returns more than one row (Rails `select(..).many?`): counts at
    /// most two, as [`count`](Self::count) does, so a NULL in the one selected column is not counted.
    pub async fn many<E: Executor>(mut self, db: &E) -> Result<bool> {
        self.ast.narrowed = true;
        Ok(count_to_two::<E>(self.ast, Counting::Values, db).await? > 1)
    }

    /// Whether this select returns exactly one row (Rails `select(..).one?`): counts at most two,
    /// as [`many`](Self::many) does.
    pub async fn exactly_one<E: Executor>(mut self, db: &E) -> Result<bool> {
        self.ast.narrowed = true;
        Ok(count_to_two::<E>(self.ast, Counting::Values, db).await? == 1)
    }

    /// Whether this select returns a row (Rails `select(..).group(..).exists?`): the
    /// select is kept as it is, grouping, `HAVING`, window and offset included, and
    /// only the first row is asked for.
    pub async fn exists<E: Executor>(self, db: &E) -> Result<bool> {
        exists_rows::<E>(self.ast, true, db).await
    }

    /// How many of the rows this select returns have a value in its first column
    /// (Rails `limit(4).count(:firm_id)`): the select is counted as it is, limit and
    /// order included, and NULLs are not counted.
    pub async fn count_values<E: Executor>(mut self, db: &E) -> Result<i64> {
        disabled::resolve(&mut self.ast, db, disabled::Window::Sql).await?;
        if self.ast.answers_nothing() {
            return Ok(0);
        }
        self.ast.strict_violation = None;
        let mut counted = self.ast.counted_values();
        counted.kind = crate::ast::StatementKind::Count;
        let statement = crate::render::select(&counted, db.dialect())?;
        let rows = db.__fetch(statement).await?;
        match rows.first() {
            Some(row) => <i64 as SqlType>::decode(row, 0)?
                .ok_or_else(|| Error::decode(0, "COUNT returned NULL")),
            None => Ok(0),
        }
    }

    /// Exactly one row: `Error::NotFound` for none, `Error::MultipleRows` for more.
    pub async fn one<E: Executor>(mut self, db: &E) -> Result<T> {
        self.ast.cap_rows(2);
        let mut rows = self.__in_all(db).await?;
        match rows.len() {
            0 => Err(Error::not_found("row")),
            1 => rows.pop().ok_or(Error::not_found("row")),
            _ => Err(Error::MultipleRows {
                model: "row",
                query: Asked::default(),
            }),
        }
    }
}

/// What `first_or_initialize` / `find_or_initialize_by` return: the row found, or an unsaved
/// row to fill and save (Rails returns a record that is persisted or not).
#[must_use = "an unsaved row does nothing until `.create().on(&db)` is awaited"]
pub enum OrNew<M: Model> {
    /// A row matched.
    Found(M),
    /// Nothing matched; the row starts as the query would create it.
    New(crate::write::Built<M>),
}

impl<M: Model> OrNew<M> {
    /// Whether nothing matched (Rails `new_record?`).
    #[must_use]
    pub const fn new_record(&self) -> bool {
        matches!(self, Self::New(_))
    }

    /// Whether a row matched (Rails `persisted?`): the opposite of
    /// [`new_record`](Self::new_record).
    #[must_use]
    pub const fn persisted(&self) -> bool {
        !self.new_record()
    }

    /// The value the row holds for the column; `None` when it holds NULL or the unsaved
    /// row sets none.
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, column: C) -> Option<C::Type> {
        match self {
            Self::Found(found) => M::COLUMNS
                .iter()
                .position(|c| c.name == C::NAME)
                .and_then(|at| found.__bind_at(at))
                .and_then(|bind| <C::Type as SqlType>::from_bind(&bind)),
            Self::New(built) => built.get(column),
        }
    }

    /// Rails `valid?`: a found row passes without being checked (it was written, and its rules are
    /// not run again); an unsaved one is checked against the model's `#[validate]` rules.
    pub fn validate(&self) -> std::result::Result<(), crate::error::ValidationErrors> {
        match self {
            Self::Found(_) => Ok(()),
            Self::New(built) => built.validate(),
        }
    }
}

/// The column values a new row of a query starts with (Rails `scope_for_create`): the
/// query's equality conditions, then its `create_with` values over them.
pub struct ScopeForCreate<M> {
    values: Vec<(&'static str, Bind)>,
    _model: PhantomData<fn() -> M>,
}

impl<M: Model> ScopeForCreate<M> {
    /// The pinned columns and their values.
    pub(crate) fn into_values(self) -> Vec<(&'static str, Bind)> {
        self.values
    }

    /// Whether the scope pins the column, to NULL or a value.
    #[must_use]
    pub fn has<C: crate::model::Column<Model = M>>(&self, _column: C) -> bool {
        self.values.iter().any(|(name, _)| *name == C::NAME)
    }

    /// The value the scope gives the column; `None` when it gives none, or NULL.
    #[must_use]
    pub fn get<C: crate::model::Column<Model = M>>(&self, _column: C) -> Option<C::Type> {
        self.values
            .iter()
            .find(|(name, _)| *name == C::NAME)
            .and_then(|(_, bind)| <C::Type as SqlType>::from_bind(bind))
    }

    /// How many columns the scope pins.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.values.len()
    }

    /// Whether the scope pins nothing.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable, S> Query<M, S, ()> {
    /// Values a row created through this query starts with (Rails `create_with`). Calls accumulate
    /// and a later value for a column replaces an earlier one; they take precedence over the
    /// query's equality conditions and lose to the values given to `create`.
    #[must_use]
    pub fn create_with<N: PartialRow<M>>(mut self, defaults: N) -> Self {
        self.ast.refined();
        for (column, bind) in defaults.__partial() {
            self.create_with.retain(|(name, _)| *name != column);
            self.create_with.push((column, bind));
        }
        self
    }

    /// Rails `create_with(children_attributes: [..])`: new rows of this query are saved with
    /// nested entries for the relation. `create(new)` and
    /// `find_or_create_by(cond, new)` write the row and its children in one transaction.
    pub fn create_with_nested<R, N>(
        self,
        relation: R,
        params: N,
    ) -> crate::write::ScopedGraph<M, S, (crate::write::Nested<R>, ())>
    where
        M: Keyed,
        R: crate::write::NestedRel<Source = M>,
        R::Target: crate::write::NestedModel,
        N: crate::write::IntoEntries<<R::Target as crate::write::NestedModel>::Params>,
    {
        crate::write::ScopedGraph::new(self).nested(relation, params)
    }

    /// Forget every `create_with` value (Rails `create_with(nil)`).
    #[must_use]
    pub fn without_create_with(mut self) -> Self {
        self.ast.refined();
        self.create_with.clear();
        self
    }

    /// The column values the query's conditions pin down (Rails `where_values_hash`): each
    /// top-level `AND`ed `column = value` or `column IS NULL` on the model's own table. `IN`,
    /// ranges, `OR` and the `none()` marker pin nothing. Unlike [`scope_for_create`](Self::scope_for_create)
    /// it ignores `create_with`.
    #[must_use]
    pub fn where_values_hash(&self) -> ScopeForCreate<M> {
        ScopeForCreate {
            values: self
                .ast
                .filter
                .clone()
                .map(crate::write::equalities::<M>)
                .unwrap_or_default(),
            _model: PhantomData,
        }
    }

    /// The lists the query's `IN` conditions pin (Rails `where_values_hash` for `where(title: [..])`): the column's
    /// name and each bound value, for every top-level `AND`ed `column IN (..)` on the model's own table.
    #[must_use]
    pub fn where_values_in(&self) -> Vec<(&'static str, Vec<crate::types::Bind>)> {
        self.ast
            .filter
            .clone()
            .map(crate::write::in_lists::<M>)
            .unwrap_or_default()
    }

    /// The values a new row of this query starts with (Rails `scope_for_create`).
    #[must_use]
    pub fn scope_for_create(&self) -> ScopeForCreate<M> {
        let mut values = self
            .ast
            .filter
            .clone()
            .map(crate::write::equalities::<M>)
            .unwrap_or_default();
        for (column, bind) in &self.create_with {
            values.retain(|(name, _)| name != column);
            values.push((column, bind.clone()));
        }
        ScopeForCreate {
            values,
            _model: PhantomData,
        }
    }

    /// Insert a row: `new`'s values, over the `create_with` values, over the query's
    /// equality conditions (Rails `relation.create`). Validations and callbacks run.
    pub async fn create<E, N>(self, new: N, db: &E) -> Result<M>
    where
        E: Executor + Suits<M::Write>,
        N: PartialRow<M>,
    {
        let mut given = new.__partial();
        crate::write::apply_scope::<M>(&mut given, &self.scope_for_create().values);
        // A subtype writes its own discriminator unless the row or the query set one.
        crate::write::sti_default::<M>(&mut given);
        let via = self.ast.create_via;
        if !via.values_do() {
            // Boxed: a rare path would size every `create` future.
            return Box::pin(via.create::<M, E>(given, db)).await;
        }
        crate::write::insert_given::<M, E>(given, db).await
    }

    /// The rows `rows` as [`Query::create`] would start them: each over the query's scope.
    fn scoped_rows<N, I>(&self, rows: I) -> Vec<crate::write::Built<M>>
    where
        N: PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        let scope = self.scope_for_create().values;
        rows.into_iter()
            .map(|new| {
                let mut given = new.__partial();
                crate::write::apply_scope::<M>(&mut given, &scope);
                crate::write::Built::new(given)
            })
            .collect()
    }

    /// Rails `Book.create_with(format: "X").insert_all!(rows)`: a bulk insert whose rows
    /// start with the query's scope (given values win).
    pub fn insert_all<N, I>(self, rows: I) -> crate::write::InsertMany<M>
    where
        N: PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        let refused = self.ast.create_via.bulk_refusal();
        crate::write::InsertMany::new(self.scoped_rows(rows)).__refused(refused)
    }

    /// Rails `Book.create_with(..).upsert_all(rows)`.
    pub fn upsert_all<N, I>(self, rows: I) -> crate::upsert::Upsert<M, crate::upsert::Bulk>
    where
        N: PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        let refused = self.ast.create_via.bulk_refusal();
        crate::upsert::Upsert::__new(self.scoped_rows(rows)).__refused(refused)
    }

    /// An unsaved row that starts as [`Query::create`] would start it (Rails `relation.new`
    /// / `build`): `new`'s values over the `create_with` values over the query's equality
    /// conditions. Nothing is written; `Built::create` inserts it.
    pub fn build<N: PartialRow<M>>(&self, new: N) -> crate::write::Built<M> {
        self.scoped_rows([new])
            .pop()
            .unwrap_or_else(|| crate::write::Built::new(Vec::new()))
    }

    /// One [`Query::build`] per shape, in order (Rails `relation.new([{..}, {..}])`).
    #[must_use]
    pub fn build_many<N, I>(&self, rows: I) -> Vec<crate::write::Built<M>>
    where
        N: PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        self.scoped_rows(rows)
    }

    /// One [`Query::create`] per shape, in order (Rails `relation.create([{..}, {..}])`);
    /// every row starts with the query's scope. The first error stops the loop and the rows
    /// already inserted stay (Rails runs no transaction around it either).
    pub async fn create_all<E, N, I>(self, rows: I, db: &E) -> Result<Vec<M>>
    where
        E: Executor + Suits<M::Write>,
        N: PartialRow<M>,
        I: IntoIterator<Item = N>,
    {
        let mut made = Vec::new();
        for new in rows {
            made.push(self.clone().__in_create(new, db).await?);
        }
        Ok(made)
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable + Keyed, S, L> Query<M, S, L> {
    /// The first matching row, or the row `new` creates through this query; `true` when
    /// it was created (Rails `first_or_create`, `find_or_create_by`). The row is the record
    /// itself, whatever the query was set to load.
    pub async fn first_or_create<E, N>(self, new: N, db: &E) -> Result<(M, bool)>
    where
        E: Executor + Suits<M::Write>,
        N: PartialRow<M>,
    {
        let this = self.unloaded();
        match this.clone().__in_first(db).await? {
            Some(found) => Ok((found, false)),
            None => this.__in_create(new, db).await.map(|made| (made, true)),
        }
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable + Keyed, S> Query<M, S, ()> {
    /// Load the matching rows and update each one through its own `update`, callbacks
    /// included (Rails `relation.update(attrs)`); `change` receives each row's changeset and
    /// returns it with the columns to write. Answers the rows as stored. The first failure
    /// stops the run and is returned (Rails `update!`); rows already written stay.
    ///
    /// # Errors
    /// The failure of the read, or the first row's `update` that fails (a validation, an
    /// `Error::Aborted` from a callback, `Error::Stale`, a database error).
    pub async fn update<E, F>(self, db: &E, mut change: F) -> Result<Vec<M>>
    where
        M: crate::model::Record,
        E: Executor + Suits<M::Write>,
        F: FnMut(M::Changes<crate::write::OneRow>) -> M::Changes<crate::write::OneRow>,
        M::Changes<crate::write::OneRow>: Into<crate::write::Changes<M, crate::write::OneRow>>,
    {
        let rows = self.__in_all(db).await?;
        let mut stored = Vec::with_capacity(rows.len());
        for row in rows {
            let changes: crate::write::Changes<M, crate::write::OneRow> =
                change(row.change()).into();
            stored.push(changes.__in_update(db).await?);
        }
        Ok(stored)
    }

    /// [`update`](Self::update) without stopping at a failure (Rails `relation.update(attrs)`,
    /// not `update!`): every row is tried and answered with its own outcome, next to the record Rails
    /// would return: the row as stored when the write went through, the row with the new values
    /// assigned but not saved when it did not.
    pub async fn try_update<E, F>(self, db: &E, mut change: F) -> Result<Vec<(M, Result<M>)>>
    where
        M: crate::model::Record,
        E: Executor + Suits<M::Write>,
        F: FnMut(M::Changes<crate::write::OneRow>) -> M::Changes<crate::write::OneRow>,
        M::Changes<crate::write::OneRow>: Into<crate::write::Changes<M, crate::write::OneRow>>,
    {
        let rows = self.__in_all(db).await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let changes: crate::write::Changes<M, crate::write::OneRow> =
                change(row.change()).into();
            let attempted = changes.unsaved().unwrap_or(row);
            let outcome = changes.__in_update(db).await;
            out.push((attempted, outcome));
        }
        Ok(out)
    }

    /// Update the rows with these keys, one `update` each, callbacks included (Rails
    /// `relation.update(ids, attributes_list)`). The receiver's own conditions are not
    /// consulted, as Rails sends it to the class (`none.update(ids, ..)` still updates);
    /// `change` receives the position of the key in `keys` and that row's changeset. Every row is
    /// read first, so a key with no row is `Error::NotFound` before anything is written; a key given
    /// twice is read twice, and its second write starts from the row as it was read.
    ///
    /// # Errors
    /// `Error::NotFound` for a key with no row, or the first `update` that fails.
    pub async fn update_ids<E, F, K>(self, db: &E, keys: K, mut change: F) -> Result<Vec<M>>
    where
        M: crate::model::Record,
        E: Executor + Suits<M::Write>,
        K: IntoIterator<Item = M::Key>,
        F: FnMut(usize, M::Changes<crate::write::OneRow>) -> M::Changes<crate::write::OneRow>,
        M::Changes<crate::write::OneRow>: Into<crate::write::Changes<M, crate::write::OneRow>>,
    {
        let mut rows = Vec::new();
        for key in keys {
            rows.push(M::__in_find(key, db).await?);
        }
        let mut stored = Vec::with_capacity(rows.len());
        for (i, row) in rows.into_iter().enumerate() {
            let changes: crate::write::Changes<M, crate::write::OneRow> =
                change(i, row.change()).into();
            stored.push(changes.__in_update(db).await?);
        }
        Ok(stored)
    }

    /// [`first_or_initialize`](Self::first_or_initialize) whose new row is built only when no row
    /// matched.
    pub async fn first_or_initialize_with<E, N>(
        self,
        new: impl FnOnce() -> N,
        db: &E,
    ) -> Result<OrNew<M>>
    where
        E: Executor + Suits<M::Write>,
        N: PartialRow<M>,
    {
        match self.clone().__in_first(db).await? {
            Some(found) => Ok(OrNew::Found(found)),
            None => Ok(OrNew::New(self.build(new()))),
        }
    }

    /// The first row matching `condition`, else a row created from `new` (the scope of
    /// the query and `condition`'s equalities fill the rest); `true` when created
    /// (Rails `find_or_create_by`).
    ///
    /// Give the columns of `condition` a unique index: without one, callers at the same time can
    /// each create a row. With an index and a `uniqueness` rule as well, such a caller can get
    /// `Error::Validation`.
    pub async fn find_or_create_by<E, N, C, I>(
        self,
        condition: C,
        new: N,
        db: &E,
    ) -> Result<(M, bool)>
    where
        E: Writes<M>,
        for<'s> crate::exec::Savepoint<'s>: Suits<M::Write>,
        C: IntoCond<S, I>,
        N: PartialRow<M>,
    {
        self.find_or_create_node(condition.into_cond_node(), new, db)
            .await
    }

    pub(crate) async fn find_or_create_node<E, N>(
        self,
        node: Node,
        new: N,
        db: &E,
    ) -> Result<(M, bool)>
    where
        E: Writes<M>,
        for<'s> crate::exec::Savepoint<'s>: Suits<M::Write>,
        N: PartialRow<M>,
    {
        // Rails: `find_by(attributes) || create_or_find_by(attributes, &block)`: a row another
        // transaction commits between the read and the insert is read back, not an error.
        let mut found = self.clone();
        found.ast.and_filter(node.clone());
        if let Some(row) = found.__in_take(db).await? {
            return Ok((row, false));
        }
        self.create_or_find_node(node, new, db).await
    }

    /// The first matching row, or an unsaved row [`Query::build`] makes from `new`
    /// (Rails `first_or_initialize`).
    pub async fn first_or_initialize<E, N>(self, new: N, db: &E) -> Result<OrNew<M>>
    where
        E: Executor + Suits<M::Write>,
        N: PartialRow<M>,
    {
        let built = self.build(new);
        match self.__in_first(db).await? {
            Some(found) => Ok(OrNew::Found(found)),
            None => Ok(OrNew::New(built)),
        }
    }

    /// The first row matching `condition`, or an unsaved row built from `new` over the
    /// condition's equalities (Rails `find_or_initialize_by`).
    pub async fn find_or_initialize_by<E, N, C, I>(
        self,
        condition: C,
        new: N,
        db: &E,
    ) -> Result<OrNew<M>>
    where
        E: Writes<M>,
        C: IntoCond<S, I>,
        N: PartialRow<M>,
    {
        // Rails: `find_by(attributes) || new(attributes, &block)`; `find_by` takes a row with no
        // implicit order, where `first_or_initialize` orders by the key.
        let filtered = self.filter(condition);
        let built = filtered.build(new);
        match filtered.__in_take(db).await? {
            Some(found) => Ok(OrNew::Found(found)),
            None => Ok(OrNew::New(built)),
        }
    }

    /// Rails `create_or_find_by`: insert first, and when a unique index says the row
    /// exists read the row matching `condition`. Like [`Query::find_or_create_by`] it needs that
    /// index: without one, two callers at once both insert. The insert runs in a savepoint when the executor is a
    /// transaction, so the failed insert leaves it usable. The read back is `rewhere(condition)`
    /// and `take` (no implicit order); it takes no row lock, where Rails' `take!` locks the row
    /// inside a transaction. A missing row is `Error::NotFound`. A failed validation (a `uniqueness`
    /// rule included) is the insert's own error and is returned as it is: Rails' `create` hands
    /// back the invalid record without raising, so no row is read back.
    pub async fn create_or_find_by<E, N, C, I>(
        self,
        condition: C,
        new: N,
        db: &E,
    ) -> Result<(M, bool)>
    where
        E: Writes<M>,
        for<'s> crate::exec::Savepoint<'s>: Suits<M::Write>,
        C: IntoCond<S, I>,
        N: PartialRow<M>,
    {
        self.create_or_find_node(condition.into_cond_node(), new, db)
            .await
    }

    /// [`Query::create_or_find_by`] over a condition already built.
    async fn create_or_find_node<E, N>(self, node: Node, new: N, db: &E) -> Result<(M, bool)>
    where
        E: Writes<M>,
        for<'s> crate::exec::Savepoint<'s>: Suits<M::Write>,
        N: PartialRow<M>,
    {
        // Rails reads the row back with `rewhere(attributes)`: the condition replaces the
        // query's own conditions on the same columns, so a scope that pins `nick =
        // 'alice'` does not hide the `nick = 'bob'` row the insert collided with.
        let reread = self.clone().rewhere_node(node.clone());
        let mut scope = self;
        scope.ast.and_filter(node);
        // The insert runs in a savepoint of an open transaction (a refused insert would
        // otherwise abort a PostgreSQL transaction); the guard reports its events and
        // rolls back on drop or cancellation.
        let outcome = match db.__savepoint().await? {
            Some(savepoint) => {
                let outcome = scope.clone().__in_create(new, &savepoint).await;
                if outcome.is_ok() {
                    savepoint.commit().await?;
                } else {
                    // The insert's own error is the one to report.
                    let _ = savepoint.rollback().await;
                }
                outcome
            }
            None => scope.clone().__in_create(new, db).await,
        };
        match outcome {
            Ok(made) => Ok((made, true)),
            Err(error) if error.is_unique_violation() => {
                // `take!`: no implicit order, and no row lock is taken (Rails locks the row when
                // a transaction is open).
                match reread.__in_take(db).await? {
                    Some(found) => Ok((found, false)),
                    None => Err(Error::not_found(M::NAME)),
                }
            }
            Err(error) => Err(error),
        }
    }
}

/// An executor that may run a write of `M`: the pool (which opens a transaction when
/// `M`'s write needs one), a connection, a transaction or a savepoint, as `M` requires.
/// The bound a generic helper that creates, updates or deletes `M` writes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot run a write of `{M}`",
    label = "writes need the primary: `Db`, `Connection`, `Transaction` or `Savepoint`",
    note = "a model whose write sends several statements also needs a transaction or savepoint"
)]
pub trait Writes<M: Model>: Executor + Suits<<M as Model>::Write> {}
impl<M: Model, E: Executor + Suits<<M as Model>::Write>> Writes<M> for E {}

impl crate::exec::Db {
    /// Rails `record.with_lock(isolation: ..) { .. }`: begin a transaction with `options`,
    /// re-read `record`'s row `FOR UPDATE` inside it (`lock!`; `FOR SHARE` with
    /// `options.lock_for_share()`), and run `f` with the
    /// transaction and the row it got back; statements in `f` that name no database run in the
    /// transaction. `Ok` commits, `Err` rolls back. A lock on SQLite
    /// is the write lock the transaction already holds.
    pub async fn with_lock<M, F, T, Er>(
        &self,
        record: &M,
        options: crate::exec::TxOptions,
        f: F,
    ) -> Result<T, Er>
    where
        M: crate::model::Keyed + Send + Sync,
        F: AsyncFnOnce(&crate::exec::Transaction<'_>, M) -> Result<T, Er>,
        Er: From<Error>,
    {
        let tx = self.begin_planned(&options, true).await?;
        let block = async {
            let locked = crate::query::Query::<M>::new()
                .lock_as(options.row_lock())
                .__in_find(record.key(), &tx)
                .await?;
            f(&tx, locked).await
        };
        let out = Box::pin(crate::exec::scoped(&tx, block)).await;
        self.end_block(tx, out.is_ok(), false).await?;
        out
    }

    /// After inserting rows with explicit keys: PostgreSQL `setval` of `M`'s key sequence
    /// to `MAX(key)` so the next default insert does not collide; SQLite does nothing
    /// (it numbers from `MAX(rowid)`), and neither happens for a key that is not one number.
    pub async fn reset_key_sequence<M: Model>(&self) -> Result<()> {
        use crate::types::LogicalType::{BigInt, Integer, SmallInt};
        if self.dialect() != crate::error::Dialect::Postgres {
            return Ok(());
        }
        // Not `Keyed::KEY_COLUMN`: a model with a composite key that names it does not build.
        let mut keys = M::COLUMNS.iter().filter(|column| column.primary_key);
        let key = match (keys.next(), keys.next()) {
            (Some(key), None) if matches!(key.logical, SmallInt | Integer | BigInt) => key.name,
            _ => return Ok(()),
        };
        let table = crate::render::ddl::quote_table(M::TABLE);
        let column = crate::render::ddl::quote(key);
        let sql = format!(
            "SELECT setval(pg_get_serial_sequence($1, $2), COALESCE(MAX({column}), 1), \
             MAX({column}) IS NOT NULL) FROM {table}"
        );
        crate::raw::query::<(Option<i64>,)>(&sql)
            .bind(table.clone())
            .bind(key.to_owned())
            .__in_first(self)
            .await?;
        Ok(())
    }
}

/// The bind a collected [`Value`] was; `None` for `NULL` and the nested forms (a collected
/// statement keeps only the value, and a typed `NULL` needs its type).
fn bind_of(value: &crate::types::Value) -> Option<crate::types::Bind> {
    use crate::types::Bind;
    Some(match value {
        crate::types::Value::Bool(v) => Bind::Bool(*v),
        crate::types::Value::I16(v) => Bind::I16(*v),
        crate::types::Value::I32(v) => Bind::I32(*v),
        crate::types::Value::I64(v) => Bind::I64(*v),
        crate::types::Value::F32(v) => Bind::F32(*v),
        crate::types::Value::F64(v) => Bind::F64(*v),
        crate::types::Value::Text(v) => Bind::Text(v.clone()),
        crate::types::Value::Bytes(v) => Bind::Bytes(v.clone()),
        crate::types::Value::Timestamp(v) => Bind::Timestamp(*v),
        crate::types::Value::NaiveDateTime(v) => Bind::NaiveDateTime(*v),
        crate::types::Value::Date(v) => Bind::Date(*v),
        crate::types::Value::Time(v) => Bind::Time(*v),
        crate::types::Value::Uuid(v) => Bind::Uuid(*v),
        crate::types::Value::Decimal(v) => Bind::Decimal(*v),
        crate::types::Value::Numeric(v) => Bind::Numeric(v.clone()),
        crate::types::Value::Json(v) => Bind::Json(v.clone()),
        _ => return None,
    })
}

/// The database's plan for every statement `registry` collected (Rails `relation.explain.count`,
/// `.average(..)`, `.pluck(..)`: the statements a block ran, each sent as `EXPLAIN`), in the text
/// Rails' `exec_explain` writes. Run the read between [`crate::exec::ExplainRegistry::set_collect`] calls on a
/// registry attached with [`Db::collect_explainable`](crate::exec::Db::collect_explainable).
///
/// # Errors
/// A collected bound `NULL` or array (its type is not kept), or the database's.
pub fn explain_collected(
    registry: &crate::exec::ExplainRegistry,
) -> crate::exec::Run<impl std::future::Future<Output = Result<String>> + Send + '_> {
    crate::exec::Run::__new(async move {
        let db = crate::exec::Current::get()?;
        explain_in(registry, &db, &crate::exec::ExplainOptions::new()).await
    })
}

/// [`explain_collected`] with options (`relation.includes(:posts).explain(:analyze)`): every
/// collected statement is sent as `EXPLAIN (ANALYZE) <sql>`, one entry per query the read ran.
pub fn explain_collected_with<'a>(
    registry: &'a crate::exec::ExplainRegistry,
    options: &'a crate::exec::ExplainOptions,
) -> crate::exec::Run<impl std::future::Future<Output = Result<String>> + Send + 'a> {
    crate::exec::Run::__new(async move {
        let db = crate::exec::Current::get()?;
        explain_in(registry, &db, options).await
    })
}

async fn explain_in<E: crate::exec::Executor>(
    registry: &crate::exec::ExplainRegistry,
    db: &E,
    options: &crate::exec::ExplainOptions,
) -> Result<String> {
    let dialect = db.dialect();
    let mut entries = Vec::new();
    let mut plans = Vec::new();
    for (sql, values) in registry.queries() {
        let mut binds = Vec::with_capacity(values.len());
        let mut named = Vec::with_capacity(values.len());
        for (i, value) in values.iter().enumerate() {
            binds.push(bind_of(value).ok_or(Error::Unsupported {
                feature: "explain over a bound NULL or array",
                dialect,
            })?);
            named.push(crate::exec::ExplainBind::new(
                format!("${}", i + 1),
                value.clone(),
            ));
        }
        let prefix = options.prefix(dialect)?;
        let rows = db
            .__fetch(crate::ast::Statement {
                skip_cache: true,
                label: Some(crate::ast::Label::new(
                    "",
                    crate::ast::StatementKind::Explain,
                )),
                ..crate::ast::Statement::new(format!("{prefix}{sql}"), binds)
            })
            .await?;
        let plan = plan_text(dialect, &rows)?;
        entries.push((sql, named));
        plans.push(plan);
    }
    let mut at = 0;
    Ok(crate::exec::exec_explain_with(
        dialect,
        &entries,
        options,
        |_, _| {
            at += 1;
            plans[at - 1].clone()
        },
    ))
}

/// The plan text of an `EXPLAIN` answer: SQLite's `EXPLAIN QUERY PLAN` rows as `id|parent|notused|detail`
/// lines; PostgreSQL's `QUERY PLAN` column as Rails' pretty-printed table.
fn plan_text(dialect: crate::exec::Dialect, rows: &[Row]) -> Result<String> {
    let mut plan = String::new();
    match dialect {
        crate::exec::Dialect::Sqlite => {
            for row in rows {
                let int = |i| <i64 as crate::types::SqlType>::decode(row, i);
                let detail = <String as crate::types::SqlType>::decode(row, 3)?;
                let _ = writeln!(
                    plan,
                    "{}|{}|{}|{}",
                    int(0)?.unwrap_or_default(),
                    int(1)?.unwrap_or_default(),
                    int(2)?.unwrap_or_default(),
                    detail.unwrap_or_default()
                );
            }
        }
        crate::exec::Dialect::Postgres => {
            let mut lines = Vec::with_capacity(rows.len());
            for row in rows {
                // `FORMAT JSON` answers one `json` value (Rails prints its text as the line).
                let line = match <String as crate::types::SqlType>::decode(row, 0) {
                    Ok(line) => line,
                    Err(_) => row.get_json(0)?.map(|doc| doc.to_string()),
                };
                lines.push(line.unwrap_or_default());
            }
            plan = crate::exec::pretty_plan("QUERY PLAN", &lines);
        }
    }
    Ok(plan)
}

/// `belongs_to .. required`: whether the parent the key names is missing. A `NULL` key (or one
/// `NULL` component of a composite key) is missing and sends nothing. A key this write sets, or
/// any key of a new record, is looked up by one `SELECT` of the parent; an unchanged key of a
/// stored record is not, unless `always` (Rails `belongs_to_required_validates_foreign_key`). The
/// relation's `scope` applies to the lookup.
#[doc(hidden)]
pub async fn parent_missing<M: Model, P: Keyed + Model, E: Executor>(
    draft: &crate::model::Draft<'_, M>,
    db: &E,
    columns: &[&'static str],
    also_changed: &[&'static str],
    always: bool,
    scope: Option<fn(Query<P>) -> Query<P>>,
) -> Result<bool> {
    let mut values = Vec::with_capacity(columns.len());
    for column in columns {
        match draft.__core.effective(column) {
            Some(bind) if !matches!(bind, Bind::Null(_)) => values.push(bind),
            _ => return Ok(true),
        }
    }
    // `also_changed`: columns that choose the parent table (a polymorphic type), not values.
    let changed = draft.record().is_none()
        || columns
            .iter()
            .chain(also_changed)
            .any(|c| draft.__core.changes(c));
    if !changed && !always {
        return Ok(false);
    }
    // The relation's scope narrows what counts as the parent (Rails loads it through the reflection).
    let mut ast = match scope {
        Some(scope) => scope(Query::<P>::new()).into_ast(),
        None => SelectAst::new(P::TABLE, Vec::new()),
    };
    for (key, bind) in P::KEY_COLUMNS.iter().zip(values) {
        ast.and_filter(Node::column(P::TABLE, key).binary(BinOp::Eq, Node::Bind(bind)));
    }
    Ok(!exists_rows::<E>(ast, false, db).await?)
}

/// The scope `S` widened by one optional table `X`.
type Added<S, X> = <S as crate::scope::Scope>::Plus<Opt<X>>;

/// Rails `order_values |= args`: an order term already there is not added again.
fn dedup_order(order: &mut Vec<crate::ast::OrderAst>) {
    let mut kept: Vec<crate::ast::OrderAst> = Vec::with_capacity(order.len());
    for term in order.drain(..) {
        if !kept.contains(&term) {
            kept.push(term);
        }
    }
    *order = kept;
}

/// `AND` a condition onto the filter; a lifted association (Rails `where.associated` /
/// `where.missing`) is joined first and its joined table tested.
fn and_cond(ast: &mut SelectAst, node: Node, lifts: Vec<crate::expr::Lift>) {
    for lift in lifts {
        let alias = (lift.push)(ast, lift.missing);
        let column = Node::column(alias, lift.column);
        ast.and_filter(if lift.missing {
            Node::IsNull(Box::new(column))
        } else {
            Node::IsNotNull(Box::new(column))
        });
    }
    ast.and_filter(node);
}
