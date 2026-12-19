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
    type Plus<N>: Scope;
}

/// The scope of a query that reads more than eight tables (EP, D248; eight is the typed limit of
/// D217): nothing is `Within` it, so a column of a further table does not compile.
pub struct ScopeFull;

impl Scope for ScopeFull {
    type Plus<N> = ScopeFull;
}

/// A left-joined table: its columns are nullable in projections.
pub struct Opt<T>(PhantomData<fn() -> T>);

/// The scope of `Model::query()` for a model with `default_eager_load` (D1348): the model and the
/// tables its eager relations joined (`E` is the tuple of their targets). A condition on one of
/// them type-checks, as Rails' `default_scope { includes(..).references(..) }` lets
/// `where(authors: { .. })` follow. A later `joins` grows it like the model's own scope (the
/// eager tables drop out; the join is the same `JOIN`). `unscoped()` is a plain `Query<M>`,
/// which has no eager join, so a condition on the table does not type-check there.
pub struct Eagered<M, E>(PhantomData<fn() -> (M, E)>);

impl<M: Model, E> Scope for Eagered<M, E> {
    type Plus<N> = (M, N);
}

/// Witness: the model of an [`Eagered`] scope.
pub struct EagerSelf;
/// Witness: the `K`th eager table of an [`Eagered`] scope (left-joined, so nullable).
pub struct EagerAt<const K: usize>;

impl<M: Model, E> Within<Eagered<M, E>, EagerSelf> for M {
    type Null = NotNull;
}

impl<M, A> Within<Eagered<M, (A,)>, EagerAt<0>> for A {
    type Null = Nullable;
}

impl<M, A, B> Within<Eagered<M, (A, B)>, EagerAt<0>> for A {
    type Null = Nullable;
}

impl<M, A, B> Within<Eagered<M, (A, B)>, EagerAt<1>> for B {
    type Null = Nullable;
}

impl<M, A, B, C> Within<Eagered<M, (A, B, C)>, EagerAt<0>> for A {
    type Null = Nullable;
}

impl<M, A, B, C> Within<Eagered<M, (A, B, C)>, EagerAt<1>> for B {
    type Null = Nullable;
}

impl<M, A, B, C> Within<Eagered<M, (A, B, C)>, EagerAt<2>> for C {
    type Null = Nullable;
}

/// The scope of an aggregate over `S`: never NULL because of an outer join
/// (`COUNT` over no rows is 0).
pub struct Agg<S>(PhantomData<fn() -> S>);

/// The scope of a window function evaluated over the rows of a query with scope
/// `S`: it belongs to exactly that query.
pub struct Over<S>(PhantomData<fn() -> S>);

/// Witness: a window function of this query.
pub struct InWindow;

#[diagnostic::do_not_recommend]
impl<S> Within<S, InWindow> for Over<S> {
    type Null = NotNull;
}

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

#[diagnostic::do_not_recommend]
impl<S, X, Y, I, J> Within<S, Both<I, J>> for (X, Y)
where
    X: Within<S, I>,
    Y: Within<S, J>,
{
    type Null = <X::Null as Nullability>::Or<Y::Null>;
}

/// Witness: the one table of a one-column group is in scope (`GROUP BY CUBE ((a))`, D566).
pub struct One<I>(PhantomData<fn() -> I>);
/// Witness: all three tables of a three-column group are in scope (D566).
pub struct Three<I, J, K>(PhantomData<Of<(I, J, K)>>);
/// Witness: all four tables of a four-column group are in scope (D566).
pub struct Four<I, J, K, L>(PhantomData<Of<(I, J, K, L)>>);

/// A type-level witness that owns no value of `T`.
type Of<T> = fn() -> T;

#[diagnostic::do_not_recommend]
impl<S, X, I> Within<S, One<I>> for (X,)
where
    X: Within<S, I>,
{
    type Null = X::Null;
}

#[diagnostic::do_not_recommend]
impl<S, X, Y, Z, I, J, K> Within<S, Three<I, J, K>> for (X, Y, Z)
where
    X: Within<S, I>,
    Y: Within<S, J>,
    Z: Within<S, K>,
{
    type Null = <<X::Null as Nullability>::Or<Y::Null> as Nullability>::Or<Z::Null>;
}

#[diagnostic::do_not_recommend]
impl<S, X, Y, Z, V, I, J, K, L> Within<S, Four<I, J, K, L>> for (X, Y, Z, V)
where
    X: Within<S, I>,
    Y: Within<S, J>,
    Z: Within<S, K>,
    V: Within<S, L>,
{
    type Null =
        <<<X::Null as Nullability>::Or<Y::Null> as Nullability>::Or<Z::Null> as Nullability>::Or<
            V::Null,
        >;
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
within_pos!(7, 0, [A, B, C, D, E, F, G], A);
within_pos!(7, 1, [A, B, C, D, E, F, G], B);
within_pos!(7, 2, [A, B, C, D, E, F, G], C);
within_pos!(7, 3, [A, B, C, D, E, F, G], D);
within_pos!(7, 4, [A, B, C, D, E, F, G], E);
within_pos!(7, 5, [A, B, C, D, E, F, G], F);
within_pos!(7, 6, [A, B, C, D, E, F, G], G);
within_opt!(7, 1, [A, B, C, D, E, F, G], B, (A, Opt<B>, C, D, E, F, G));
within_opt!(7, 2, [A, B, C, D, E, F, G], C, (A, B, Opt<C>, D, E, F, G));
within_opt!(7, 3, [A, B, C, D, E, F, G], D, (A, B, C, Opt<D>, E, F, G));
within_opt!(7, 4, [A, B, C, D, E, F, G], E, (A, B, C, D, Opt<E>, F, G));
within_opt!(7, 5, [A, B, C, D, E, F, G], F, (A, B, C, D, E, Opt<F>, G));
within_opt!(7, 6, [A, B, C, D, E, F, G], G, (A, B, C, D, E, F, Opt<G>));
within_pos!(8, 0, [A, B, C, D, E, F, G, H], A);
within_pos!(8, 1, [A, B, C, D, E, F, G, H], B);
within_pos!(8, 2, [A, B, C, D, E, F, G, H], C);
within_pos!(8, 3, [A, B, C, D, E, F, G, H], D);
within_pos!(8, 4, [A, B, C, D, E, F, G, H], E);
within_pos!(8, 5, [A, B, C, D, E, F, G, H], F);
within_pos!(8, 6, [A, B, C, D, E, F, G, H], G);
within_pos!(8, 7, [A, B, C, D, E, F, G, H], H);
within_opt!(
    8,
    1,
    [A, B, C, D, E, F, G, H],
    B,
    (A, Opt<B>, C, D, E, F, G, H)
);
within_opt!(
    8,
    2,
    [A, B, C, D, E, F, G, H],
    C,
    (A, B, Opt<C>, D, E, F, G, H)
);
within_opt!(
    8,
    3,
    [A, B, C, D, E, F, G, H],
    D,
    (A, B, C, Opt<D>, E, F, G, H)
);
within_opt!(
    8,
    4,
    [A, B, C, D, E, F, G, H],
    E,
    (A, B, C, D, Opt<E>, F, G, H)
);
within_opt!(
    8,
    5,
    [A, B, C, D, E, F, G, H],
    F,
    (A, B, C, D, E, Opt<F>, G, H)
);
within_opt!(
    8,
    6,
    [A, B, C, D, E, F, G, H],
    G,
    (A, B, C, D, E, F, Opt<G>, H)
);
within_opt!(
    8,
    7,
    [A, B, C, D, E, F, G, H],
    H,
    (A, B, C, D, E, F, G, Opt<H>)
);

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
scope_plus!([A, B, C, D, E, F]);
scope_plus!([A, B, C, D, E, F, G]);

// Eight tables is the largest typed scope (D217): one more table is `ScopeFull`.
impl<A, B, C, D, E, F, G, H> Scope for (A, B, C, D, E, F, G, H) {
    type Plus<N> = ScopeFull;
}

// -- Scope keys (D71.1) ------------------------------------------------------
//
// `Cond<A> & Cond<A>` stays `Cond<A>`. Stable Rust cannot ask whether two generic
// types are equal, so every model carries a type-level key (`#[model]` writes a
// 64-bit hash of its table name as 32 base-4 digit types) and `SameKey` compares
// two keys digit by digit. Scopes that are not a single model have the key
// `Never`, which equals nothing: their union stays a pair, as before.

/// A type-level boolean.
pub trait Bool {
    /// `A` when true, `B` when false.
    type If<A, B>;
    /// Both true.
    type And<O: Bool>: Bool;
}

/// Type-level true.
pub struct True;
/// Type-level false.
pub struct False;

impl Bool for True {
    type If<A, B> = A;
    type And<O: Bool> = O;
}

impl Bool for False {
    type If<A, B> = B;
    type And<O: Bool> = Self;
}

/// The key identifying a scope's table; written by `#[model]`.
pub trait ScopeKey {
    type Key;
}

/// Whether two keys are equal.
pub trait SameKey<O> {
    type Out: Bool;
}

/// One hex digit `D` followed by the rest `R` of a key.
pub struct H<D, R>(PhantomData<fn() -> (D, R)>);
/// The end of a key.
pub struct End;
/// The key of a scope that is not a single table.
pub struct Never;

impl<D, R, D2, R2> SameKey<H<D2, R2>> for H<D, R>
where
    D: SameKey<D2>,
    R: SameKey<R2>,
{
    type Out = <D::Out as Bool>::And<R::Out>;
}

impl<D, R> SameKey<Never> for H<D, R> {
    type Out = False;
}

impl SameKey<Self> for End {
    type Out = True;
}

impl<X> SameKey<X> for Never {
    type Out = False;
}

/// The scope of `a & b` or `a | b`: `A` when both read the same single table,
/// otherwise both.
pub type Union<A, B> =
    <<<A as ScopeKey>::Key as SameKey<<B as ScopeKey>::Key>>::Out as Bool>::If<A, (A, B)>;

/// A base-4 digit of a scope key.
pub struct Q0;
/// A base-4 digit of a scope key.
pub struct Q1;
/// A base-4 digit of a scope key.
pub struct Q2;
/// A base-4 digit of a scope key.
pub struct Q3;

macro_rules! digit_eq {
    ($($a:ident $b:ident => $out:ident;)+) => {
        $(impl SameKey<$b> for $a {
            type Out = $out;
        })+
    };
}

digit_eq! {
    Q0 Q0 => True;
    Q0 Q1 => False;
    Q0 Q2 => False;
    Q0 Q3 => False;
    Q1 Q0 => False;
    Q1 Q1 => True;
    Q1 Q2 => False;
    Q1 Q3 => False;
    Q2 Q0 => False;
    Q2 Q1 => False;
    Q2 Q2 => True;
    Q2 Q3 => False;
    Q3 Q0 => False;
    Q3 Q1 => False;
    Q3 Q2 => False;
    Q3 Q3 => True;
}

impl ScopeKey for () {
    type Key = Never;
}

impl<S> ScopeKey for Agg<S> {
    type Key = Never;
}

impl<T> ScopeKey for Opt<T> {
    type Key = Never;
}

impl<S> ScopeKey for Over<S> {
    type Key = Never;
}

macro_rules! tuple_key {
    ($($t:ident),+) => {
        impl<$($t),+> ScopeKey for ($($t,)+) {
            type Key = Never;
        }
    };
}

tuple_key!(A, B);
tuple_key!(A, B, C);
tuple_key!(A, B, C, D);
tuple_key!(A, B, C, D, E);
tuple_key!(A, B, C, D, E, F);
tuple_key!(A, B, C, D, E, F, G);
tuple_key!(A, B, C, D, E, F, G, J);
