//! `INSERT … ON CONFLICT (target) DO UPDATE`: `Post::upsert(row)` and
//! `Post::upsert_all(rows)`, then the unique columns, then what a conflict does.
//!
//! ```
//! # use loco_orm::prelude::*; use loco_orm::excluded; #[model] struct Book { id: Id<Book>, author_id: i64, name: String } #[model] struct Counter { id: Id<Counter>, name: String, hits: i64 }
//! # fn main() {} async fn run(rows: Vec<Book>, row: Counter, tx: Transaction<'_>, db: Db) -> Result<()> {
//! // update every column the rows set, except the conflict target and the key
//! Book::upsert_all(rows).on_conflict((Book::author_id, Book::name)).update_all_columns().run().on(&tx).await?;
//! // or name the columns, or compute them from the stored and the proposed value
//! Counter::upsert(row).on_conflict(Counter::name).set(Counter::hits, Counter::hits + excluded(Counter::hits)).run().on(&db).await?;
//! # Ok(()) }
//! ```
//!
//! The conflict target is a typed set of columns; Rails' `unique_by:` names the index and looks its
//! columns up, here the columns are named directly (a partial index adds `.target_where(..)`).
//! Rails' rule for `updated_at` holds: it moves only when a value the conflict writes changes.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::marker::PhantomData;

use crate::ast::{BinOp, ConflictAction, ConflictAst, InsertAst, Node};
use crate::error::Result;
use crate::exec::{Executor, MultiStatement, Suits};
use crate::expr::{AssignExpr, Expr, IntoCond, Operand, Plain};
use crate::model::{Column, Model, Writable};
use crate::scope::Within;
use crate::types::{Bind, NotNull, Nullable, Timestamp};
use crate::write::{bind_limit, column_names, plan_statements, stamp_bind, NewRow};

type Tag<T> = PhantomData<fn() -> T>;

/// A list of columns of `M`: one column, or a tuple of up to five.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column, or a tuple of columns, of `{M}`",
    label = "expected `{M}::column` or `({M}::a, {M}::b)`"
)]
#[doc(hidden)]
pub trait ColumnSet<M: Model> {
    /// The column names, in the order given.
    #[doc(hidden)]
    fn __names(&self) -> Vec<&'static str>;
}

impl<M: Model, C: Column<Model = M>> ColumnSet<M> for C {
    fn __names(&self) -> Vec<&'static str> {
        vec![C::NAME]
    }
}

macro_rules! column_tuples {
    ($(($($c:ident),+)),+ $(,)?) => {$(
        impl<M: Model, $($c: Column<Model = M>),+> ColumnSet<M> for ($($c,)+) {
            fn __names(&self) -> Vec<&'static str> {
                vec![$($c::NAME),+]
            }
        }
    )+};
}
column_tuples!((A), (A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));

/// The value an upsert proposed for `column`: `excluded.column`. Only meaningful inside
/// [`UpsertOn::set`], [`UpsertOn::filter`].
#[must_use]
pub fn excluded<C: Column>(column: C) -> Expr<C::Model, C::Type, C::Null> {
    let _ = column;
    Expr::from_node(Node::column("excluded", C::NAME))
}

/// Cardinality: one row (`Post::upsert`); runs on any executor and returns an `Option`.
#[derive(Clone, Copy, Debug)]
pub struct Single(());
/// Cardinality: many rows (`Post::upsert_all`); runs in a transaction.
#[derive(Clone, Copy, Debug)]
pub struct Bulk(());

/// State: what a conflict does is not chosen yet.
#[derive(Clone, Copy, Debug)]
pub struct Pending(());
/// State: a conflict updates every column the rows set (`update_all_columns`).
#[derive(Clone, Copy, Debug)]
pub struct Updating(());
/// State: a conflict copies the proposed value into the named columns and no others
/// (`update(cols)`, Rails' `update_only:`).
#[derive(Clone, Copy, Debug)]
pub struct Copying(());
/// State: a conflict runs the given assignments (`set(col, value)`, Rails' `on_duplicate:`).
#[derive(Clone, Copy, Debug)]
pub struct Setting(());
/// State: a conflict is skipped (`ignore`).
#[derive(Clone, Copy, Debug)]
pub struct Ignoring(());

mod sealed {
    pub trait Sealed {}
    impl Sealed for super::Pending {}
    impl Sealed for super::Updating {}
    impl Sealed for super::Copying {}
    impl Sealed for super::Setting {}
    impl Sealed for super::Ignoring {}
}

/// A state that can still gain an `update(cols)`: none, or `update` already. Rails raises
/// `ArgumentError` for `update_only:` together with `on_duplicate:`; here `set` leaves
/// `Setting`, which has no `update`, so the pair does not compile.
#[diagnostic::on_unimplemented(
    message = "`update(cols)` (Rails `update_only:`) cannot follow `set` or `update_all_columns` (Rails `on_duplicate:`)",
    label = "an upsert either copies the named columns or runs assignments"
)]
#[doc(hidden)]
pub trait CanCopy: sealed::Sealed {}
impl CanCopy for Pending {}
impl CanCopy for Copying {}

/// A state that can still gain a `set(col, value)` (or `update_all_columns`): not after
/// `update(cols)`.
#[diagnostic::on_unimplemented(
    message = "`set` / `update_all_columns` (Rails `on_duplicate:`) cannot follow `update(cols)` (Rails `update_only:`)",
    label = "an upsert either copies the named columns or runs assignments"
)]
#[doc(hidden)]
pub trait CanSet: sealed::Sealed {}
impl CanSet for Pending {}
impl CanSet for Updating {}
impl CanSet for Setting {}

/// A conflict that updates.
pub trait Updates: sealed::Sealed {}
impl Updates for Updating {}
impl Updates for Copying {}
impl Updates for Setting {}

/// A state that can run.
#[doc(hidden)]
pub trait Ready: sealed::Sealed {}
impl Ready for Updating {}
impl Ready for Copying {}
impl Ready for Setting {}
impl Ready for Ignoring {}

/// Rows to upsert, from `Post::upsert(row)` / `Post::upsert_all(rows)`. Name the unique
/// columns with [`on_conflict`](Self::on_conflict).
#[must_use = "an upsert does nothing until `.run()` or `.returning()` is awaited"]
pub struct Upsert<M, R> {
    rows: Vec<Vec<(&'static str, Bind)>>,
    record: Option<bool>,
    refused: Option<crate::error::Error>,
    _marker: Tag<(M, R)>,
}

impl<M: Writable, R> Upsert<M, R> {
    #[doc(hidden)]
    pub fn __new<I>(rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: NewRow<M>,
    {
        Self {
            rows: rows
                .into_iter()
                .map(|row| {
                    let mut values = NewRow::__values(row);
                    // The base of a family has no type to give, and a stored row keeps its own.
                    crate::write::sti_type::<M>(&mut values);
                    values
                })
                .collect(),
            record: None,
            refused: None,
            _marker: PhantomData,
        }
    }

    /// [`__new`](Self::__new) for `Post::upsert` and `Post::upsert_all`: the rows start with the default scope's values.
    #[doc(hidden)]
    pub fn __of_model<I>(rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: NewRow<M>,
    {
        let mut this = Self::__new(rows);
        if M::SCOPED {
            for row in &mut this.rows {
                crate::write::default_values::<M>(row);
            }
        }
        this
    }

    pub(crate) fn __refused(mut self, refused: Option<crate::error::Error>) -> Self {
        self.refused = refused;
        self
    }

    /// Rails' `record_timestamps:` option: set (or leave) the managed timestamps of this
    /// upsert whatever the model's `#[model(record_timestamps = ..)]` says.
    pub const fn record_timestamps(mut self, record: bool) -> Self {
        self.record = Some(record);
        self
    }

    /// The expression of a unique expression index a conflict is decided by:
    /// `.on_conflict_expr(lower(Book::external_id))` is
    /// `ON CONFLICT (lower("external_id"))`, Rails' `unique_by: :index_books_on_lower_external_id`.
    /// The database matches it to the index; one that matches none is its error. Rows are not
    /// collapsed by target value, since it is not a column of the row.
    pub fn on_conflict_expr<X>(self, target: X) -> UpsertOn<M, Pending, R>
    where
        X: crate::expr::IntoExpr<Scope = M>,
    {
        UpsertOn {
            rows: self.rows,
            record: self.record,
            refused: self.refused,
            target: Vec::new(),
            target_exprs: vec![target.into_node()],
            target_where: None,
            copy: Vec::new(),
            all: false,
            sets: Vec::new(),
            filter: None,
            _marker: PhantomData,
        }
    }

    /// The columns of the unique index (or primary key) a conflict is decided by:
    /// `.on_conflict(Book::isbn)` or `.on_conflict((Book::author_id, Book::name))`. The
    /// order does not matter.
    #[allow(clippy::needless_pass_by_value)]
    pub fn on_conflict<C: ColumnSet<M>>(self, target: C) -> UpsertOn<M, Pending, R> {
        UpsertOn {
            rows: self.rows,
            record: self.record,
            refused: self.refused,
            target: target.__names(),
            target_exprs: Vec::new(),
            target_where: None,
            copy: Vec::new(),
            all: false,
            sets: Vec::new(),
            filter: None,
            _marker: PhantomData,
        }
    }
}

/// An upsert with its conflict target; `S` says what a conflict does.
#[must_use = "an upsert does nothing until `.run()` or `.returning()` is awaited"]
pub struct UpsertOn<M, S, R> {
    rows: Vec<Vec<(&'static str, Bind)>>,
    record: Option<bool>,
    refused: Option<crate::error::Error>,
    target: Vec<&'static str>,
    target_exprs: Vec<Node>,
    target_where: Option<Node>,
    copy: Vec<&'static str>,
    all: bool,
    sets: Vec<(&'static str, Node)>,
    filter: Option<Node>,
    _marker: Tag<(M, S, R)>,
}

impl<M: Writable, S, R> UpsertOn<M, S, R> {
    /// Rails' `record_timestamps:` option; see [`Upsert::record_timestamps`].
    pub const fn record_timestamps(mut self, record: bool) -> Self {
        self.record = Some(record);
        self
    }

    fn into_state<T>(self) -> UpsertOn<M, T, R> {
        UpsertOn {
            rows: self.rows,
            record: self.record,
            refused: self.refused,
            target: self.target,
            target_exprs: self.target_exprs,
            target_where: self.target_where,
            copy: self.copy,
            all: self.all,
            sets: self.sets,
            filter: self.filter,
            _marker: PhantomData,
        }
    }

    /// The predicate of a partial unique index: the conflict only applies to rows it
    /// holds for (`ON CONFLICT (cols) WHERE cond`).
    pub fn target_where<W, I>(mut self, cond: W) -> Self
    where
        W: IntoCond<M, I>,
    {
        self.target_where = Some(cond.into_cond_node());
        self
    }

    /// [`target_where`](Self::target_where) as the SQL text of the index's own predicate, for a partial index
    /// whose predicate the database must find again in the statement (`ON CONFLICT (sku) WHERE active`). A typed
    /// condition binds its values, and SQLite and PostgreSQL only match an index predicate written out
    /// (Rails copies the predicate of the index named by `unique_by:`).
    pub fn target_where_sql(mut self, predicate: &str) -> Self {
        self.target_where = Some(crate::ast::Node::Fragment {
            text: predicate.to_owned(),
            binds: Vec::new(),
            retryable: false,
        });
        self
    }
}

impl<M: Writable, S: CanCopy, R> UpsertOn<M, S, R> {
    /// On a conflict set these columns to the proposed values (`col = excluded.col`)
    /// and no others (Rails `update_only:`). Not together with `set` or
    /// `update_all_columns` (Rails' `on_duplicate:`): that does not compile.
    #[allow(clippy::needless_pass_by_value)]
    pub fn update<C: ColumnSet<M>>(mut self, columns: C) -> UpsertOn<M, Copying, R> {
        for name in columns.__names() {
            if !self.copy.contains(&name) {
                self.copy.push(name);
            }
        }
        self.into_state()
    }
}

impl<M: Writable, S: CanSet, R> UpsertOn<M, S, R> {
    /// On a conflict set every column the rows set to its proposed value, except the
    /// conflict target, the key, `#[column(readonly)]` columns and a `created_at` no row gave (Rails' default for `upsert_all`).
    pub fn update_all_columns(mut self) -> UpsertOn<M, Updating, R> {
        self.all = true;
        self.into_state()
    }

    /// On a conflict set `column` to a value, `None` (NULL) or an expression, which may read
    /// the stored row (`Counter::hits`) and the proposed one ([`excluded`]). A later call for
    /// the same column replaces the earlier.
    pub fn set<C, V, W, O, I>(mut self, column: C, value: V) -> UpsertOn<M, Setting, R>
    where
        C: Column<Model = M>,
        V: SetValue<C, C::Type, C::Null, (W, O)>,
        O: Within<M, I>,
    {
        let _ = column;
        self.sets.retain(|(name, _)| *name != C::NAME);
        let value = match value.set_node() {
            Node::Bind(bind) if M::NORMALIZES => Node::Bind(M::__normalize(C::NAME, bind)),
            other => other,
        };
        self.sets.push((C::NAME, value));
        self.into_state()
    }
}

/// What `set` accepts for a column, by its nullability (as the changeset setters do):
/// a NOT NULL column takes a value or an expression that cannot be NULL, a nullable one
/// also `Some(value)` and `None`. `W` ends in the tables the value reads, which callers scope.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "column `{C}` is `{T}`; it cannot take `{Self}`",
    label = "expected a `{T}` value or an expression of that type",
    note = "a NOT NULL column takes a value or an expression that cannot be NULL; a nullable one also `Some(..)` and `None`"
)]
pub trait SetValue<C: Column, T, N, W> {
    fn set_node(self) -> Node;
}

#[diagnostic::do_not_recommend]
impl<C: Column<Null = NotNull>, V> SetValue<C, C::Type, NotNull, (Plain, V::Out)> for V
where
    V: Operand<C, C::Type, Null = NotNull>,
{
    fn set_node(self) -> Node {
        self.operand_node().0
    }
}

#[diagnostic::do_not_recommend]
impl<C: Column<Null = Nullable>, V, W> SetValue<C, C::Type, Nullable, (W, V::Out)> for V
where
    V: AssignExpr<C, W>,
{
    fn set_node(self) -> Node {
        self.assign_node()
    }
}

impl<M: Writable, R> UpsertOn<M, Pending, R> {
    /// On a conflict keep the stored row (`DO NOTHING`).
    pub fn ignore(self) -> UpsertOn<M, Ignoring, R> {
        self.into_state()
    }
}

impl<M: Writable, S: Updates, R> UpsertOn<M, S, R> {
    /// Only update the stored row when the condition holds (`DO UPDATE … WHERE`); it
    /// may read the stored row and [`excluded`]. A row it rejects is left as it is.
    pub fn filter<W, I>(mut self, cond: W) -> Self
    where
        W: IntoCond<M, I>,
    {
        let node = cond.into_cond_node();
        self.filter = Some(match self.filter.take() {
            Some(earlier) => earlier.and(node),
            None => node,
        });
        self
    }
}

/// Rails raises `ArgumentError` ("No unique index found for ..") before it sends an upsert
/// whose conflict target is not the primary key or a unique index. The target is read once
/// per pool and kept when it passes; a failing target is checked again on the next call, so a
/// migration that adds the index is seen.
async fn check_target<M: Model, E: Executor>(
    target: &[&'static str],
    partial: bool,
    db: &E,
) -> Result<()> {
    use crate::migrate::reflect::Reflect;
    if target.is_empty() {
        return Ok(());
    }
    let key = format!("{}\u{1f}{}\u{1f}{partial}", M::TABLE, target.join(","));
    if db.__target_verified(&key) {
        return Ok(());
    }
    let mut wanted = target.to_vec();
    wanted.sort_unstable();
    let same = |columns: &[String]| {
        let mut columns: Vec<&str> = columns.iter().map(String::as_str).collect();
        columns.sort_unstable();
        columns == wanted
    };
    let schema = db.schema();
    let mut found = !partial && same(&schema.primary_key_of::<M>().await?);
    if !found {
        found = schema
            .conflict_indexes(M::TABLE)
            .await?
            .iter()
            .any(|index| {
                index.expressions.is_empty()
                    && index.where_clause.is_some() == partial
                    && same(&index.columns)
            });
    }
    if !found {
        return Err(crate::error::Error::Configuration(format!(
            "No unique index found for {}",
            // Rails interpolates the `unique_by` it was given: a name, or an array's inspect.
            if let [one] = target {
                (*one).to_owned()
            } else {
                format!(
                    "[{}]",
                    target
                        .iter()
                        .map(|c| format!(":{c}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        )));
    }
    db.__verified(key);
    Ok(())
}

/// The key a row is deduplicated by: its target values, when it sets all of them.
fn target_key(row: &[(&'static str, Bind)], target: &[&'static str]) -> Option<String> {
    let mut key = String::new();
    for column in target {
        let (_, bind) = row.iter().rev().find(|(name, _)| name == column)?;
        let _ = write!(key, "{bind:?}\u{1f}");
    }
    Some(key)
}

impl<M: Writable, S: Ready, R> UpsertOn<M, S, R> {
    /// Rows with the same target values collapse into the last of them, which is what `update_all_columns` leaves
    /// (a database refuses to touch one row twice in a statement).
    fn deduplicated(
        rows: Vec<Vec<(&'static str, Bind)>>,
        target: &[&'static str],
    ) -> Vec<Vec<(&'static str, Bind)>> {
        let mut seen = HashSet::new();
        let mut kept: Vec<_> = rows
            .into_iter()
            .rev()
            .filter(|row| match target_key(row, target) {
                Some(key) => seen.insert(key),
                None => true,
            })
            .collect();
        kept.reverse();
        kept
    }

    /// `rows` cut where a target comes again, for a statement each: a row then meets what the ones before it wrote,
    /// on PostgreSQL too, which refuses to touch one row twice in a statement.
    fn unrepeated(
        rows: Vec<Vec<(&'static str, Bind)>>,
        target: &[&'static str],
    ) -> Vec<Vec<Vec<(&'static str, Bind)>>> {
        let (mut runs, mut seen) = (vec![Vec::new()], HashSet::new());
        for row in rows {
            if let Some(key) = target_key(&row, target)
                && !seen.insert(key.clone())
            {
                runs.push(Vec::new());
                seen.clear();
                seen.insert(key);
            }
            if let Some(run) = runs.last_mut() {
                run.push(row);
            }
        }
        runs
    }

    /// The `ON CONFLICT` of a statement that inserts `columns`.
    fn conflict(
        &self,
        columns: &[&'static str],
        explicit_stamps: &[&'static str],
        now: Timestamp,
    ) -> ConflictAst {
        let mut copy: Vec<&'static str> = self.copy.clone();
        if self.all {
            self.copy_all(columns, explicit_stamps, &mut copy);
        }
        let mut sets: Vec<(&'static str, Node)> = copy
            .iter()
            .filter(|name| !self.sets.iter().any(|(set, _)| set == *name))
            .map(|name| (*name, Node::column("excluded", name)))
            .collect();
        sets.extend(self.sets.iter().cloned());
        crate::ast::narrow(&mut sets, M::COLUMNS);
        let action = if sets.is_empty() {
            // `ignore`, or nothing is left to write once the target and the key are set aside.
            ConflictAction::Nothing
        } else {
            self.push_update_stamps(&mut sets, now);
            ConflictAction::Update {
                sets,
                filter: self.filter.clone(),
            }
        };
        ConflictAst {
            target: self.target.clone(),
            target_exprs: self.target_exprs.clone(),
            target_where: self.target_where.clone(),
            action,
        }
    }

    /// The columns `all` adds to `copy` for [`Self::conflict`]: every inserted column but the
    /// target, the key, read-only columns and the timestamps Loco stamps itself.
    fn copy_all(
        &self,
        columns: &[&'static str],
        explicit_stamps: &[&'static str],
        copy: &mut Vec<&'static str>,
    ) {
        for column in columns {
            let info = crate::model::column_info(M::COLUMNS, column);
            let keep = !self.target.contains(column)
                && !info.is_some_and(|c| c.primary_key || c.readonly)
                // A `created_at` the caller gave is a key like any other (Rails `updatable_columns` is
                // `keys - readonly - unique_by`); the one Loco stamps itself is not.
                && (!M::CREATED_AT.contains(column) || explicit_stamps.contains(column))
                && (!M::UPDATED_AT.contains(column) || explicit_stamps.contains(column))
                && !copy.contains(column);
            if keep {
                copy.push(column);
            }
        }
    }

    /// The update timestamps of [`Self::conflict`]'s update: each set to now when a written value
    /// changes, else kept.
    fn push_update_stamps(&self, sets: &mut Vec<(&'static str, Node)>, now: Timestamp) {
        // Each update timestamp (`updated_at`, `updated_on`) moves only when a value
        // the conflict writes changes; a value the row gave is kept as given.
        let written = sets.clone();
        // A custom update (`.set`, Rails' `on_duplicate: Arel.sql(..)`) is written as given and
        // touches no timestamp (`postgresql_adapter.rb:672-675`, `sqlite3_adapter.rb:488`).
        let stamps: &[&str] = if self.record.unwrap_or(M::RECORD_TIMESTAMPS) && self.sets.is_empty()
        {
            M::UPDATED_AT
        } else {
            &[]
        };
        for stamp in stamps.iter().copied() {
            if sets.iter().any(|(name, _)| *name == stamp) {
                continue;
            }
            let unchanged = written
                .iter()
                .map(|(name, value)| Node::Distinct {
                    left: Box::new(Node::column(M::TABLE, name)),
                    right: Box::new(value.clone()),
                    negated: true,
                })
                .reduce(|a, b| a.binary(BinOp::And, b));
            if let Some(unchanged) = unchanged {
                sets.push((
                    stamp,
                    Node::Case {
                        operand: None,
                        arms: vec![(unchanged, Node::column(M::TABLE, stamp))],
                        otherwise: Some(Box::new(Node::Bind(stamp_bind(
                            crate::facts::facts::<M>(),
                            stamp,
                            now,
                        )))),
                    },
                ));
            }
        }
    }

    /// Rails: `"Bulk " if inserts.many?`.
    const fn kind(&self) -> crate::ast::StatementKind {
        if self.rows.len() < 2 {
            crate::ast::StatementKind::Upsert
        } else {
            crate::ast::StatementKind::BulkUpsert
        }
    }

    /// Hash the passwords of the rows, before a transaction holds a connection.
    async fn hashed(mut self) -> Result<Self> {
        if let Some(refused) = self.refused.take() {
            return Err(refused);
        }
        self.rows = crate::password::settled_rows::<M, _>(self.rows).await?;
        Ok(self)
    }

    fn statements(
        mut self,
        now: Timestamp,
        limit: usize,
        returning: &[&'static str],
    ) -> crate::error::Result<Vec<InsertAst>> {
        let given = std::mem::take(&mut self.rows);
        let plain = self.sets.is_empty() && self.filter.is_none();
        let ignores = plain && !self.all && self.copy.is_empty();
        // An expression target cannot be read off a row: the database refuses a row it
        // would touch twice.
        let mut rows = if self.all && plain && self.target_exprs.is_empty() {
            Self::deduplicated(given, &self.target)
        } else {
            given
        };
        crate::write::check_rows::<M>(&mut rows)?;
        let runs = if ignores || !self.target_exprs.is_empty() {
            vec![rows]
        } else {
            Self::unrepeated(rows, &self.target)
        };
        let mut out = Vec::new();
        for rows in runs {
            out.extend(plan_statements::<M>(
                rows,
                now,
                limit,
                returning,
                self.record.unwrap_or(M::RECORD_TIMESTAMPS),
                &|columns, explicit| Some(self.conflict(columns, explicit, now)),
            ));
        }
        Ok(out)
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable, S: Ready> UpsertOn<M, S, Bulk> {
    /// Send the rows and return how many were inserted or updated. No rows, no
    /// statement. On a pool, several statements (the bind limit) run in a transaction of
    /// their own; inside a transaction they join it.
    ///
    /// # Errors
    /// `Error::Configuration` ("No unique index found for ..", Rails' `ArgumentError`) when the
    /// target is neither the primary key nor a unique index, before any statement; any database error.
    pub async fn run<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<MultiStatement>,
    {
        check_target::<M, E>(&self.target, self.target_where.is_some(), db).await?;
        let kind = self.kind();
        let asts = self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(db.dialect()), &[])?;
        crate::write::run_asts(asts, db, (M::NAME, kind)).await
    }

    /// Send the rows and return the rows the database stored, in input order. A row a
    /// conflict skipped (`ignore`, or a `filter` that rejected it) is absent.
    pub async fn returning<E>(self, db: &E) -> Result<Vec<M>>
    where
        E: Executor + Suits<MultiStatement>,
    {
        check_target::<M, E>(&self.target, self.target_where.is_some(), db).await?;
        let columns = column_names(crate::facts::facts::<M>());
        let kind = self.kind();
        let asts = self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(db.dialect()), &columns)?;
        crate::write::fetch_asts(
            asts,
            db,
            (M::NAME, kind),
            crate::names::Names::whole::<M>,
            |row| M::__from_row(row, 0),
        )
        .await
    }
}

#[loco_orm_macros::terminals]
impl<M: Writable, S: Ready> UpsertOn<M, S, Single> {
    /// Send the row and return how many rows were inserted or updated (0 or 1).
    pub async fn run<E>(self, db: &E) -> Result<u64>
    where
        E: Executor + Suits<M::Write>,
    {
        check_target::<M, E>(&self.target, self.target_where.is_some(), db).await?;
        let dialect = db.dialect();
        let mut written = 0;
        for ast in self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(dialect), &[])?
        {
            written += db
                .__execute(
                    crate::render::insert(&ast, dialect)?
                        .labelled(M::NAME, crate::ast::StatementKind::Upsert),
                )
                .await?;
        }
        Ok(written)
    }

    /// Send the row and return it as stored, or `None` when a conflict skipped it
    /// (`ignore`, or a `filter` that rejected it).
    pub async fn returning<E>(self, db: &E) -> Result<Option<M>>
    where
        E: Executor + Suits<M::Write>,
    {
        check_target::<M, E>(&self.target, self.target_where.is_some(), db).await?;
        let dialect = db.dialect();
        let columns = column_names(crate::facts::facts::<M>());
        let mut stored = None;
        for ast in self
            .hashed()
            .await?
            .statements(db.now(), bind_limit(dialect), &columns)?
        {
            let rows = db
                .__fetch(
                    crate::render::insert(&ast, dialect)?
                        .labelled(M::NAME, crate::ast::StatementKind::Upsert),
                )
                .await?;
            if let Some(row) = rows.into_iter().next() {
                let row = crate::names::Names::whole::<M>().row(row)?;
                stored = Some(M::__from_row(&row, 0)?);
            }
        }
        Ok(stored)
    }
}
