//! Keyset pagination (a seek after a cursor), the stable alternative to `OFFSET`.
//!
//! A [`Keyset`] is an ordered tuple of terms (`created_at DESC, id DESC`). `Query::keyset`
//! orders the query by them and, given the cursor of the last row already seen, adds the
//! condition "strictly after that row in this order". The cursor is a plain tuple of the
//! terms' values.
//!
//! The condition is written in the expanded form, `a > $1 OR (a = $2 AND id > $3)`, never as
//! a row-value comparison `(a, id) > ($1, $2)`: row values mix directions and NULLs badly,
//! and SQLite and Postgres disagree about both.
//!
//! * **Total order.** The terms must contain the model's whole primary key, so no two rows
//!   tie and no row is skipped or repeated between pages. [`Keyset::by`] checks it (a miss is
//!   `Error::Configuration` when the query runs); [`Keyset::by_unique`] takes a unique column
//!   that is not the key and trusts the caller.
//! * **NULLs.** A nullable term sorts its NULLs *last* in either direction unless it says
//!   `.nulls_first()`; the placement is written into the `ORDER BY` (`NULLS LAST`), so both
//!   dialects agree. Its cursor component is an `Option`; `None` is the NULL group, whose
//!   rows are told apart by the next term.

use std::marker::PhantomData;

use super::Query;
use crate::ast::{BinOp, Node, Nulls, OrderAst};
use crate::error::Result;
use crate::exec::Executor;
use crate::expr::Sort;
use crate::load::LoadSet;
use crate::model::{Keyed, Model};
use crate::types::{Bind, NotNull, Nullable, SqlType};

/// One term of a keyset order, resolved.
#[derive(Clone, Debug)]
pub struct Term {
    order: OrderAst,
    nullable: bool,
}

/// One `ORDER BY` term a keyset can seek over: `Book::created_at.desc()`, `Book::id.asc()`.
/// `Value` is the cursor component: the column's type, or an `Option` of it when the column
/// is nullable.
#[doc(hidden)]
pub trait KeyTerm<M> {
    /// The cursor component.
    type Value: Clone + Send + Sync;
    #[doc(hidden)]
    fn into_term(self) -> Term;
    /// The component as a bind; `None` is NULL.
    #[doc(hidden)]
    fn bind(value: &Self::Value) -> Option<Bind>;
}

impl<M, T: SqlType> KeyTerm<M> for Sort<M, (T, NotNull)> {
    type Value = T;
    fn into_term(self) -> Term {
        let mut order = self.into_order();
        order.nulls = None;
        Term {
            order,
            nullable: false,
        }
    }
    fn bind(value: &T) -> Option<Bind> {
        Some(value.to_bind())
    }
}

impl<M, T: SqlType> KeyTerm<M> for Sort<M, (T, Nullable)> {
    type Value = Option<T>;
    fn into_term(self) -> Term {
        let mut order = self.into_order();
        order.nulls = Some(order.nulls.unwrap_or(Nulls::Last));
        Term {
            order,
            nullable: true,
        }
    }
    fn bind(value: &Option<T>) -> Option<Bind> {
        value.as_ref().map(SqlType::to_bind)
    }
}

/// A tuple of one to four [`KeyTerm`]s.
#[doc(hidden)]
pub trait KeyTerms<M> {
    /// The tuple of the terms' cursor components.
    type Cursor: Clone + Send + Sync;
    #[doc(hidden)]
    fn into_terms(self) -> Vec<Term>;
    #[doc(hidden)]
    fn binds(cursor: &Self::Cursor) -> Vec<Option<Bind>>;
}

macro_rules! key_terms {
    ($(($t:ident, $i:tt)),+) => {
        impl<M, $($t: KeyTerm<M>),+> KeyTerms<M> for ($($t,)+) {
            type Cursor = ($($t::Value,)+);
            fn into_terms(self) -> Vec<Term> {
                vec![$(self.$i.into_term()),+]
            }
            fn binds(cursor: &Self::Cursor) -> Vec<Option<Bind>> {
                vec![$($t::bind(&cursor.$i)),+]
            }
        }
    };
}
key_terms!((A, 0));
key_terms!((A, 0), (B, 1));
key_terms!((A, 0), (B, 1), (C, 2));
key_terms!((A, 0), (B, 1), (C, 2), (D, 3));

/// An order to page through: the terms, and the type of their cursor `C`.
pub struct Keyset<M, C> {
    terms: Vec<Term>,
    binds: fn(&C) -> Vec<Option<Bind>>,
    invalid: Option<String>,
    _marker: PhantomData<fn() -> M>,
}

impl<M, C> Clone for Keyset<M, C> {
    fn clone(&self) -> Self {
        Self {
            terms: self.terms.clone(),
            binds: self.binds,
            invalid: self.invalid.clone(),
            _marker: PhantomData,
        }
    }
}

impl<M: Model, C> Keyset<M, C> {
    /// An order whose last term is a unique column other than the primary key (one with a
    /// unique index). The uniqueness is the caller's promise: it is not checked.
    pub fn by_unique<T: KeyTerms<M, Cursor = C>>(terms: T) -> Self {
        Self {
            terms: terms.into_terms(),
            binds: T::binds,
            invalid: None,
            _marker: PhantomData,
        }
    }
}

impl<M: Keyed, C> Keyset<M, C> {
    /// An order over one to four terms, which must include every column of the primary key
    /// (put it last: `(Book::created_at.desc(), Book::id.desc())`). That makes the order
    /// total, so a seek never skips or repeats a row. A key that is missing makes the query
    /// fail with `Error::Configuration`.
    pub fn by<T: KeyTerms<M, Cursor = C>>(terms: T) -> Self {
        let terms = terms.into_terms();
        let named = |column: &str| {
            terms.iter().any(|term| {
                matches!(&term.order.expr, Node::Column { table, column: c }
                    if *table == M::TABLE && *c == column)
            })
        };
        let invalid = (!M::KEY_COLUMNS.iter().all(|column| named(column))).then(|| {
            format!(
                "a keyset over {} must include its whole primary key ({}) so that the order is total; use `Keyset::by_unique` for another unique column",
                M::NAME,
                M::KEY_COLUMNS.join(", ")
            )
        });
        Self {
            terms,
            binds: T::binds,
            invalid,
            _marker: PhantomData,
        }
    }
}

/// The condition "strictly after `cursor`" for `terms`, in the expanded form.
fn after(terms: &[Term], binds: &[Option<Bind>]) -> Node {
    let mut any = Node::Const(false);
    let mut equal = Node::Const(true);
    for (term, bind) in terms.iter().zip(binds) {
        let column = term.order.expr.clone();
        let op = if term.order.desc {
            BinOp::Lt
        } else {
            BinOp::Gt
        };
        let nulls_last = term.order.nulls != Some(Nulls::First);
        let (past, same) = match bind {
            Some(bind) => {
                let value = || Box::new(Node::Bind(bind.clone()));
                let mut past = Node::Binary(Box::new(column.clone()), op, value());
                if term.nullable && nulls_last {
                    past = past.or(Node::IsNull(Box::new(column.clone())));
                }
                (past, Node::Binary(Box::new(column), BinOp::Eq, value()))
            }
            None => {
                let past = if nulls_last {
                    Node::Const(false)
                } else {
                    Node::IsNotNull(Box::new(column.clone()))
                };
                (past, Node::IsNull(Box::new(column)))
            }
        };
        any = any.or(equal.clone().and(past));
        equal = equal.and(same);
    }
    any
}

impl<M: Model, S, L> Query<M, S, L> {
    /// Page through the query in the keyset's order. The keyset's order replaces any other;
    /// the filter stays. `after` seeks past a cursor; `page` reads a page and the cursor of
    /// the next one.
    pub fn keyset<C: Clone + Send + Sync>(self, keyset: &Keyset<M, C>) -> KeysetQuery<M, S, L, C> {
        KeysetQuery {
            query: self,
            keyset: keyset.clone(),
            after: None,
        }
    }
}

/// A query ordered by a [`Keyset`], optionally past a cursor ([`Query::keyset`]).
pub struct KeysetQuery<M, S, L, C> {
    query: Query<M, S, L>,
    keyset: Keyset<M, C>,
    after: Option<C>,
}

/// One keyset page: its rows and the cursor of the next page (`None` on the last page).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeysetPage<T, C> {
    /// The rows of this page, in the keyset's order.
    pub items: Vec<T>,
    /// The cursor to pass to `after` for the next page; `None` when no row follows.
    pub next: Option<C>,
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L, C: Clone + Send + Sync> KeysetQuery<M, S, L, C> {
    /// Only the rows strictly after this cursor. `None` is the first page, so the `next` of
    /// the previous page goes in as it is.
    #[must_use]
    pub fn after(mut self, cursor: impl Into<Option<C>>) -> Self {
        self.after = cursor.into();
        self
    }

    /// At most `n` rows (`page` reads one more to know whether a next page exists).
    #[must_use]
    pub fn limit(mut self, n: u64) -> Self {
        self.query = self.query.limit(n);
        self
    }

    /// The ordinary query this stands for.
    #[must_use]
    pub fn into_query(self) -> Query<M, S, L> {
        let Self {
            mut query,
            keyset,
            after: cursor,
        } = self;
        if let Some(message) = &keyset.invalid {
            query.ast.invalid = Some(message.clone());
        }
        query.ast.order = keyset.terms.iter().map(|t| t.order.clone()).collect();
        query.ast.reordering = true;
        if let Some(cursor) = &cursor {
            let binds = (keyset.binds)(cursor);
            query.ast.and_filter(after(&keyset.terms, &binds));
        }
        query
    }

    /// The rows after the cursor, in order, without a next cursor.
    pub async fn all<E: Executor>(self, db: &E) -> Result<Vec<L::Output>>
    where
        L: LoadSet<M>,
    {
        self.into_query().__in_all(db).await
    }

    /// One page: the rows and the cursor of the next page. `cursor_of` reads the cursor from
    /// a row (`|book| (book.created_at, book.id)`); its type is the keyset's, so a wrong
    /// column type does not compile. The cursor is `None` when fewer rows than the limit
    /// are left; without a `limit` the page is everything after the cursor.
    pub async fn page<E: Executor>(
        self,
        db: &E,
        cursor_of: impl Fn(&L::Output) -> C,
    ) -> Result<KeysetPage<L::Output, C>>
    where
        L: LoadSet<M>,
    {
        let mut query = self.into_query();
        let limit = query.ast.limit;
        if let Some(n) = limit {
            query.ast.limit = Some(n.saturating_add(1));
        }
        let mut items = query.__in_all(db).await?;
        let mut next = None;
        if let Some(n) = limit.and_then(|n| usize::try_from(n).ok())
            && items.len() > n
        {
            items.truncate(n);
            next = items.last().map(&cursor_of);
        }
        Ok(KeysetPage { items, next })
    }
}
