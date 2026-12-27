//! A column as a value of one generic type, so that a column adds no impl block.
//!
//! `Col<M, L, G, J>` is column `G * 32 + J` of model `M`, labelled by the impl-free decoy enum `L`
//! (which makes diagnostics print `post::title`). Its type, nullability and name come from
//! `M::Cols` (a tuple of groups of [`Rw`] / [`Ro`] entries) and `M::COLUMN_NAMES`, both written in the
//! model's own `impl Model`.

use core::marker::PhantomData;

use crate::expr::{ArithRhs, Comparand, Expr, IntoExpr};
use crate::model::{Column, Model};
use crate::types::{Nullability, SqlType};

/// Column `G * 32 + J` of `M`, labelled `L`.
#[doc(hidden)]
pub struct Col<M, L, const G: usize, const J: usize>(PhantomData<fn() -> (M, L)>);

impl<M, L, const G: usize, const J: usize> Col<M, L, G, J> {
    /// The column value.
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}
impl<M, L, const G: usize, const J: usize> Default for Col<M, L, G, J> {
    fn default() -> Self {
        Self::new()
    }
}
impl<M, L, const G: usize, const J: usize> Clone for Col<M, L, G, J> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<M, L, const G: usize, const J: usize> Copy for Col<M, L, G, J> {}
impl<M, L, const G: usize, const J: usize> core::fmt::Debug for Col<M, L, G, J> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Col")
    }
}

/// `Cols` entry: a settable column of Rust type `T` and nullability `N`. `G` is what `Some(..)`
/// holds when it is set: the clear text of an `#[encrypts]` column, `T` for every other.
#[doc(hidden)]
#[allow(clippy::type_complexity, reason = "a marker, never named by a user")]
pub struct Rw<T, N, G = T>(PhantomData<fn() -> (T, N, G)>);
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
    type Given: crate::expr::Given<Self::Type>;
    type Null: Nullability;
    type Perm;
}
impl<T: SqlType, N: Nullability, G: crate::expr::Given<T>> ColSpec for Rw<T, N, G> {
    type Type = T;
    type Given = G;
    type Null = N;
    type Perm = Yes;
}
impl<T: SqlType, N: Nullability> ColSpec for Ro<T, N> {
    type Type = T;
    type Given = T;
    type Null = N;
    type Perm = No;
}

/// The spec of a column that may be written (not the key or the lock version).
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "cannot write column `{L}` of `{M}`: it has no setter",
    label = "the key and the lock version have no setter"
)]
pub trait WriteOk<M, L> {}
impl<M, L, T: SqlType, N: Nullability, G> WriteOk<M, L> for Rw<T, N, G> {}

/// A tuple of at most 32 entries; `Nth<I>` picks its `I`-th entry.
#[doc(hidden)]
pub trait Nth<const I: usize> {
    type At;
}
include!("col_nth.rs");

/// `M::Cols` is a tuple of groups of at most 32 specs: `Spec<G, J>` is the `J`-th of group `G`.
#[doc(hidden)]
pub trait Spec<const G: usize, const J: usize> {
    type Is: ColSpec;
}
impl<C, const G: usize, const J: usize> Spec<G, J> for C
where
    C: Nth<G>,
    <C as Nth<G>>::At: Nth<J>,
    <<C as Nth<G>>::At as Nth<J>>::At: ColSpec,
{
    type Is = <<C as Nth<G>>::At as Nth<J>>::At;
}

impl<M, L, const G: usize, const J: usize> Column for Col<M, L, G, J>
where
    M: Model,
    L: 'static,
    M::Cols: Spec<G, J>,
    <M::Cols as Spec<G, J>>::Is: ColSpec,
{
    type Model = M;
    type Type = <<M::Cols as Spec<G, J>>::Is as ColSpec>::Type;
    type Given = <<M::Cols as Spec<G, J>>::Is as ColSpec>::Given;
    type Null = <<M::Cols as Spec<G, J>>::Is as ColSpec>::Null;
    type Label = L;
    const NAME: &'static str = M::COLUMN_NAMES[G * 32 + J];
}

/// A `#[transient]` attribute: `will_change` marks it changed under the name `FORCED`.
#[doc(hidden)]
pub trait Virtual: crate::model::Column {
    /// The name its forced change is held under (`~~name`).
    const FORCED: &'static str;
}

/// A column `set`, `set_some` and `will_change` may write (the transients too).
#[doc(hidden)]
pub trait Settable {}
impl<M, L, const G: usize, const J: usize> Settable for Col<M, L, G, J>
where
    M: Model,
    L: 'static,
    M::Cols: Spec<G, J>,
    <M::Cols as Spec<G, J>>::Is: WriteOk<M, L>,
{
}
impl<M, L, const G: usize, const J: usize> crate::write::Assignable for Col<M, L, G, J>
where
    M: Model,
    L: 'static,
    M::Cols: Spec<G, J>,
    <M::Cols as Spec<G, J>>::Is: WriteOk<M, L>,
{
}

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
impl<M, L, const G: usize, const J: usize> Col<M, L, G, J>
where
    Self: Column,
{
    cmp_methods!(eq Eq, ne Ne, gt Gt, ge Ge, lt Lt, le Le);
}

macro_rules! arith_ops {
    ($($tr:ident $m:ident $op:ident),*) => {$(
        impl<M, L, const G: usize, const J: usize, R> core::ops::$tr<R> for Col<M, L, G, J>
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
