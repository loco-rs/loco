//! Statement cache (SPEC §7.10, D230): Rails' `StatementCache.create(conn) { |params| .. }`.
//!
//! The query is built once with typed [`Param`] slots, rendered once per dialect into SQL text
//! and a bind template, and every [`StatementCache::execute`] sends the same text with the
//! caller's values in the slots. The text is shared (`Arc`), not re-rendered; the values of one
//! call never reach the next.
//!
//! ```
//! # use loco_orm::prelude::*; use loco_orm::statement_cache::StatementCache; #[model] struct Book { id: Id<Book>, name: String }
//! # fn main() {} async fn run(db: Db) -> Result<()> {
//! let by_name = StatementCache::<Book, (String,)>::new(|(name,)| {
//!     Book::filter(Book::name.eq(name))
//! });
//! let books = by_name.execute(("my book".to_owned(),)).on(&db).await?;
//! # Ok(()) }
//! ```

use std::marker::PhantomData;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::ast::{Node, SelectAst, SqlText, Statement};
use crate::error::{Dialect, Error, Result};
use crate::exec::Executor;
use crate::expr::{Fragment, IntoExpr, Operand};
use crate::model::Model;
use crate::query::Query;
use crate::types::{Bind, Id, NotNull, SqlType, Uuid};

/// A value the statement is called with: a slot of the cached query, filled by
/// [`StatementCache::execute`] (Rails `params.bind`). It stands where a value of `T` goes.
#[derive(Debug)]
#[doc(hidden)]
pub struct Param<T> {
    slot: usize,
    _type: PhantomData<fn() -> T>,
}

impl<T> Clone for Param<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Param<T> {}

impl<T> Param<T> {
    const fn at(slot: usize) -> Self {
        Self {
            slot,
            _type: PhantomData,
        }
    }
}

/// The types a [`Param`] can stand for. Each has a distinct stand-in value per slot, which is
/// how the renderer's output is searched for the placeholders that belong to a slot.
#[doc(hidden)]
pub trait ParamType: SqlType {
    /// The stand-in for `slot`: no real value is equal to it.
    fn probe(slot: usize) -> Self;
}

impl ParamType for i16 {
    fn probe(slot: usize) -> Self {
        i16::MIN + i16::try_from(slot).unwrap_or(0)
    }
}
impl ParamType for i32 {
    fn probe(slot: usize) -> Self {
        i32::MIN + i32::try_from(slot).unwrap_or(0)
    }
}
impl ParamType for i64 {
    fn probe(slot: usize) -> Self {
        i64::MIN + i64::try_from(slot).unwrap_or(0)
    }
}
impl ParamType for String {
    fn probe(slot: usize) -> Self {
        format!("\u{0}loco-param-{slot}")
    }
}
impl ParamType for Uuid {
    fn probe(slot: usize) -> Self {
        Uuid::from_u128(u128::MAX - slot as u128)
    }
}
impl<M: 'static, K: ParamType> ParamType for Id<M, K> {
    fn probe(slot: usize) -> Self {
        Self::new(K::probe(slot))
    }
}

impl<X, T> crate::expr::ArithRhs<X> for Param<T>
where
    T: ParamType,
    X: IntoExpr,
    X::Type: crate::expr::Common<T>,
{
    type Out = X::Scope;
    type Null = NotNull;
    type Ty = <X::Type as crate::expr::Common<T>>::Out;
    fn arith_node(self) -> Fragment {
        Fragment(Node::Bind(T::probe(self.slot).to_bind()))
    }
}

impl<X, T> Operand<X, T> for Param<T>
where
    T: ParamType,
    X: IntoExpr<Type = T>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(T::probe(self.slot).to_bind()))
    }
}

/// The values a cached statement is called with: a tuple of [`ParamType`]s (`()`, `(A,)`,
/// `(A, B)`, `(A, B, C)`).
#[doc(hidden)]
pub trait Params: Sized {
    /// The slots the build closure receives.
    type Slots;
    /// A slot for each position.
    fn slots() -> Self::Slots;
    /// The stand-in bind of each position.
    fn probes() -> Vec<Bind>;
    /// The binds of one call.
    fn binds(self) -> Vec<Bind>;
}

impl Params for () {
    type Slots = ();
    fn slots() -> Self::Slots {}
    fn probes() -> Vec<Bind> {
        Vec::new()
    }
    fn binds(self) -> Vec<Bind> {
        Vec::new()
    }
}

macro_rules! params_tuple {
    ($(($t:ident, $v:ident, $i:tt)),+) => {
        impl<$($t: ParamType),+> Params for ($($t,)+) {
            type Slots = ($(Param<$t>,)+);
            fn slots() -> Self::Slots {
                ($(Param::<$t>::at($i),)+)
            }
            fn probes() -> Vec<Bind> {
                vec![$($t::probe($i).to_bind()),+]
            }
            fn binds(self) -> Vec<Bind> {
                let ($($v,)+) = self;
                vec![$($v.to_bind()),+]
            }
        }
    };
}
params_tuple!((A, a, 0));
params_tuple!((A, a, 0), (B, b, 1));
params_tuple!((A, a, 0), (B, b, 1), (C, c, 2));

/// One rendered statement: the shared SQL text and which bind of it is which slot.
struct Template {
    sql: SqlText,
    binds: Vec<Slot>,
    skip_cache: bool,
    reports: Vec<crate::ast::AssociationUse>,
}

enum Slot {
    Fixed(Bind),
    Param(usize),
}

/// A query built once, rendered once per dialect, and run any number of times with fresh
/// values (Rails `ActiveRecord::StatementCache`).
pub struct StatementCache<M: Model, A: Params> {
    ast: SelectAst,
    templates: [Mutex<Option<Arc<Template>>>; 2],
    renders: AtomicUsize,
    _args: PhantomData<fn(A) -> M>,
}

#[loco_orm_macros::terminals]
impl<M: Model, A: Params> StatementCache<M, A> {
    /// Build the cached query. `build` runs once, now, with a slot for each value the
    /// statement will be called with.
    pub fn new<S>(build: impl FnOnce(A::Slots) -> Query<M, S>) -> Self {
        Self {
            ast: build(A::slots()).into_ast(),
            templates: [Mutex::new(None), Mutex::new(None)],
            renders: AtomicUsize::new(0),
            _args: PhantomData,
        }
    }

    /// How many times the SQL was rendered: once per dialect it ran on, however many
    /// statements it sent.
    #[must_use]
    pub fn renders(&self) -> usize {
        self.renders.load(Ordering::Relaxed)
    }

    // reason: the render runs under the lock so concurrent first callers render once.
    #[allow(clippy::significant_drop_tightening)]
    fn template(&self, dialect: Dialect) -> Result<Arc<Template>> {
        let cell = &self.templates[usize::from(dialect == Dialect::Postgres)];
        let mut cell = match cell.lock() {
            Ok(cell) => cell,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(template) = cell.as_ref() {
            return Ok(template.clone());
        }
        let rendered = crate::render::select(&self.ast, dialect)?;
        self.renders.fetch_add(1, Ordering::Relaxed);
        let probes = A::probes();
        let mut found = vec![false; probes.len()];
        let binds = rendered
            .binds
            .iter()
            .map(|bind| match probes.iter().position(|p| p == bind) {
                Some(slot) => {
                    found[slot] = true;
                    Slot::Param(slot)
                }
                None => Slot::Fixed(bind.clone()),
            })
            .collect();
        if found.iter().any(|f| !f) {
            return Err(Error::Configuration(
                "a StatementCache parameter is never used by the query".into(),
            ));
        }
        let template = Arc::new(Template {
            sql: rendered.sql,
            binds,
            skip_cache: rendered.skip_cache,
            reports: rendered.reports,
        });
        *cell = Some(template.clone());
        Ok(template)
    }

    /// Run the statement with `args` in its slots: the rows it finds, decoded as `M`.
    ///
    /// # Errors
    /// The database's, or `Error::Configuration` when the query never uses a parameter.
    pub async fn execute<E: Executor>(&self, args: A, db: &E) -> Result<Vec<M>> {
        if self.ast.is_empty_set() {
            return Ok(Vec::new());
        }
        let template = self.template(db.dialect())?;
        let values = args.binds();
        let statement = Statement {
            reports: template.reports.clone(),
            skip_cache: template.skip_cache,
            ..Statement::new(
                template.sql.clone(),
                template
                    .binds
                    .iter()
                    .map(|slot| match slot {
                        Slot::Fixed(bind) => bind.clone(),
                        Slot::Param(i) => values[*i].clone(),
                    })
                    .collect(),
            )
        };
        let rows = db.__fetch(statement).await?;
        rows.iter().map(|row| M::__found(row, 0)).collect()
    }
}
