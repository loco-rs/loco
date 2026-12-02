//! Scope checking (SPEC §3.4): which tables an expression may mention is part of the
//! query's type. `T: Within<S, I>` reads "table `T` is part of scope `S`"; `I` is an
//! inferred witness and is never written by hand.

use std::marker::PhantomData;

use crate::model::Model;
use crate::types::{NotNull, Nullability, Nullable};

/// `Self` is part of the scope `S`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not part of this query (scope `{S}`); join it or use a relation condition",
    label = "this condition or expression reads `{Self}`, which the query does not"
)]
pub trait Within<S, I> {
    /// Whether values read from `Self` can be NULL because of an outer join.
    type Null: Nullability;
}

/// A scope that can grow by a join.
pub trait Scope {
    /// The scope with `N` appended.
    type Plus<N>;
}

/// A left-joined table: its columns are nullable in projections.
pub struct Opt<T>(PhantomData<fn() -> T>);

/// The scope of an aggregate over `S`: never NULL because of an outer join
/// (`COUNT` over no rows is 0).
pub struct Agg<S>(PhantomData<fn() -> S>);

/// Witness: the scope is the model itself.
pub struct Same;
/// Witness: position `K` of a scope of `N` tables.
pub struct Pos<const N: usize, const K: usize>;
/// Witness: position `K` of a scope of `N` tables, left-joined.
pub struct OptPos<const N: usize, const K: usize>;
/// Witness: both halves of a two-table condition are in scope.
pub struct Both<I, J>(PhantomData<fn() -> (I, J)>);
/// Witness: the expression reads no table.
pub struct NoScope;
/// Witness: an aggregate whose argument is in scope.
pub struct InAgg<I>(PhantomData<fn() -> I>);

impl<M: Model> Within<M, Same> for M {
    type Null = NotNull;
}

impl<M: Model> Scope for M {
    type Plus<N> = (M, N);
}

#[diagnostic::do_not_recommend]
impl<S> Within<S, NoScope> for () {
    type Null = NotNull;
}

#[diagnostic::do_not_recommend]
impl<S, T, I> Within<S, InAgg<I>> for Agg<T>
where
    T: Within<S, I>,
{
    type Null = NotNull;
}

impl<S, X, Y, I, J> Within<S, Both<I, J>> for (X, Y)
where
    X: Within<S, I>,
    Y: Within<S, J>,
{
    type Null = <X::Null as Nullability>::Or<Y::Null>;
}

macro_rules! within_pos {
    ($n:literal, $k:literal, [$($all:ident),+], $sel:ident) => {
        impl<$($all),+> Within<($($all,)+), Pos<$n, $k>> for $sel {
            type Null = NotNull;
        }
    };
}

macro_rules! within_opt {
    ($n:literal, $k:literal, [$($all:ident),+], $sel:ident, $scope:ty) => {
        impl<$($all),+> Within<$scope, OptPos<$n, $k>> for $sel {
            type Null = Nullable;
        }
    };
}

within_pos!(2, 0, [A, B], A);
within_pos!(2, 1, [A, B], B);
within_opt!(2, 1, [A, B], B, (A, Opt<B>));

within_pos!(3, 0, [A, B, C], A);
within_pos!(3, 1, [A, B, C], B);
within_pos!(3, 2, [A, B, C], C);
within_opt!(3, 1, [A, B, C], B, (A, Opt<B>, C));
within_opt!(3, 2, [A, B, C], C, (A, B, Opt<C>));

within_pos!(4, 0, [A, B, C, D], A);
within_pos!(4, 1, [A, B, C, D], B);
within_pos!(4, 2, [A, B, C, D], C);
within_pos!(4, 3, [A, B, C, D], D);
within_opt!(4, 1, [A, B, C, D], B, (A, Opt<B>, C, D));
within_opt!(4, 2, [A, B, C, D], C, (A, B, Opt<C>, D));
within_opt!(4, 3, [A, B, C, D], D, (A, B, C, Opt<D>));

within_pos!(5, 0, [A, B, C, D, E], A);
within_pos!(5, 1, [A, B, C, D, E], B);
within_pos!(5, 2, [A, B, C, D, E], C);
within_pos!(5, 3, [A, B, C, D, E], D);
within_pos!(5, 4, [A, B, C, D, E], E);
within_opt!(5, 1, [A, B, C, D, E], B, (A, Opt<B>, C, D, E));
within_opt!(5, 2, [A, B, C, D, E], C, (A, B, Opt<C>, D, E));
within_opt!(5, 3, [A, B, C, D, E], D, (A, B, C, Opt<D>, E));
within_opt!(5, 4, [A, B, C, D, E], E, (A, B, C, D, Opt<E>));

within_pos!(6, 0, [A, B, C, D, E, F], A);
within_pos!(6, 1, [A, B, C, D, E, F], B);
within_pos!(6, 2, [A, B, C, D, E, F], C);
within_pos!(6, 3, [A, B, C, D, E, F], D);
within_pos!(6, 4, [A, B, C, D, E, F], E);
within_pos!(6, 5, [A, B, C, D, E, F], F);
within_opt!(6, 1, [A, B, C, D, E, F], B, (A, Opt<B>, C, D, E, F));
within_opt!(6, 2, [A, B, C, D, E, F], C, (A, B, Opt<C>, D, E, F));
within_opt!(6, 3, [A, B, C, D, E, F], D, (A, B, C, Opt<D>, E, F));
within_opt!(6, 4, [A, B, C, D, E, F], E, (A, B, C, D, Opt<E>, F));
within_opt!(6, 5, [A, B, C, D, E, F], F, (A, B, C, D, E, Opt<F>));
// TODO(spec §3.4): scopes of 7 and 8 tables.

macro_rules! scope_plus {
    ([$($all:ident),+]) => {
        impl<$($all),+> Scope for ($($all,)+) {
            type Plus<N> = ($($all,)+ N,);
        }
    };
}

scope_plus!([A, B]);
scope_plus!([A, B, C]);
scope_plus!([A, B, C, D]);
scope_plus!([A, B, C, D, E]);
