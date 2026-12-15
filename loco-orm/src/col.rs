//! S13 spike: a column as a value of one generic type, so that a column adds no impl block.
//!
//! `Col<M, L, I>` is the `I`-th column of model `M`, labelled by the impl-free decoy enum `L`
//! (which makes diagnostics print `post::title`). Its type, nullability and name come from
//! `M::Cols` (a tuple of [`Rw`] / [`Ro`] entries) and `M::COLUMN_NAMES`, both written in the
//! model's own `impl Model`.

use core::marker::PhantomData;

use crate::expr::{ArithRhs, Comparand, Expr, IntoExpr};
use crate::model::{Column, Model};
use crate::types::{Nullability, SqlType};

/// The `I`-th plain column of `M`, labelled `L`.
#[doc(hidden)]
pub struct Col<M, L, const I: usize>(PhantomData<fn() -> (M, L)>);

impl<M, L, const I: usize> Col<M, L, I> {
    /// The column value.
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}
impl<M, L, const I: usize> Default for Col<M, L, I> {
    fn default() -> Self {
        Self::new()
    }
}
impl<M, L, const I: usize> Clone for Col<M, L, I> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M, L, const I: usize> Copy for Col<M, L, I> {}
impl<M, L, const I: usize> core::fmt::Debug for Col<M, L, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Col")
    }
}

/// `Cols` entry: a settable column of Rust type `T` and nullability `N`.
#[doc(hidden)]
pub struct Rw<T, N>(PhantomData<fn() -> (T, N)>);
/// `Cols` entry: a read-only column (the key, a lock version, `readonly`).
#[doc(hidden)]
pub struct Ro<T, N>(PhantomData<fn() -> (T, N)>);
/// Marker: the column may be written.
#[doc(hidden)]
pub struct Yes;
/// Marker: the column may not be written.
#[doc(hidden)]
pub struct No;

/// What a `Cols` entry says about its column.
#[doc(hidden)]
pub trait ColSpec {
    type Type: SqlType;
    type Null: Nullability;
    type Perm;
}
impl<T: SqlType, N: Nullability> ColSpec for Rw<T, N> {
    type Type = T;
    type Null = N;
    type Perm = Yes;
}
impl<T: SqlType, N: Nullability> ColSpec for Ro<T, N> {
    type Type = T;
    type Null = N;
    type Perm = No;
}

/// `M::Cols` is a tuple; `Nth<I>` picks its `I`-th entry.
#[doc(hidden)]
pub trait Nth<const I: usize> {
    type At;
}
include!("col_nth.rs");

impl<M, L, const I: usize> Column for Col<M, L, I>
where
    M: Model,
    L: 'static,
    M::Cols: Nth<I>,
    <M::Cols as Nth<I>>::At: ColSpec,
{
    type Model = M;
    type Type = <<M::Cols as Nth<I>>::At as ColSpec>::Type;
    type Null = <<M::Cols as Nth<I>>::At as ColSpec>::Null;
    const NAME: &'static str = M::COLUMN_NAMES[I];
}

/// A column `set_some` and `will_change` may write.
#[doc(hidden)]
pub trait Settable {}
impl<M, L, const I: usize> Settable for Col<M, L, I>
where
    M: Model,
    L: 'static,
    M::Cols: Nth<I>,
    <M::Cols as Nth<I>>::At: ColSpec<Perm = Yes>,
{
}
impl<M, L, const I: usize> crate::write::Assignable for Col<M, L, I>
where
    M: Model,
    L: 'static,
    M::Cols: Nth<I>,
    <M::Cols as Nth<I>>::At: ColSpec<Perm = Yes>,
{
}
/// A column `will_change` may mark (the settable ones and the transients).
#[doc(hidden)]
pub trait Willable {}
impl<C: Settable> Willable for C {}

/// A required column is set: the bound on a `NewX` slot (the slot is `Set` once the setter ran).
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "cannot create the record: required column `{L}` is not set",
    label = "call `.{L}(..)` before `.create(..)`"
)]
pub trait IsSet<L> {}
impl<L> IsSet<L> for crate::write::Set {}

/// `col.eq(v)` and friends: the per-column operand check of a plain column, written once.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "column `{L}` is `{T}`; it cannot be compared with `{Self}`",
    label = "expected `{T}` or an expression of that type"
)]
pub trait ColOrdered<L, T, C, W, O>: Sized {
    fn __cond(self, col: C, op: crate::expr::Cmp) -> crate::expr::Cond<O>;
}
#[diagnostic::do_not_recommend]
impl<L, C, V, W> ColOrdered<L, <C as IntoExpr>::Type, C, W, V::Out> for V
where
    C: IntoExpr,
    V: Comparand<C, W>,
{
    fn __cond(self, col: C, op: crate::expr::Cmp) -> crate::expr::Cond<V::Out> {
        crate::expr::compare_ordered(col, op, self)
    }
}

macro_rules! cmp_methods {
    ($($name:ident $op:ident),*) => {$(
        #[allow(clippy::should_implement_trait)]
        pub fn $name<V, O, W>(self, rhs: V) -> crate::expr::Cond<O>
        where
            V: ColOrdered<L, <Self as IntoExpr>::Type, Self, W, O>,
        {
            rhs.__cond(self, crate::expr::Cmp::$op)
        }
    )*};
}
impl<M, L, const I: usize> Col<M, L, I>
where
    Self: Column,
{
    cmp_methods!(eq Eq, ne Ne, gt Gt, ge Ge, lt Lt, le Le);
}

macro_rules! arith_ops {
    ($($tr:ident $m:ident $op:ident),*) => {$(
        impl<M, L, const I: usize, R> core::ops::$tr<R> for Col<M, L, I>
        where
            Self: Column,
            R: ArithRhs<Self>,
        {
            type Output = Expr<R::Out, R::Ty, <<Self as Column>::Null as Nullability>::Or<R::Null>>;
            fn $m(self, rhs: R) -> Self::Output {
                crate::expr::arithmetic(self, crate::expr::Arith::$op, rhs)
            }
        }
    )*};
}
arith_ops!(Add add Add, Sub sub Sub, Mul mul Mul, Div div Div, Rem rem Mod);
