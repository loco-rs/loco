//! Expressions, comparisons, conditions and orderings.

use std::marker::PhantomData;
use std::ops::{BitAnd, BitOr, Not};

use crate::ast::{
    BinOp, DatePart, FrameBound, FrameUnit, Func, GroupingKind, Node, Nulls, OrderAst, TruncUnit,
    WindowAst,
};
use crate::model::{Column, Model, Morph};
use crate::scope::{Agg, Over, SameKey, ScopeKey, Union, Within};
use crate::types::{
    ArrayItem, BinaryElement, Bind, Date, Decimal, Element, Id, Json, LogicalType, NaiveDateTime,
    NotNull, Nullability, Nullable, SqlType, Time, Timestamp, Uuid,
};

/// Something that renders as a SQL expression with a known scope, type and
/// nullability.
#[doc(hidden)]
pub trait IntoExpr: Sized {
    /// The tables the expression reads: a model, `()` for none, a tuple, or `Agg<_>`.
    type Scope;
    /// The Rust type of a non-null value.
    type Type: SqlType;
    /// Whether the expression can be NULL.
    type Null: Nullability;
    /// The scale of a `#[column(decimal(p, s))]` column ([`Column::SCALE`]).
    #[doc(hidden)]
    const SCALE: Option<u32> = None;
    #[doc(hidden)]
    fn into_node(self) -> Node;
    /// What a projection does to a value read at this expression ([`Column::post`] for a column).
    #[doc(hidden)]
    fn post(value: Self::Type) -> Self::Type {
        value
    }
}

impl<C: Column> IntoExpr for C {
    type Scope = C::Model;
    type Type = C::Type;
    type Null = C::Null;
    const SCALE: Option<u32> = C::SCALE;
    fn into_node(self) -> Node {
        Node::Column {
            table: <C::Model as Model>::TABLE,
            column: C::NAME,
        }
    }
    fn post(value: Self::Type) -> Self::Type {
        C::post(value)
    }
}

/// A typed expression over scope `S`.
pub struct Expr<S, T, N = NotNull> {
    node: Node,
    #[allow(clippy::type_complexity)]
    _marker: PhantomData<fn() -> (S, T, N)>,
}

/// `func(args)` as a typed expression.
pub(crate) fn func_expr<S, T, N>(func: Func, args: Vec<Node>) -> Expr<S, T, N> {
    Expr::from_node(Node::Func(func, args))
}

impl<S, T, N> Expr<S, T, N> {
    /// Whether this is `COUNT(*)`, a calculation on no column.
    pub(crate) const fn is_count_star(&self) -> bool {
        matches!(self.node, Node::CountStar)
    }

    #[must_use]
    pub(crate) fn from_node(node: Node) -> Self {
        Self {
            node,
            _marker: PhantomData,
        }
    }

    /// The Graphviz text of this expression's node tree (Rails `Arel::Visitors::Dot`).
    #[must_use]
    pub fn to_dot(&self) -> String {
        crate::render::dot::text([&self.node], || crate::render::dot::node(&self.node))
    }
}

impl<S, T, N> Clone for Expr<S, T, N> {
    fn clone(&self) -> Self {
        Self::from_node(self.node.clone())
    }
}

impl<S, T: SqlType, N: Nullability> IntoExpr for Expr<S, T, N> {
    type Scope = S;
    type Type = T;
    type Null = N;
    fn into_node(self) -> Node {
        self.node
    }
}

/// A boolean condition over scope `S`.
pub struct Cond<S> {
    node: Node,
    /// `where.associated` / `where.missing`: what a `filter` turns into a join. `node` is always the
    /// whole condition as `EXISTS` (what every other use reads); this says which `AND`ed part Rails joins.
    lifted: Option<Lifted>,
    _marker: PhantomData<fn() -> S>,
}

/// An association condition Rails writes as a join (`joins(:a).where.not(a: { id: nil })`,
/// `left_outer_joins(:a).where(a: { id: nil })`): the join, then the test on the joined table.
#[derive(Clone)]
#[doc(hidden)]
pub struct Lift {
    /// Join the relation's chain (`INNER`, or `LEFT` when `true`); answers the target's name in the query.
    pub(crate) push: fn(&mut crate::ast::SelectAst, bool) -> &'static str,
    /// The target's column the join compares: `IS NULL` for `missing`, `IS NOT NULL` for `associated`.
    pub(crate) column: &'static str,
    pub(crate) missing: bool,
}

/// The `AND`ed parts of a [`Cond`] a join replaces, and the rest.
#[derive(Clone)]
#[doc(hidden)]
pub struct Lifted {
    pub(crate) parts: Vec<Lift>,
    pub(crate) rest: Node,
}

/// The bound values of an `IN` list, as nodes.
fn bind_list<E, T, L>(values: L) -> Vec<Node>
where
    L: IntoIterator,
    L::Item: Value<E, T>,
{
    values
        .into_iter()
        .map(|v| Node::Bind(v.into_bind()))
        .collect()
}

/// The list with the other stored forms of each value after the values given (Rails `process_encrypted_query_argument`).
fn extended(encryption: &crate::types::EncryptedColumn, mut list: Vec<Node>) -> Vec<Node> {
    let forms: Vec<Bind> = list
        .iter()
        .filter_map(|node| match node {
            Node::Bind(bind) => encryption.query_forms(bind),
            _ => None,
        })
        .flatten()
        .collect();
    for form in forms {
        if !list
            .iter()
            .any(|n| matches!(n, Node::Bind(b) if *b == form))
        {
            list.push(Node::Bind(form));
        }
    }
    list
}

impl<S> Cond<S> {
    #[must_use]
    pub(crate) fn from_node(node: Node) -> Self {
        Self {
            node,
            lifted: None,
            _marker: PhantomData,
        }
    }

    /// A condition `filter` writes as a join, and every other use as `node` (an `EXISTS`).
    #[must_use]
    pub(crate) fn lifting(node: Node, lift: Lift) -> Self {
        Self {
            node,
            lifted: Some(Lifted {
                parts: vec![lift],
                rest: Node::Const(true),
            }),
            _marker: PhantomData,
        }
    }

    #[must_use]
    pub(crate) fn node(self) -> Node {
        self.node
    }

    /// The Graphviz text of this expression's node tree (Rails `Arel::Visitors::Dot`).
    #[must_use]
    pub fn to_dot(&self) -> String {
        crate::render::dot::text([&self.node], || crate::render::dot::node(&self.node))
    }

    /// The condition split for `filter`: what stays a `WHERE`, and what becomes a join.
    #[must_use]
    pub(crate) fn parts(self) -> (Node, Vec<Lift>) {
        match self.lifted {
            Some(l) => (l.rest, l.parts),
            None => (self.node, Vec::new()),
        }
    }

    /// A condition every row satisfies.
    #[must_use]
    pub fn always() -> Self {
        Self::from_node(Node::Const(true))
    }

    /// A condition no row satisfies. A query filtered by it sends no SQL.
    #[must_use]
    pub fn never() -> Self {
        Self::from_node(Node::Const(false))
    }

    /// Every condition of the list (`AND`); an empty list is `always()`.
    #[must_use]
    pub fn all_of<L: IntoIterator<Item = Self>>(conditions: L) -> Self {
        Self::from_node(
            conditions
                .into_iter()
                .fold(Node::Const(true), |acc, c| acc.and(c.node)),
        )
    }

    /// Any condition of the list (`OR`); an empty list is `never()`, written `1 = 0` as Rails
    /// writes `where(author: [])`.
    #[must_use]
    pub fn any_of<L: IntoIterator<Item = Self>>(conditions: L) -> Self {
        let mut conditions = conditions.into_iter().peekable();
        if conditions.peek().is_none() {
            return Self::from_node(Node::within(Node::Const(false), Vec::new(), false));
        }
        Self::from_node(conditions.fold(Node::Const(false), |acc, c| acc.or(c.node)))
    }
}

impl<S> Clone for Cond<S> {
    fn clone(&self) -> Self {
        let mut cond = Self::from_node(self.node.clone());
        cond.lifted.clone_from(&self.lifted);
        cond
    }
}

impl<S> IntoExpr for Cond<S> {
    type Scope = S;
    type Type = bool;
    type Null = Nullable;
    fn into_node(self) -> Node {
        self.node
    }
}

/// `a & b`: the two sides may read different tables; the result reads both.
impl<A, B> BitAnd<Cond<B>> for Cond<A>
where
    A: ScopeKey,
    B: ScopeKey,
    A::Key: SameKey<B::Key>,
{
    type Output = Cond<Union<A, B>>;
    fn bitand(self, rhs: Cond<B>) -> Self::Output {
        if self.lifted.is_none() && rhs.lifted.is_none() {
            return Cond::from_node(self.node.and(rhs.node));
        }
        let mut cond = Cond::from_node(self.node.clone().and(rhs.node.clone()));
        let (ln, mut lp) = self.parts();
        let (rn, rp) = rhs.parts();
        lp.extend(rp);
        cond.lifted = Some(Lifted {
            parts: lp,
            rest: ln.and(rn),
        });
        cond
    }
}

/// `a | b`: the two sides may read different tables; the result reads both. Two
/// conditions over the same table stay a condition over that table.
impl<A, B> BitOr<Cond<B>> for Cond<A>
where
    A: ScopeKey,
    B: ScopeKey,
    A::Key: SameKey<B::Key>,
{
    type Output = Cond<Union<A, B>>;
    fn bitor(self, rhs: Cond<B>) -> Self::Output {
        Cond::from_node(self.node.or(rhs.node))
    }
}

impl<S> Not for Cond<S> {
    type Output = Self;
    fn not(self) -> Self {
        Self::from_node(self.node.negate())
    }
}

/// Something accepted where a condition over scope `S` is expected.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a condition over `{S}`",
    label = "not a condition",
    note = "a condition is built from a column constant: `Post::title.eq(\"x\")`, `Post::views.gt(5)`, combined with `&`, `|` and `!` (Rails `where(\"title = 'x'\")` has no text form)",
    note = "for SQL you must write by hand, `raw::condition(..)` is the explicit way"
)]
pub trait IntoCond<S, I>: Sized {
    #[doc(hidden)]
    fn into_cond_node(self) -> Node;
    /// The condition's node when it is a plain one (no association test to join), read without
    /// taking it.
    #[doc(hidden)]
    fn plain_node(&self) -> Option<&Node> {
        None
    }
    /// Whether there is no condition at all (`None`).
    #[doc(hidden)]
    fn is_absent(&self) -> bool {
        false
    }
    /// The condition with the association tests a `filter` joins split off.
    #[doc(hidden)]
    fn into_cond_parts(self) -> (Node, Vec<Lift>) {
        (self.into_cond_node(), Vec::new())
    }
}

/// Witness for `Option<Cond<_>>`.
#[doc(hidden)]
pub struct Maybe<I>(PhantomData<fn() -> I>);

impl<S, I, T: Within<S, I>> IntoCond<S, I> for Cond<T> {
    fn into_cond_node(self) -> Node {
        self.node
    }
    fn plain_node(&self) -> Option<&Node> {
        self.lifted.is_none().then_some(&self.node)
    }
    fn into_cond_parts(self) -> (Node, Vec<Lift>) {
        self.parts()
    }
}

/// Witness for a raw fragment condition ([`crate::raw::condition`]).
#[doc(hidden)]
pub struct RawFragment;

/// A raw fragment as a condition of no scope (Rails `Arel.sql("omg")` given where a node is):
/// it combines with typed conditions (`Cond::all_of`) and goes where a `Cond` is asked for, such
/// as the `ON` of [`join_as`](crate::query::Query::join_as).
impl From<crate::raw::RawCond> for Cond<()> {
    fn from(raw: crate::raw::RawCond) -> Self {
        Self::from_node(raw.into_node())
    }
}

impl<S> IntoCond<S, RawFragment> for crate::raw::RawCond {
    fn into_cond_node(self) -> Node {
        self.into_node()
    }
}

impl<S, I, T: Within<S, I>> IntoCond<S, Maybe<I>> for Option<Cond<T>> {
    fn is_absent(&self) -> bool {
        self.is_none()
    }
    fn into_cond_node(self) -> Node {
        match self {
            Some(cond) => cond.node,
            None => Node::Const(true),
        }
    }
}

/// The right-hand side of a comparison with expression `X` of type `T`: a value of
/// that type, or another expression of that type.
#[diagnostic::on_unimplemented(
    message = "column `{X}` is `{T}`; `{Self}` is not a value or expression of that type",
    label = "expected `{T}` or an expression of that type",
    note = "a non-null column compares with the value itself (`.eq(id)`); `Some(..)` is only for a nullable column, and `None` is `.is_null()` (guide basics, \"Things that look wrong\")"
)]
#[doc(hidden)]
pub trait Operand<X, T> {
    /// The scope of the resulting condition.
    type Out;
    /// Whether the operand can be NULL.
    type Null: Nullability;
    #[doc(hidden)]
    fn operand_node(self) -> Fragment;
    /// Whether an `=`/`<>` against this operand compares the left side as `text[]`: a text
    /// array binds as `text[]`, and PostgreSQL has no `varchar[] = text[]` operator.
    #[doc(hidden)]
    #[must_use]
    fn compares_as_text_array() -> bool {
        false
    }
}

/// The right-hand side of an ordering comparison (`gt`, `ge`, `lt`, `le`): anything
/// [`Operand`] accepts, and also a floating-point expression against an integer one,
/// as in `karma > (SELECT AVG(karma) …)`. The widening is for comparisons only:
/// `set` and `change` take [`Operand`], so a double is never assigned to an integer
/// column. `W` is an inferred witness.
#[diagnostic::on_unimplemented(
    message = "`{X}` cannot be compared with `{Self}`",
    label = "expected a value or expression of the same type, or a `f64` expression for an integer"
)]
#[doc(hidden)]
pub trait Comparand<X: IntoExpr, W> {
    /// The scope of the resulting condition.
    type Out;
    #[doc(hidden)]
    fn comparand_node(self) -> Fragment;
    /// Whether the operand is a text array, so the left side of an equality is cast to `text[]`.
    #[doc(hidden)]
    #[must_use]
    fn compares_as_text_array() -> bool {
        false
    }
}

#[diagnostic::do_not_recommend]
impl<X: IntoExpr, V: Operand<X, X::Type>> Comparand<X, Plain> for V {
    type Out = V::Out;
    fn comparand_node(self) -> Fragment {
        self.operand_node()
    }
    fn compares_as_text_array() -> bool {
        V::compares_as_text_array()
    }
}

/// Witness: a record compared by its key.
#[doc(hidden)]
pub struct ByKey;

/// A record where its key is asked for (Rails `where(author_id: author)`).
#[diagnostic::do_not_recommend]
impl<X, M, K> Comparand<X, ByKey> for &M
where
    M: crate::model::Keyed<Key = K>,
    K: SqlType,
    X: IntoExpr<Type = K>,
{
    type Out = X::Scope;
    fn comparand_node(self) -> Fragment {
        Fragment(Node::Bind(self.key().to_bind()))
    }
}

/// Witness: a `f64` expression compared with an integer one.
#[doc(hidden)]
pub struct Widened;

/// An integer expression against a `f64` one: the database compares them as doubles.
impl<X, S, N> Comparand<X, Widened> for Expr<S, f64, N>
where
    X: IntoExpr,
    X::Type: Integer,
    N: Nullability,
{
    type Out = (X::Scope, S);
    fn comparand_node(self) -> Fragment {
        Fragment(self.node)
    }
}

/// Witness: an integer expression or column of another width compared with an integer one.
#[doc(hidden)]
pub struct IntWidened;

/// Two distinct integer widths, which SQL compares as numbers (`i16`, `i32`, `i64`). The
/// implementations are the six ordered pairs: a type is never its own widening, so the
/// plain [`Operand`] path and this one never both apply.
#[doc(hidden)]
pub trait WidensTo<To> {}
macro_rules! widens {
    ($($a:ty => $($b:ty),+;)+) => { $($(impl WidensTo<$b> for $a {})+)+ };
}
widens! { i16 => i32, i64; i32 => i16, i64; i64 => i16, i32; }

/// An integer expression of another width: the database compares the two as numbers.
impl<X, S, T, N> Comparand<X, IntWidened> for Expr<S, T, N>
where
    X: IntoExpr,
    T: WidensTo<X::Type>,
    N: Nullability,
{
    type Out = (X::Scope, S);
    fn comparand_node(self) -> Fragment {
        Fragment(self.node)
    }
}

/// An integer column of another width.
impl<X, C> Comparand<X, IntWidened> for C
where
    X: IntoExpr,
    C: Column,
    C::Type: WidensTo<X::Type>,
{
    type Out = (X::Scope, C::Model);
    fn comparand_node(self) -> Fragment {
        Fragment(self.into_node())
    }
}

/// Witness: a numeric expression or column of a type the database compares with the
/// left side's (an integer with a decimal, a decimal with a `f64`).
#[doc(hidden)]
pub struct Numeric;

/// A numeric type the database compares with `To` once it is promoted: the pairs that are
/// neither the same type, nor an integer promoted to a decimal or `f64` ([`PromoteTo`]),
/// nor two integers ([`WidensTo`]), nor a `f64` against an integer.
#[doc(hidden)]
pub trait ComparesWith<To> {}
macro_rules! compares_with {
    ($($a:ty => $($b:ty),+;)+) => { $($(impl ComparesWith<$b> for $a {})+)+ };
}
compares_with! { Decimal => i16, i32, i64, f64; f64 => Decimal; }

/// A decimal or `f64` expression against a column of another numeric type.
impl<X, S, T, N> Comparand<X, Numeric> for Expr<S, T, N>
where
    X: IntoExpr,
    T: ComparesWith<X::Type>,
    N: Nullability,
{
    type Out = (X::Scope, S);
    fn comparand_node(self) -> Fragment {
        Fragment(self.node)
    }
}

/// A decimal or `f64` column against an expression of another numeric type.
impl<X, C> Comparand<X, Numeric> for C
where
    X: IntoExpr,
    C: Column,
    C::Type: ComparesWith<X::Type>,
{
    type Out = (X::Scope, C::Model);
    fn comparand_node(self) -> Fragment {
        Fragment(self.into_node())
    }
}

/// A decimal or `f64` value against a column of another numeric type.
macro_rules! numeric_values {
    ($($t:ty),+) => {$(
        impl<X> Comparand<X, Numeric> for $t
        where
            X: IntoExpr,
            $t: ComparesWith<X::Type>,
        {
            type Out = X::Scope;
            fn comparand_node(self) -> Fragment {
                Fragment(Node::Bind(<$t as SqlType>::to_bind(&self)))
            }
        }
    )+};
}
numeric_values!(Decimal, f64);

/// The type of an arithmetic expression over `Self` and `U`: the type itself when both
/// are the same, and the wider of an integer and a decimal or `f64` (a decimal and a
/// `f64` give a `f64`), as SQL promotes them. Two integer widths give the
/// wider one. Integer *values* still only combine with their own type, so a
/// literal like `x * 2` infers.
#[doc(hidden)]
pub trait Common<U> {
    /// The type of the result.
    type Out: SqlType;
}
impl<T: SqlType> Common<T> for T {
    type Out = T;
}
macro_rules! common {
    ($($a:ty, $b:ty => $out:ty;)+) => { $(impl Common<$b> for $a { type Out = $out; })+ };
}
common! {
    i16, Decimal => Decimal; i32, Decimal => Decimal; i64, Decimal => Decimal;
    Decimal, i16 => Decimal; Decimal, i32 => Decimal; Decimal, i64 => Decimal;
    i16, f64 => f64; i32, f64 => f64; i64, f64 => f64;
    f64, i16 => f64; f64, i32 => f64; f64, i64 => f64;
    Decimal, f64 => f64; f64, Decimal => f64;
    i16, i32 => i32; i32, i16 => i32; i16, i64 => i64; i64, i16 => i64;
    i32, i64 => i64; i64, i32 => i64;
}

/// The right-hand side of arithmetic on `X`: a column, an expression, a bound parameter
/// or a value. Unlike [`Operand`] its type may differ from the left side's, and the
/// result takes the type [`Common`] gives the two (`quantity * unit_cost` is a decimal
/// whichever side is the integer).
#[diagnostic::on_unimplemented(
    message = "`{X}` cannot be combined with `{Self}` in arithmetic",
    label = "expected a number of the same type, or a decimal, `f64` or integer to promote"
)]
#[doc(hidden)]
pub trait ArithRhs<X: IntoExpr> {
    /// The scope of the resulting expression.
    type Out;
    /// Whether the operand can be NULL.
    type Null: Nullability;
    /// The type of the result.
    type Ty: SqlType;
    #[doc(hidden)]
    fn arith_node(self) -> Fragment;
}

#[diagnostic::do_not_recommend]
impl<X, C> ArithRhs<X> for C
where
    X: IntoExpr,
    C: Column,
    X::Type: Common<C::Type>,
{
    type Out = (X::Scope, C::Model);
    type Null = C::Null;
    type Ty = <X::Type as Common<C::Type>>::Out;
    fn arith_node(self) -> Fragment {
        Fragment(self.into_node())
    }
}

impl<X, S, U, N> ArithRhs<X> for Expr<S, U, N>
where
    X: IntoExpr,
    N: Nullability,
    X::Type: Common<U>,
{
    type Out = (X::Scope, S);
    type Null = N;
    type Ty = <X::Type as Common<U>>::Out;
    fn arith_node(self) -> Fragment {
        Fragment(self.node)
    }
}

/// A value of the left side's own type.
macro_rules! arith_values {
    ($($t:ty => [$($v:ty),+];)+) => {
        $($(
            impl<X: IntoExpr<Type = $t>> ArithRhs<X> for $v {
                type Out = X::Scope;
                type Null = NotNull;
                type Ty = $t;
                fn arith_node(self) -> Fragment {
                    Fragment(Node::Bind(<$t as SqlType>::into_bind(<$t>::from(self))))
                }
            }
        )+)+
    };
}
arith_values! {
    bool => [bool];
    i16 => [i16];
    i32 => [i32];
    i64 => [i64];
    f32 => [f32];
    String => [String, &str, &String];
    Timestamp => [Timestamp];
    NaiveDateTime => [NaiveDateTime];
    Date => [Date];
    Time => [Time];
    Uuid => [Uuid];
}

impl<X, M, K> ArithRhs<X> for Id<M, K>
where
    M: 'static,
    K: SqlType,
    X: IntoExpr<Type = Self>,
{
    type Out = X::Scope;
    type Null = NotNull;
    type Ty = Self;
    fn arith_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}

/// A decimal or `f64` value: also against an integer (or each other) on the left.
macro_rules! arith_promoting_values {
    ($($t:ty),+) => {
        $(
            impl<X: IntoExpr> ArithRhs<X> for $t
            where
                X::Type: Common<$t>,
            {
                type Out = X::Scope;
                type Null = NotNull;
                type Ty = <X::Type as Common<$t>>::Out;
                fn arith_node(self) -> Fragment {
                    Fragment(Node::Bind(<$t as SqlType>::to_bind(&self)))
                }
            }
        )+
    };
}
arith_promoting_values!(Decimal, f64);

/// An operand as it is rendered. Opaque: code outside this crate can only make one
/// from a bound value.
#[doc(hidden)]
pub struct Fragment(pub(crate) Node);

impl From<Bind> for Fragment {
    fn from(bind: Bind) -> Self {
        Self(Node::Bind(bind))
    }
}

/// The comparison operators `#[model]` generates methods for.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Cmp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

/// The arithmetic operators `#[model]` generates impls for.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl Cmp {
    const fn op(self) -> BinOp {
        match self {
            Self::Eq => BinOp::Eq,
            Self::Ne => BinOp::Ne,
            Self::Gt => BinOp::Gt,
            Self::Ge => BinOp::Ge,
            Self::Lt => BinOp::Lt,
            Self::Le => BinOp::Le,
        }
    }
}

impl Arith {
    const fn op(self) -> BinOp {
        match self {
            Self::Add => BinOp::Add,
            Self::Sub => BinOp::Sub,
            Self::Mul => BinOp::Mul,
            Self::Div => BinOp::Div,
            Self::Mod => BinOp::Mod,
        }
    }
}

/// A plain value for column `X` of type `T`. `Option<_>` is not a `Value`: NULL
/// cannot be given to a NOT NULL column.
#[diagnostic::on_unimplemented(
    message = "column `{X}` is `{T}` and NOT NULL; it cannot take `{Self}`",
    label = "expected a `{T}` value"
)]
#[doc(hidden)]
pub trait Value<X, T> {
    #[doc(hidden)]
    fn into_bind(self) -> Bind;
}

macro_rules! values {
    ($($t:ty => [$($v:ty),+];)+) => {
        $($(
            impl<X: IntoExpr<Type = $t>> Operand<X, $t> for $v {
                type Out = X::Scope;
                type Null = NotNull;
                fn operand_node(self) -> Fragment {
                    Fragment(Node::Bind(<$t as SqlType>::into_bind(<$t>::from(self))))
                }
            }
            impl<X, T> Present<X, T> for $v {}
            impl CaseValue for $v {
                type Scope = ();
                type Type = $t;
                type Null = NotNull;
                fn case_node(self) -> Node {
                    Node::Bind(<$t as SqlType>::into_bind(<$t>::from(self)))
                }
            }
            impl<X> Value<X, $t> for $v {
                fn into_bind(self) -> Bind {
                    <$t as SqlType>::into_bind(<$t>::from(self))
                }
            }
        )+)+
    };
}

values! {
    bool => [bool];
    i16 => [i16];
    i32 => [i32];
    i64 => [i64];
    f32 => [f32];
    f64 => [f64];
    String => [String, &str, &String];
    Vec<u8> => [Vec<u8>, &[u8]];
    Timestamp => [Timestamp];
    NaiveDateTime => [NaiveDateTime];
    Date => [Date];
    Time => [Time];
    Uuid => [Uuid];
    Decimal => [Decimal];
    serde_json::Value => [serde_json::Value];
}

bind_operand!([T: crate::types::AttributeType] crate::types::Attr<T>);

bind_operand!([M: 'static, K: SqlType] Id<M, K>);
impl<X, M, K> Operand<X, Id<M, K>> for &Id<M, K>
where
    M: 'static,
    K: SqlType,
    X: IntoExpr<Type = Id<M, K>>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}
impl<X, M: 'static, K: SqlType> Value<X, Id<M, K>> for &Id<M, K> {
    fn into_bind(self) -> Bind {
        self.to_bind()
    }
}

/// Records where their keys are asked for (Rails `where(author_id: [a, b])`).
#[diagnostic::do_not_recommend]
impl<X, M, K> Value<X, K> for &M
where
    M: crate::model::Keyed<Key = K>,
    K: SqlType,
{
    fn into_bind(self) -> Bind {
        self.key().to_bind()
    }
}

bind_operand!([T] Json<T> [Self: SqlType,]);

bind_operand!([T] crate::types::LenientJson<T> [Self: SqlType,]);

/// `Operand` and `Value` for a type that binds as itself: it compares and assigns against a column of
/// its own type. `[generics]`, the type, then optional extra where-bounds (each ending in a comma).
macro_rules! bind_operand {
    ([$($g:tt)*] $ty:ty $([$($w:tt)*])?) => {
        impl<X, $($g)*> Operand<X, Self> for $ty
        where
            $($($w)*)?
            X: IntoExpr<Type = Self>,
        {
            type Out = X::Scope;
            type Null = NotNull;
            fn operand_node(self) -> Fragment {
                Fragment(Node::Bind(self.to_bind()))
            }
        }
        impl<X, $($g)*> Value<X, Self> for $ty
        $(where $($w)*)?
        {
            fn into_bind(self) -> Bind {
                self.to_bind()
            }
        }
    };
}
pub(crate) use bind_operand;

/// Anything but `Option<_>`: what the setter of a NOT NULL column takes, next to
/// [`Operand`]. It exists for its diagnostic, so it does not look at the type: a
/// value of the wrong type is reported by `Operand`.
#[diagnostic::on_unimplemented(
    message = "column `{X}` is `{T}` and NOT NULL; it cannot take `{Self}`",
    label = "expected a `{T}` value or expression, not an `Option`"
)]
#[doc(hidden)]
pub trait Present<X, T> {}

#[diagnostic::do_not_recommend]
impl<X, T, C: Column> Present<X, T> for C {}
impl<X, T, S, U, N> Present<X, T> for Expr<S, U, N> {}
impl<X, T, M, K> Present<X, T> for Id<M, K> {}
impl<X, T, M, K> Present<X, T> for &Id<M, K> {}
impl<X, T, U> Present<X, T> for Json<U> {}
impl<X, T, A: crate::types::AttributeType> Present<X, T> for crate::types::Attr<A> {}

/// `Self` is accepted where a `T` is expected: itself, and an integer where a decimal or a
/// `f64` is (the database promotes it, as Rails does: `unit_cost * on_hand`). The
/// other direction is not promoted. Integers of different widths are compared by
/// [`Comparand`], which is not an operand, so `set` never narrows.
#[doc(hidden)]
pub trait PromoteTo<T> {}
impl<T> PromoteTo<T> for T {}
macro_rules! promote_to {
    ($($to:ty => $($from:ty),+;)+) => { $($(impl PromoteTo<$to> for $from {})+)+ };
}
promote_to! { Decimal => i16, i32, i64; f64 => i16, i32, i64; }

/// A column of the same type is an operand; the condition reads both tables.
#[diagnostic::do_not_recommend]
impl<X, C, T> Operand<X, T> for C
where
    C: Column,
    C::Type: PromoteTo<T>,
    X: IntoExpr<Type = T>,
{
    type Out = (X::Scope, C::Model);
    type Null = C::Null;
    fn operand_node(self) -> Fragment {
        Fragment(self.into_node())
    }
}

impl<X, S, U, T, N> Operand<X, T> for Expr<S, U, N>
where
    T: SqlType,
    U: PromoteTo<T>,
    N: Nullability,
    X: IntoExpr<Type = T>,
{
    type Out = (X::Scope, S);
    type Null = N;
    fn operand_node(self) -> Fragment {
        Fragment(self.node)
    }
}

/// What a nullable column's setter accepts: a plain value, `Some(value)` or
/// `None`. `W` is an inferred witness.
#[doc(hidden)]
pub trait Assign<C: Column, W> {
    #[doc(hidden)]
    fn assign_bind(self) -> Bind;
}

/// Witness: a plain value.
#[doc(hidden)]
pub struct Plain;
/// Witness: an `Option` of the column's type.
#[doc(hidden)]
pub struct Optional;
/// Witness: a reference to an `Option` of the column's type.
#[doc(hidden)]
pub struct OptionalRef;

/// What `Some(..)` may hold for a column of type `T`. Each column names one such type
/// (`Column::Given`), so that a bare `None` still has a type.
#[doc(hidden)]
pub trait Given<T: SqlType> {
    #[doc(hidden)]
    fn given_bind(self) -> Bind;
}
impl<T: SqlType> Given<T> for T {
    fn given_bind(self) -> Bind {
        self.to_bind()
    }
}

fn option_bind<C: Column>(value: Option<C::Given>) -> Bind {
    value.map_or(Bind::Null(<C::Type as SqlType>::LOGICAL), Given::given_bind)
}

impl<C: Column, V: Value<C, C::Type>> Assign<C, Plain> for V {
    fn assign_bind(self) -> Bind {
        self.into_bind()
    }
}

impl<C: Column> Assign<C, Optional> for Option<C::Given> {
    fn assign_bind(self) -> Bind {
        option_bind::<C>(self)
    }
}

/// The value of another record: `.set(Account::phone, &other.phone)`.
impl<C: Column> Assign<C, OptionalRef> for &Option<C::Type> {
    fn assign_bind(self) -> Bind {
        self.as_ref()
            .map_or(Bind::Null(<C::Type as SqlType>::LOGICAL), SqlType::to_bind)
    }
}

/// What a changeset setter of a nullable column accepts: a value, an expression of
/// the column's type, `Some(value)` or `None`.
#[doc(hidden)]
pub trait AssignExpr<C: Column, W> {
    /// The tables the assigned expression reads.
    type Out;
    #[doc(hidden)]
    fn assign_node(self) -> Node;
}

impl<C: Column, V: Operand<C, C::Type>> AssignExpr<C, Plain> for V {
    type Out = V::Out;
    fn assign_node(self) -> Node {
        self.operand_node().0
    }
}

impl<C: Column> AssignExpr<C, Optional> for Option<C::Given> {
    type Out = C::Model;
    fn assign_node(self) -> Node {
        Node::Bind(option_bind::<C>(self))
    }
}

impl<C: Column> AssignExpr<C, OptionalRef> for &Option<C::Type> {
    type Out = C::Model;
    fn assign_node(self) -> Node {
        Node::Bind(Assign::<C, OptionalRef>::assign_bind(self))
    }
}

/// The right-hand side of a NULL-safe comparison with expression `X`: what
/// [`Operand`] accepts, or an `Option` of a value (`None` is SQL NULL). `W` is an
/// inferred witness.
#[doc(hidden)]
pub trait NullSafe<X: IntoExpr, W> {
    /// The scope of the resulting condition.
    type Out;
    #[doc(hidden)]
    fn null_safe_node(self) -> Fragment;
}

impl<X: IntoExpr, V: Operand<X, X::Type>> NullSafe<X, Plain> for V {
    type Out = V::Out;
    fn null_safe_node(self) -> Fragment {
        self.operand_node()
    }
}

impl<X: IntoExpr, V: Value<X, X::Type>> NullSafe<X, Optional> for Option<V> {
    type Out = X::Scope;
    fn null_safe_node(self) -> Fragment {
        Fragment(Node::Bind(match self {
            Some(value) => value.into_bind(),
            None => Bind::Null(<X::Type as SqlType>::LOGICAL),
        }))
    }
}

/// An `ORDER BY` term over scope `S`. `K` is `(type, nullability)` of the ordered expression
/// (what a keyset cursor reads); an order that was not made from an expression has `()`.
pub struct Sort<S, K = ()> {
    ast: OrderAst,
    _marker: PhantomData<fn() -> (S, K)>,
}

impl<S, K> Sort<S, K> {
    #[must_use]
    pub(crate) fn into_order(self) -> OrderAst {
        self.ast
    }

    /// NULLs first.
    #[must_use]
    pub const fn nulls_first(mut self) -> Self {
        self.ast.nulls = Some(Nulls::First);
        self
    }

    /// NULLs last.
    #[must_use]
    pub const fn nulls_last(mut self) -> Self {
        self.ast.nulls = Some(Nulls::Last);
        self
    }
}

impl<S, K> Clone for Sort<S, K> {
    fn clone(&self) -> Self {
        Self {
            ast: self.ast.clone(),
            _marker: PhantomData,
        }
    }
}

/// Something accepted by `order`: an expression (ascending), a [`Sort`], or a
/// tuple of those.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot order a `{S}` query",
    note = "`order` takes a column (`Book::title`), a sorted column (`Book::title.desc()`), an aggregate such as `count().desc()` on a grouped query, or a tuple of those"
)]
#[doc(hidden)]
pub trait IntoOrder<S, I> {
    #[doc(hidden)]
    fn into_orders(self, out: &mut Vec<OrderAst>);
}

/// Witness: a bare expression.
#[doc(hidden)]
pub struct ByExpr<I>(PhantomData<fn() -> I>);
/// Witness: a [`Sort`].
#[doc(hidden)]
pub struct BySort<I>(PhantomData<fn() -> I>);
/// Witness: a whole record.
#[doc(hidden)]
pub struct ByRecord<I>(PhantomData<fn() -> I>);

impl<S, I, X> IntoOrder<S, ByExpr<I>> for X
where
    X: IntoExpr,
    X::Scope: Within<S, I>,
{
    fn into_orders(self, out: &mut Vec<OrderAst>) {
        let expr = self.into_node();
        // Rails `order_values.compact_blank`: blank order text adds nothing.
        if expr.is_blank() {
            return;
        }
        let bare = matches!(&expr, Node::Fragment { binds, .. } if binds.is_empty());
        out.push(OrderAst {
            expr,
            desc: false,
            nulls: None,
            bare,
        });
    }
}

impl<S, I, T: Within<S, I>, K> IntoOrder<S, BySort<I>> for Sort<T, K> {
    fn into_orders(self, out: &mut Vec<OrderAst>) {
        out.push(self.ast);
    }
}

macro_rules! order_tuple {
    ($(($o:ident, $i:ident)),+) => {
        impl<S, $($o, $i),+> IntoOrder<S, ($($i,)+)> for ($($o,)+)
        where
            $($o: IntoOrder<S, $i>),+
        {
            #[allow(non_snake_case)]
            fn into_orders(self, out: &mut Vec<OrderAst>) {
                let ($($o,)+) = self;
                $($o.into_orders(out);)+
            }
        }
    };
}

/// An empty list of terms (`order([])`): nothing is added.
impl<S> IntoOrder<S, ()> for () {
    fn into_orders(self, _out: &mut Vec<OrderAst>) {}
}

/// `order_tuple!` for the arities 2 to the list's length (a single term is `Sort` or a bare
/// expression): each step implements the whole list and recurses on its tail. Up to 8.
macro_rules! order_tuples {
    (($o:ident, $i:ident)) => {};
    (($o:ident, $i:ident) $(, ($os:ident, $is:ident))+) => {
        order_tuples!($(($os, $is)),+);
        order_tuple!(($o, $i) $(, ($os, $is))+);
    };
}

order_tuples!(
    (O1, I1),
    (O2, I2),
    (O3, I3),
    (O4, I4),
    (O5, I5),
    (O6, I6),
    (O7, I7),
    (O8, I8)
);

/// The left side of an equality, cast to `text[]` when the operand is a text array.
fn array_cast<X: IntoExpr, V: Operand<X, X::Type>>(x: X) -> Node {
    text_array_cast(x.into_node(), V::compares_as_text_array())
}

fn text_array_cast(node: Node, text_array: bool) -> Node {
    if text_array {
        Node::Cast(Box::new(node), LogicalType::Array(Element::Text))
    } else {
        node
    }
}

/// Comparison and ordering methods, available on every expression.
pub trait Compare: IntoExpr {
    /// `self = v`.
    fn eq<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        compare_ordered(self, Cmp::Eq, v)
    }

    /// `self = v` for a value that may be absent: `Some(v)` is `self = v`, `None` is
    /// `self IS NULL` (Rails `where(title: nil)`). Use it where a plain `eq` of `None` would
    /// compare to NULL and match nothing.
    #[allow(clippy::wrong_self_convention)]
    fn is<V>(self, v: Option<V>) -> Cond<Self::Scope>
    where
        V: Operand<Self, Self::Type, Out = Self::Scope>,
    {
        match v {
            Some(v) => self.eq(v),
            None => self.is_null(),
        }
    }

    /// `self <> v`.
    fn ne<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(
            text_array_cast(self.into_node(), V::compares_as_text_array())
                .binary(BinOp::Ne, v.comparand_node().0),
        )
    }

    /// `self > v`.
    fn gt<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(self.into_node().binary(BinOp::Gt, v.comparand_node().0))
    }

    /// `self >= v`.
    fn ge<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(self.into_node().binary(BinOp::Ge, v.comparand_node().0))
    }

    /// `self < v`.
    fn lt<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(self.into_node().binary(BinOp::Lt, v.comparand_node().0))
    }

    /// `self <= v`.
    fn le<V: Comparand<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(self.into_node().binary(BinOp::Le, v.comparand_node().0))
    }

    /// `self IN (values)`. An empty list matches nothing and sends no SQL when it is
    /// the whole filter.
    fn in_list<L>(self, values: L) -> Cond<Self::Scope>
    where
        L: IntoIterator,
        L::Item: Value<Self, Self::Type>,
    {
        let mut list = bind_list::<Self, Self::Type, _>(values);
        if let Some(encryption) = Self::Type::ENCRYPTION {
            list = extended(&encryption, list);
        }
        // Rails' `ArrayHandler`: a one-value list is `col = value`.
        if list.len() == 1 {
            return Cond::from_node(self.into_node().binary(BinOp::Eq, list.remove(0)));
        }
        Cond::from_node(Node::within(self.into_node(), list, false))
    }

    /// Rails `where(col: [1, nil])` (`ArrayHandler`): the values that are there go in `IN (..)`,
    /// and a `None` among them adds `OR self IS NULL`. Only `None`s is `self IS NULL`; an empty list
    /// matches nothing. `!` of it is `NOT (self IN (..) OR self IS NULL)`, so NULL rows are out.
    fn in_list_nullable<L, V>(self, values: L) -> Cond<Self::Scope>
    where
        L: IntoIterator<Item = Option<V>>,
        V: Value<Self, Self::Type>,
    {
        let expr = self.into_node();
        let mut list: Vec<Node> = Vec::new();
        let mut nil = false;
        let mut any = false;
        for v in values {
            any = true;
            match v {
                Some(v) => list.push(Node::Bind(v.into_bind())),
                None => nil = true,
            }
        }
        let is_null = |e: Node| Node::IsNull(Box::new(e));
        let node = match (list.is_empty(), nil) {
            (true, false) => {
                debug_assert!(!any);
                Node::within(Node::Const(false), Vec::new(), false)
            }
            (true, true) => is_null(expr),
            (false, false) => Node::within(expr, list, false),
            // A one-value list is `col = value` here too (Rails `ArrayHandler`).
            (false, true) if list.len() == 1 => expr
                .clone()
                .binary(BinOp::Eq, list.remove(0))
                .or(is_null(expr)),
            (false, true) => Node::within(expr.clone(), list, false).or(is_null(expr)),
        };
        Cond::from_node(node)
    }

    /// `self NOT IN (values)`. An empty list matches every row.
    fn not_in_list<L>(self, values: L) -> Cond<Self::Scope>
    where
        L: IntoIterator,
        L::Item: Value<Self, Self::Type>,
    {
        let mut list = bind_list::<Self, Self::Type, _>(values);
        // `where.not(col: [value])` is `col != value`.
        if list.len() == 1 {
            return Cond::from_node(self.into_node().binary(BinOp::Ne, list.remove(0)));
        }
        Cond::from_node(Node::within(self.into_node(), list, true))
    }

    /// Arel's `attribute.in([..])`: always `self IN (..)`, even for one value (`in_list` writes `= v` for one, as
    /// Rails' `ArrayHandler` does). An empty list is `1=0`.
    fn in_values<L>(self, values: L) -> Cond<Self::Scope>
    where
        L: IntoIterator,
        L::Item: Value<Self, Self::Type>,
    {
        let list = bind_list::<Self, Self::Type, _>(values);
        Cond::from_node(Node::within(self.into_node(), list, false))
    }

    /// Arel's `attribute.not_in([..])`: always `self NOT IN (..)`, even for one value. An empty list is `1=1`.
    fn not_in_values<L>(self, values: L) -> Cond<Self::Scope>
    where
        L: IntoIterator,
        L::Item: Value<Self, Self::Type>,
    {
        let list = bind_list::<Self, Self::Type, _>(values);
        Cond::from_node(Node::within(self.into_node(), list, true))
    }

    /// `low <= self AND self <= high`.
    fn between<A, B>(self, low: A, high: B) -> Cond<Self::Scope>
    where
        A: Value<Self, Self::Type>,
        B: Value<Self, Self::Type>,
    {
        Cond::from_node(Node::Between {
            expr: Box::new(self.into_node()),
            low: Box::new(Node::Bind(low.into_bind())),
            high: Box::new(Node::Bind(high.into_bind())),
        })
    }

    /// Rails `where(col: range)`: any Rust range, as Arel's `between` writes it (`RangeHandler`):
    /// `a..=b` is `BETWEEN`, `a..b` is `>= a AND < b`, `a..` is `>= a`, `..=b` is `<= b`, `..b`
    /// is `< b`, and `..` has no bounds (always true). NULL rows match none of them.
    ///
    /// An infinite end (`f64::INFINITY`, `Infinitable::Infinity`) is no bound, as in Rails, so
    /// `0.0..f64::INFINITY` is `>= 0.0`. A range that starts at `+inf` or ends at `-inf` is empty.
    fn in_range<R, V>(self, range: R) -> Cond<Self::Scope>
    where
        R: std::ops::RangeBounds<V>,
        V: Clone + Value<Self, Self::Type>,
    {
        use std::ops::Bound;
        let expr = self.into_node();
        let (start, end) = bound_binds::<Self, Self::Type, V>(&range);
        if empty_by_infinity(&start, &end) {
            // Arel: a range that starts at +Infinity or ends at -Infinity is `attribute.in([])`, `1=0`.
            return Cond::from_node(Node::within(expr, Vec::new(), false));
        }
        let node = match (unless_infinite(start), unless_infinite(end)) {
            // Rails: a range whose ends are equal is an equality.
            (Bound::Included(lo), Bound::Included(hi)) if lo == hi => {
                expr.binary(BinOp::Eq, Node::Bind(lo))
            }
            (Bound::Included(lo), Bound::Included(hi)) => Node::Between {
                expr: Box::new(expr),
                low: Box::new(Node::Bind(lo)),
                high: Box::new(Node::Bind(hi)),
            },
            (lo, hi) => compare_bounds(
                expr,
                lo,
                hi,
                [BinOp::Ge, BinOp::Gt, BinOp::Le, BinOp::Lt],
                Node::and,
            )
            // Arel writes a range with no bounds `attribute.not_in([])`, `1=1`.
            .unwrap_or_else(|expr| Node::within(expr, Vec::new(), true)),
        };
        Cond::from_node(node)
    }

    /// Arel's `not_between`: the rows outside a Rust range. `a..=b` and `a..b` are `< a OR > b` / `< a OR >= b`,
    /// `a..` is `< a`, `..=b` is `> b`, `..b` is `>= b`, and `..` has no row outside it (`1=0`).
    fn not_in_range<R, V>(self, range: R) -> Cond<Self::Scope>
    where
        R: std::ops::RangeBounds<V>,
        V: Clone + Value<Self, Self::Type>,
    {
        let expr = self.into_node();
        let (start, end) = bound_binds::<Self, Self::Type, V>(&range);
        if empty_by_infinity(&start, &end) {
            // The range holds no value, so every row is outside it: `attribute.not_in([])`, `1=1`.
            return Cond::from_node(Node::within(expr, Vec::new(), true));
        }
        Cond::from_node(
            compare_bounds(
                expr,
                unless_infinite(start),
                unless_infinite(end),
                [BinOp::Lt, BinOp::Le, BinOp::Gt, BinOp::Ge],
                Node::or,
            )
            .unwrap_or_else(|expr| Node::within(expr, Vec::new(), false)),
        )
    }

    /// `self IS NULL`.
    #[allow(clippy::wrong_self_convention)]
    fn is_null(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::IsNull(Box::new(self.into_node())))
    }

    /// `self IS NOT NULL`.
    #[allow(clippy::wrong_self_convention)]
    fn is_not_null(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::IsNotNull(Box::new(self.into_node())))
    }

    /// `self IS DISTINCT FROM v`: like `ne`, but NULL is a value that equals NULL
    /// and differs from everything else, so the result is never NULL. `v` is a
    /// value, an expression, or an `Option` of a value (`None` is NULL). SQLite
    /// renders `IS NOT`.
    #[allow(clippy::wrong_self_convention)]
    fn is_distinct_from<V: NullSafe<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(Node::Distinct {
            left: Box::new(self.into_node()),
            right: Box::new(v.null_safe_node().0),
            negated: false,
        })
    }

    /// `self IS NOT DISTINCT FROM v`: NULL-safe equality. SQLite renders `IS`.
    #[allow(clippy::wrong_self_convention)]
    fn is_not_distinct_from<V: NullSafe<Self, W>, W>(self, v: V) -> Cond<V::Out> {
        Cond::from_node(Node::Distinct {
            left: Box::new(self.into_node()),
            right: Box::new(v.null_safe_node().0),
            negated: true,
        })
    }

    /// Ascending order.
    fn asc(self) -> Sort<Self::Scope, (Self::Type, Self::Null)> {
        Sort {
            ast: OrderAst {
                expr: self.into_node(),
                desc: false,
                nulls: None,
                bare: false,
            },
            _marker: PhantomData,
        }
    }

    /// Descending order.
    fn desc(self) -> Sort<Self::Scope, (Self::Type, Self::Null)> {
        Sort {
            ast: OrderAst {
                expr: self.into_node(),
                desc: true,
                nulls: None,
                bare: false,
            },
            _marker: PhantomData,
        }
    }
}

impl<X: IntoExpr> Compare for X {}

/// A `LIKE` pattern: text with the wildcards `%` and `_`, and optionally the
/// character that escapes them. A `&str` or `String` is a pattern with no escape
/// character.
#[derive(Clone, Debug)]
pub struct LikePattern {
    text: String,
    escape: Option<char>,
}

/// Rails `sanitize_sql_like(string, escape_character)`: `%`, `_` and the escape character
/// itself get the escape character put before them, so the text matches itself literally in a
/// `LIKE` pattern that names the same `ESCAPE` character. Rails' default escape is `\\`.
#[must_use]
pub fn sanitize_like(text: &str, escape: char) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == escape || c == '%' || c == '_' {
            out.push(escape);
        }
        out.push(c);
    }
    out
}

impl LikePattern {
    /// A pattern that matches `text` literally: `%`, `_` and `escape` in it are escaped with
    /// `escape`, and the pattern names `ESCAPE 'escape'` (Rails `where("title LIKE ?",
    /// sanitize_sql_like(term, "!"))` with the clause's `ESCAPE '!'`).
    #[must_use]
    pub fn literal(text: &str, escape: char) -> Self {
        Self {
            text: sanitize_like(text, escape),
            escape: Some(escape),
        }
    }

    /// A pattern; `%` and `_` are wildcards.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            escape: None,
        }
    }

    /// `ESCAPE 'c'`: a wildcard that follows `c` in the pattern is matched
    /// literally.
    #[must_use]
    pub const fn escape(mut self, c: char) -> Self {
        self.escape = Some(c);
        self
    }

    fn node<X: IntoExpr>(self, expr: X, negated: bool, case_insensitive: bool) -> Node {
        Node::Like {
            expr: Box::new(expr.into_node()),
            pattern: Box::new(Node::Bind(Bind::Text(self.text))),
            negated,
            case_insensitive,
            escape: self.escape,
        }
    }
}

impl From<&str> for LikePattern {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for LikePattern {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&String> for LikePattern {
    fn from(text: &String) -> Self {
        Self::new(text.as_str())
    }
}

/// Text matching, available on every text expression. `contains`, `starts_with` and
/// `ends_with` are case-sensitive on both dialects. `like` and `not_like` are the database's
/// own `LIKE`, as in Rails (`arel_table[:c].matches(..)` is a plain `LIKE` on SQLite): case-sensitive
/// on PostgreSQL, ASCII-case-insensitive on SQLite. `ilike` and `not_ilike` are
/// case-insensitive on both. A pattern of these four that holds a NUL character is
/// [`Error::InvalidText`](crate::Error::InvalidText); `contains`, `starts_with` and `ends_with` find one on `SQLite`.
pub trait Text: IntoExpr<Type = String> {
    /// `self LIKE pattern`; `%` and `_` are wildcards.
    fn like(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope> {
        Cond::from_node(pattern.into().node(self, false, false))
    }

    /// `self NOT LIKE pattern`.
    fn not_like(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope> {
        Cond::from_node(pattern.into().node(self, true, false))
    }

    /// Case-insensitive `LIKE`: `ILIKE` on PostgreSQL, `lower(self) LIKE
    /// lower(pattern)` on SQLite (which folds ASCII letters only).
    fn ilike(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope> {
        Cond::from_node(pattern.into().node(self, false, true))
    }

    /// Case-insensitive `NOT LIKE`: `NOT ILIKE` on PostgreSQL, `lower(self) NOT LIKE
    /// lower(pattern)` on SQLite.
    fn not_ilike(self, pattern: impl Into<LikePattern>) -> Cond<Self::Scope> {
        Cond::from_node(pattern.into().node(self, true, true))
    }

    /// `self ~ pattern`: POSIX regular-expression match (PostgreSQL; rendering on
    /// SQLite is `Error::Unsupported`, as Arel raises there).
    fn regexp(self, pattern: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(regexp_node(self.into_node(), pattern.into(), false, false))
    }

    /// Case-insensitive `regexp`: `self ~* pattern`.
    fn regexp_ci(self, pattern: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(regexp_node(self.into_node(), pattern.into(), false, true))
    }

    /// `self !~ pattern`.
    fn not_regexp(self, pattern: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(regexp_node(self.into_node(), pattern.into(), true, false))
    }

    /// Case-insensitive `not_regexp`: `self !~* pattern`.
    fn not_regexp_ci(self, pattern: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(regexp_node(self.into_node(), pattern.into(), true, true))
    }

    /// The text contains `literal` (no wildcards).
    fn contains(self, literal: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(Node::Contains {
            expr: Box::new(self.into_node()),
            literal: literal.into(),
        })
    }

    /// The text starts with `literal` (no wildcards).
    fn starts_with(self, literal: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(Node::StartsWith {
            expr: Box::new(self.into_node()),
            literal: literal.into(),
        })
    }

    /// The text ends with `literal` (no wildcards).
    fn ends_with(self, literal: impl Into<String>) -> Cond<Self::Scope> {
        Cond::from_node(Node::EndsWith {
            expr: Box::new(self.into_node()),
            literal: literal.into(),
        })
    }
}

impl<X: IntoExpr<Type = String>> Text for X {}

fn regexp_node(expr: Node, pattern: String, negated: bool, case_insensitive: bool) -> Node {
    Node::Regexp {
        expr: Box::new(expr),
        pattern: Box::new(Node::Bind(Bind::Text(pattern))),
        negated,
        case_insensitive,
    }
}

/// Naming a select-list entry, available on every expression.
pub trait Alias: IntoExpr {
    /// `self AS name` in a select list. The name is a column of a model — usually a
    /// shape model written for the query's rows — of the expression's type, so it is
    /// never a string; read it back in `order` with [`aliased`].
    fn as_<C>(self, name: C) -> Expr<Self::Scope, Self::Type, Self::Null>
    where
        C: Column<Type = Self::Type>,
    {
        let _ = name;
        Expr::from_node(Node::Aliased(Box::new(self.into_node()), C::NAME))
    }
}

impl<X: IntoExpr> Alias for X {}

/// The select-list entry that was named `name` with [`Alias::as_`], for `order`:
/// `ORDER BY name`. It reads no table; a statement whose select list has no entry
/// of that name is rejected by the database.
pub fn aliased<C: Column>(name: C) -> Expr<(), C::Type, C::Null> {
    let _ = name;
    Expr::from_node(Node::AliasRef(C::NAME))
}

/// The value of the first arm of a [`case`]: an expression, or a plain value. It
/// fixes the type of the whole `CASE`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the value of a `CASE` arm",
    label = "expected an expression or a plain value; wrap other values in `val(..)`"
)]
#[doc(hidden)]
pub trait CaseValue {
    /// The tables the value reads.
    type Scope;
    /// The type of the `CASE`.
    type Type: SqlType;
    /// Whether the value can be NULL.
    type Null: Nullability;
    #[doc(hidden)]
    fn case_node(self) -> Node;
}

impl<X: IntoExpr> CaseValue for X {
    type Scope = X::Scope;
    type Type = X::Type;
    type Null = X::Null;
    fn case_node(self) -> Node {
        self.into_node()
    }
}

/// A `CASE` with no arm yet; see [`case`].
pub struct CaseStart(());

/// `CASE WHEN …`: add arms with `when`, then finish with `otherwise` or `end`.
///
/// The first arm fixes the type; every later value must have it.
#[must_use]
pub const fn case() -> CaseStart {
    CaseStart(())
}

impl CaseStart {
    /// `WHEN cond THEN value`. The value is an expression or a plain value, and its
    /// type is the type of the whole `CASE`.
    pub fn when<C, V: CaseValue>(
        self,
        cond: Cond<C>,
        value: V,
    ) -> Case<(C, V::Scope), V::Type, V::Null> {
        Case {
            arms: vec![(cond.node, value.case_node())],
            _marker: PhantomData,
        }
    }
}

/// A `CASE` with at least one arm, over scope `S`, of type `T`.
#[must_use = "a CASE is finished with `otherwise(..)` or `end()`"]
pub struct Case<S, T, N> {
    arms: Vec<(Node, Node)>,
    #[allow(clippy::type_complexity)]
    _marker: PhantomData<fn() -> (S, T, N)>,
}

impl<S, T: SqlType, N: Nullability> Case<S, T, N> {
    /// Another `WHEN cond THEN value`; arms are tried in the order written.
    #[allow(clippy::type_complexity)]
    pub fn when<C, V>(
        mut self,
        cond: Cond<C>,
        value: V,
    ) -> Case<(C, V::Out), T, <N as Nullability>::Or<V::Null>>
    where
        V: Operand<Expr<S, T, N>, T>,
    {
        self.arms.push((cond.node, value.operand_node().0));
        Case {
            arms: self.arms,
            _marker: PhantomData,
        }
    }

    /// `ELSE value END`: the value when no arm matches. The result is nullable only
    /// if one of the values is.
    #[allow(clippy::type_complexity)]
    pub fn otherwise<V>(self, value: V) -> Expr<V::Out, T, <N as Nullability>::Or<V::Null>>
    where
        V: Operand<Expr<S, T, N>, T>,
    {
        Expr::from_node(Node::Case {
            operand: None,
            arms: self.arms,
            otherwise: Some(Box::new(value.operand_node().0)),
        })
    }

    /// `END` with no `ELSE`: NULL when no arm matches.
    #[must_use]
    pub fn end(self) -> Expr<S, T, Nullable> {
        Expr::from_node(Node::Case {
            operand: None,
            arms: self.arms,
            otherwise: None,
        })
    }
}

/// A `CASE operand` with no arm yet; see [`case_of`].
pub struct CaseOfStart<X>(X);

/// `CASE operand WHEN candidate THEN value …`: the operand is compared with each
/// candidate in turn. Add arms with `when`, then finish with `otherwise` or `end`.
///
/// A candidate is a value or an expression of the operand's type; the first arm
/// fixes the type of the result. A NULL operand matches no candidate.
pub const fn case_of<X: IntoExpr>(operand: X) -> CaseOfStart<X> {
    CaseOfStart(operand)
}

impl<X: IntoExpr> CaseOfStart<X> {
    /// `WHEN candidate THEN value`.
    #[allow(clippy::type_complexity)]
    pub fn when<W, V>(
        self,
        candidate: W,
        value: V,
    ) -> CaseOf<X, (W::Out, V::Scope), V::Type, V::Null>
    where
        W: Operand<X, X::Type>,
        V: CaseValue,
    {
        CaseOf {
            operand: self.0.into_node(),
            arms: vec![(candidate.operand_node().0, value.case_node())],
            _marker: PhantomData,
        }
    }
}

/// A `CASE operand` with at least one arm, over scope `S`, of type `T`.
#[must_use = "a CASE is finished with `otherwise(..)` or `end()`"]
pub struct CaseOf<X, S, T, N> {
    operand: Node,
    arms: Vec<(Node, Node)>,
    #[allow(clippy::type_complexity)]
    _marker: PhantomData<fn() -> (X, S, T, N)>,
}

impl<X: IntoExpr, S, T: SqlType, N: Nullability> CaseOf<X, S, T, N> {
    /// Another `WHEN candidate THEN value`; arms are tried in the order written.
    #[allow(clippy::type_complexity)]
    pub fn when<W, V>(
        mut self,
        candidate: W,
        value: V,
    ) -> CaseOf<X, (W::Out, V::Out), T, <N as Nullability>::Or<V::Null>>
    where
        W: Operand<X, X::Type>,
        V: Operand<Expr<S, T, N>, T>,
    {
        self.arms
            .push((candidate.operand_node().0, value.operand_node().0));
        CaseOf {
            operand: self.operand,
            arms: self.arms,
            _marker: PhantomData,
        }
    }

    /// `ELSE value END`: the value when no candidate matches. The result is nullable
    /// only if one of the values is.
    #[allow(clippy::type_complexity)]
    pub fn otherwise<V>(self, value: V) -> Expr<V::Out, T, <N as Nullability>::Or<V::Null>>
    where
        V: Operand<Expr<S, T, N>, T>,
    {
        Expr::from_node(Node::Case {
            operand: Some(Box::new(self.operand)),
            arms: self.arms,
            otherwise: Some(Box::new(value.operand_node().0)),
        })
    }

    /// `END` with no `ELSE`: NULL when no candidate matches.
    #[must_use]
    pub fn end(self) -> Expr<S, T, Nullable> {
        Expr::from_node(Node::Case {
            operand: Some(Box::new(self.operand)),
            arms: self.arms,
            otherwise: None,
        })
    }
}

/// One piece of a [`concat`]: a text expression, or a `&str` / `String`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be concatenated",
    label = "expected a text expression, a `&str` or a `String`"
)]
#[doc(hidden)]
pub trait ConcatPart {
    /// The tables the piece reads.
    type Scope;
    /// Whether the piece can be NULL.
    type Null: Nullability;
    #[doc(hidden)]
    fn part_node(self) -> Node;
}

impl<X: IntoExpr<Type = String>> ConcatPart for X {
    type Scope = X::Scope;
    type Null = X::Null;
    fn part_node(self) -> Node {
        self.into_node()
    }
}

macro_rules! concat_literal {
    ($($v:ty),+) => {
        $(impl ConcatPart for $v {
            type Scope = ();
            type Null = NotNull;
            fn part_node(self) -> Node {
                Node::Bind(Bind::Text(String::from(self)))
            }
        })+
    };
}

concat_literal!(&str, String, &String);

/// The argument of [`concat`]: a tuple of two to six pieces.
#[doc(hidden)]
pub trait ConcatList {
    /// The tables the pieces read.
    type Scope;
    /// NULL when any piece is.
    type Null: Nullability;
    #[doc(hidden)]
    fn part_nodes(self, out: &mut Vec<Node>);
}

impl<A: ConcatPart, B: ConcatPart> ConcatList for (A, B) {
    type Scope = (A::Scope, B::Scope);
    type Null = <A::Null as Nullability>::Or<B::Null>;
    fn part_nodes(self, out: &mut Vec<Node>) {
        out.push(self.0.part_node());
        out.push(self.1.part_node());
    }
}

macro_rules! concat_tuple {
    ($head:ident, $($tail:ident),+) => {
        impl<$head: ConcatPart, $($tail: ConcatPart),+> ConcatList for ($head, $($tail),+) {
            type Scope = ($head::Scope, <($($tail,)+) as ConcatList>::Scope);
            type Null = <$head::Null as Nullability>::Or<<($($tail,)+) as ConcatList>::Null>;
            #[allow(non_snake_case)]
            fn part_nodes(self, out: &mut Vec<Node>) {
                let ($head, $($tail),+) = self;
                out.push($head.part_node());
                ($($tail,)+).part_nodes(out);
            }
        }
    };
}

concat_tuple!(A, B, C);
concat_tuple!(A, B, C, D);
concat_tuple!(A, B, C, D, E);
concat_tuple!(A, B, C, D, E, F);

/// `a || b || …`: the pieces joined into one text. A piece is a text expression or
/// a `&str` / `String`; the result is NULL when any piece is (wrap a nullable piece
/// in [`coalesce`] to avoid that).
pub fn concat<L: ConcatList>(parts: L) -> Expr<L::Scope, String, L::Null> {
    let mut nodes = Vec::new();
    parts.part_nodes(&mut nodes);
    let mut nodes = nodes.into_iter();
    let first = nodes.next().unwrap_or(Node::Const(true));
    Expr::from_node(nodes.fold(first, |acc, next| acc.binary(BinOp::Concat, next)))
}

/// An integer type: what the bitwise operators of [`Bits`] are defined for.
#[doc(hidden)]
pub trait Integer: SqlType {}
impl Integer for i16 {}
impl Integer for i32 {}
impl Integer for i64 {}

/// Bitwise operators, available on every integer expression. They are methods and
/// not `&` / `|`, which combine conditions.
pub trait Bits: IntoExpr
where
    Self::Type: Integer,
{
    /// `self & v`: the bits set in both.
    #[allow(clippy::type_complexity)]
    fn bit_and<V>(self, v: V) -> Expr<V::Out, Self::Type, <Self::Null as Nullability>::Or<V::Null>>
    where
        V: Operand<Self, Self::Type>,
    {
        Expr::from_node(self.into_node().binary(BinOp::BitAnd, v.operand_node().0))
    }

    /// `self | v`: the bits set in either.
    #[allow(clippy::type_complexity)]
    fn bit_or<V>(self, v: V) -> Expr<V::Out, Self::Type, <Self::Null as Nullability>::Or<V::Null>>
    where
        V: Operand<Self, Self::Type>,
    {
        Expr::from_node(self.into_node().binary(BinOp::BitOr, v.operand_node().0))
    }

    /// The bits set in exactly one of the two: `self # v` on PostgreSQL; SQLite has
    /// no XOR operator and gets `(self | v) - (self & v)`.
    #[allow(clippy::type_complexity)]
    fn bit_xor<V>(self, v: V) -> Expr<V::Out, Self::Type, <Self::Null as Nullability>::Or<V::Null>>
    where
        V: Operand<Self, Self::Type>,
    {
        Expr::from_node(self.into_node().binary(BinOp::BitXor, v.operand_node().0))
    }

    /// `~self`: every bit flipped.
    fn bit_not(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::BitNot(Box::new(self.into_node())))
    }

    /// `self << bits`. The count is an `i32` value or expression whatever the width
    /// of `self`.
    #[allow(clippy::type_complexity)]
    fn shift_left<V>(
        self,
        bits: V,
    ) -> Expr<V::Out, Self::Type, <Self::Null as Nullability>::Or<V::Null>>
    where
        V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>,
    {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::ShiftLeft, bits.operand_node().0),
        )
    }

    /// `self >> bits`; the sign bit is kept (an arithmetic shift) on both dialects.
    #[allow(clippy::type_complexity)]
    fn shift_right<V>(
        self,
        bits: V,
    ) -> Expr<V::Out, Self::Type, <Self::Null as Nullability>::Or<V::Null>>
    where
        V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>,
    {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::ShiftRight, bits.operand_node().0),
        )
    }
}

impl<X: IntoExpr> Bits for X where X::Type: Integer {}

macro_rules! array_values {
    ($([$($generics:tt)*] $v:ty => $t:ty, |$s:ident| $items:expr, $text:expr;)+) => {
        $(
            impl<X: IntoExpr<Type = Vec<$t>>, $($generics)*> Operand<X, Vec<$t>> for $v {
                type Out = X::Scope;
                type Null = NotNull;
                fn operand_node(self) -> Fragment {
                    let $s = self;
                    let items: Vec<$t> = $items;
                    Fragment(Node::Bind(items.to_bind()))
                }
                fn compares_as_text_array() -> bool {
                    $text
                }
            }
            impl<X, Y, $($generics)*> Present<X, Y> for $v {}
            impl<X, $($generics)*> Value<X, Vec<$t>> for $v {
                fn into_bind(self) -> Bind {
                    let $s = self;
                    let items: Vec<$t> = $items;
                    items.to_bind()
                }
            }
        )+
    };
}

// What an array column takes as a value: a `Vec`, a slice or an array of its
// element type, and for text the same of `&str`.
array_values! {
    [T: ArrayItem] Vec<T> => T, |v| v, T::ELEMENT == Element::Text;
    [T: ArrayItem] Vec<Option<T>> => Option<T>, |v| v, T::ELEMENT == Element::Text;
    [T: BinaryElement] Vec<Vec<T>> => Vec<T>, |v| v, false;
    [T: ArrayItem] &[T] => T, |v| v.to_vec(), T::ELEMENT == Element::Text;
    [T: ArrayItem, const N: usize] [T; N] => T, |v| v.to_vec(), T::ELEMENT == Element::Text;
    [] Vec<&str> => String, |v| v.into_iter().map(String::from).collect(), true;
    [] &[&str] => String, |v| v.iter().copied().map(String::from).collect(), true;
    [const N: usize] [&str; N] => String, |v| v.into_iter().map(String::from).collect(), true;
}

/// An array type and its element: `Vec<T>` holds `T`.
#[doc(hidden)]
pub trait ArrayType: SqlType {
    /// The element type.
    type Item: SqlType;
}

impl<T: ArrayItem> ArrayType for Vec<T> {
    type Item = T;
}

/// Array operators, available on every expression whose type is a `Vec<T>` array
/// column. PostgreSQL only: on SQLite each is `Error::Unsupported`.
pub trait Array: IntoExpr
where
    Self::Type: ArrayType,
{
    /// `self @> values`: the array holds every one of the values.
    fn contains<V: Operand<Self, Self::Type>>(self, values: V) -> Cond<V::Out> {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::ArrayContains, values.operand_node().0),
        )
    }

    /// `self && values`: the array holds at least one of the values.
    fn overlaps<V: Operand<Self, Self::Type>>(self, values: V) -> Cond<V::Out> {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::ArrayOverlaps, values.operand_node().0),
        )
    }

    /// `value = ANY(self)`: the value is an element of the array. The value is one
    /// element, or an expression of the element type.
    #[allow(clippy::type_complexity)]
    fn any<V>(self, value: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as ArrayType>::Item, Self::Null>,
            <Self::Type as ArrayType>::Item,
        >,
    {
        Cond::from_node(
            value
                .operand_node()
                .0
                .binary(BinOp::AnyOf, self.into_node()),
        )
    }

    /// `value = ALL(self)`: every element of the array equals the value (true for an empty
    /// array). The value is one element, or an expression of the element type.
    #[allow(clippy::type_complexity)]
    fn all<V>(self, value: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as ArrayType>::Item, Self::Null>,
            <Self::Type as ArrayType>::Item,
        >,
    {
        Cond::from_node(
            value
                .operand_node()
                .0
                .binary(BinOp::AllOf, self.into_node()),
        )
    }
}

/// `array_append`, `array_prepend`, `array_remove`, `array_cat` and `cardinality`, on every
/// `Vec<T>` array expression (PostgreSQL only; on SQLite each is `Error::Unsupported`). Rails
/// spells them in SQL, `update_all("tags = array_append(tags, 'x')")`; here the result is an
/// array expression a setter takes.
pub trait ArrayFuncs: IntoExpr
where
    Self::Type: ArrayType,
{
    /// `array_append(self, value)`.
    #[allow(clippy::type_complexity)]
    fn array_append<V>(self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as ArrayType>::Item, Self::Null>,
            <Self::Type as ArrayType>::Item,
        >,
    {
        func_expr(
            Func::Pg("array_append"),
            vec![self.into_node(), value.operand_node().0],
        )
    }

    /// `array_prepend(value, self)`.
    #[allow(clippy::type_complexity)]
    fn array_prepend<V>(self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as ArrayType>::Item, Self::Null>,
            <Self::Type as ArrayType>::Item,
        >,
    {
        func_expr(
            Func::Pg("array_prepend"),
            vec![value.operand_node().0, self.into_node()],
        )
    }

    /// `array_remove(self, value)`: every element equal to the value goes.
    #[allow(clippy::type_complexity)]
    fn array_remove<V>(self, value: V) -> Expr<Self::Scope, Self::Type, Self::Null>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as ArrayType>::Item, Self::Null>,
            <Self::Type as ArrayType>::Item,
        >,
    {
        func_expr(
            Func::Pg("array_remove"),
            vec![self.into_node(), value.operand_node().0],
        )
    }

    /// `array_cat(self, other)`.
    fn array_cat<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<Self::Scope, Self::Type, Self::Null> {
        func_expr(
            Func::Pg("array_cat"),
            vec![self.into_node(), other.operand_node().0],
        )
    }

    /// `cardinality(self)`: the number of elements (0 for an empty array).
    fn cardinality(self) -> Expr<Self::Scope, i32, Self::Null> {
        func_expr(Func::Pg("cardinality"), vec![self.into_node()])
    }
}

impl<X: IntoExpr> ArrayFuncs for X where X::Type: ArrayType {}

impl<X: IntoExpr> Array for X where X::Type: ArrayType {}

/// A `Json<T>` type: what [`JsonDoc`] applies to.
#[doc(hidden)]
pub trait JsonType: SqlType {}

impl<T> JsonType for Json<T> where Self: SqlType {}

/// A bare `serde_json::Value` column is a JSON document too.
impl JsonType for serde_json::Value {}

/// Operators of a `Json<T>` expression. PostgreSQL only (`jsonb`): on SQLite the
/// operator is `Error::Unsupported`.
pub trait JsonDoc: IntoExpr
where
    Self::Type: JsonType,
{
    /// `self @> doc`: the stored document contains `doc` (every key and value of
    /// `doc`, recursively; an array contains the elements of an array). `doc` is a
    /// `Json<T>` of the column's own `T`, so a `Json<Meta>` column is searched with
    /// a whole `Meta`; use `Json<serde_json::Value>` for a column searched by a
    /// fragment.
    fn contains<V: Operand<Self, Self::Type>>(self, doc: V) -> Cond<V::Out> {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::JsonContains, doc.operand_node().0),
        )
    }
}

impl<X: IntoExpr> JsonDoc for X where X::Type: JsonType {}

/// Typed reads into a `Json<T>` expression, on both dialects.
pub trait JsonPath: IntoExpr
where
    Self::Type: JsonType,
{
    /// The JSON **number** at `path` (object keys, outermost first) as an `f64`; NULL when
    /// the key is missing or the value is not a number, so the string `"42"` never equals
    /// `42.0` while `42` and `42.0` both do. SQLite `json_extract`, PostgreSQL
    /// `jsonb_extract_path`. Integers beyond 2^53 lose precision.
    fn number_at(self, path: &[&str]) -> Expr<Self::Scope, f64, Nullable> {
        Expr::from_node(json_at_node(Func::JsonNumberAt, self.into_node(), path))
    }
    /// The JSON **string** at `path` as text; NULL when missing or not a string. Unlike `->>`,
    /// an object, array or number at `path` is NULL, not its JSON text (typed reads).
    fn text_at(self, path: &[&str]) -> Expr<Self::Scope, String, Nullable> {
        Expr::from_node(json_at_node(Func::JsonTextAt, self.into_node(), path))
    }
    /// The JSON **boolean** at `path`; NULL when missing or not `true`/`false`, so the string
    /// `"true"` is not a boolean `true`.
    fn bool_at(self, path: &[&str]) -> Expr<Self::Scope, bool, Nullable> {
        Expr::from_node(json_at_node(Func::JsonBoolAt, self.into_node(), path))
    }
}

impl<X: IntoExpr> JsonPath for X where X::Type: JsonType {}

fn json_at_node(func: Func, doc: Node, path: &[&str]) -> Node {
    let mut args = vec![doc];
    args.extend(
        path.iter()
            .map(|k| Node::Bind(Bind::Text((*k).to_string()))),
    );
    Node::Func(func, args)
}

/// A key type and the type it is stored as: `Id<M, K>` is stored as `K`.
#[doc(hidden)]
pub trait KeyType: SqlType {
    /// The stored type.
    type Raw: SqlType;
}

impl<M: 'static, K: SqlType> KeyType for Id<M, K> {
    type Raw = K;
}

/// The stored value of a key, available on every `Id` expression.
pub trait RawKey: IntoExpr
where
    Self::Type: KeyType,
{
    /// The key as its stored type — `i64` for an `Id<M>` — so that arithmetic,
    /// `sum`, `avg` and the bitwise operators apply. The SQL is unchanged; only the
    /// type the expression is checked with differs.
    fn raw(self) -> Expr<Self::Scope, <Self::Type as KeyType>::Raw, Self::Null> {
        Expr::from_node(self.into_node())
    }
}

impl<X: IntoExpr> RawKey for X where X::Type: KeyType {}

impl<S, T> Expr<S, T, NotNull> {
    /// The same expression read as nullable, for an argument a function takes as nullable (Rails types
    /// nothing, so `NamedFunction.new("generate_series", [4, bind])` takes any node).
    #[must_use]
    pub fn nullable(self) -> Expr<S, T, Nullable> {
        Expr::from_node(self.node)
    }
}

/// A bound value as an expression.
#[allow(clippy::needless_pass_by_value)]
pub fn val<T: SqlType>(value: T) -> Expr<(), T, NotNull> {
    Expr::from_node(Node::Bind(value.to_bind()))
}

/// A raw SQL fragment as a select-list expression (Rails `select("title AS custom_title")`): the text is written as given,
/// and `T` is the Rust type the caller says the column reads as. Not checked, and a read that carries it is not retryable.
#[must_use]
pub fn raw_expr<T: SqlType>(text: &str) -> Expr<(), T, Nullable> {
    Expr::from_node(Node::Fragment {
        text: text.to_owned(),
        binds: Vec::new(),
        retryable: false,
    })
}

/// A column named by a bare symbol that the model does not declare (Rails `Author.select(:status).joins(:books)`
/// when `status` is a column of a joined table): written as the name alone, so the database resolves it. A read
/// that carries it stays retryable, as Rails' `Arel.sql(quoted_name, retryable: true)`.
/// The name is quoted when it has to be: `Title`, `order`, `first name`. Raw SQL is [`raw_expr`].
#[must_use]
pub fn unqualified_column<T: SqlType>(name: &str) -> Expr<(), T, Nullable> {
    Expr::from_node(Node::Fragment {
        text: crate::render::quote::bare_column(name),
        binds: Vec::new(),
        retryable: true,
    })
}

/// A typed SQL `NULL` as an expression: `null::<i64>()` is a nullable `i64`, written as the
/// literal `NULL` (a bind of no value).
#[must_use]
pub fn null<T: SqlType>() -> Expr<(), T, Nullable> {
    Expr::from_node(Node::Bind(Bind::Null(T::LOGICAL)))
}

/// `COUNT(*)`.
#[must_use]
pub fn count() -> Expr<Agg<()>, i64, NotNull> {
    Expr::from_node(Node::CountStar)
}

/// One end of a window [`Frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// The first row of the partition.
    UnboundedPreceding,
    /// So many rows (or groups, or units of the ordering value) before the current row.
    Preceding(u32),
    /// The current row.
    CurrentRow,
    /// So many rows (or groups, or units of the ordering value) after the current row.
    Following(u32),
    /// The last row of the partition.
    UnboundedFollowing,
}

impl Bound {
    const fn ast(self) -> FrameBound {
        match self {
            Self::UnboundedPreceding => FrameBound::UnboundedPreceding,
            Self::Preceding(n) => FrameBound::Preceding(n),
            Self::CurrentRow => FrameBound::CurrentRow,
            Self::Following(n) => FrameBound::Following(n),
            Self::UnboundedFollowing => FrameBound::UnboundedFollowing,
        }
    }
}

/// The frame of a [`Window`]: which rows around the current one a window function
/// sees. `BETWEEN start AND end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    unit: FrameUnit,
    start: Bound,
    /// `None`: the frame is just `unit start` (`ROWS 5 PRECEDING`), which runs to the current row.
    end: Option<Bound>,
}

impl Frame {
    const fn end_ast(self) -> Option<FrameBound> {
        match self.end {
            Some(end) => Some(end.ast()),
            None => None,
        }
    }

    /// `ROWS start`: from `start` to the current row.
    #[must_use]
    pub const fn rows_from(start: Bound) -> Self {
        Self {
            unit: FrameUnit::Rows,
            start,
            end: None,
        }
    }

    /// `RANGE start`: from `start` to the current row.
    #[must_use]
    pub const fn range_from(start: Bound) -> Self {
        Self {
            unit: FrameUnit::Range,
            start,
            end: None,
        }
    }

    /// `GROUPS start`: from `start` to the current row.
    #[must_use]
    pub const fn groups_from(start: Bound) -> Self {
        Self {
            unit: FrameUnit::Groups,
            start,
            end: None,
        }
    }

    /// `ROWS BETWEEN start AND end`: bounds count rows.
    #[must_use]
    pub const fn rows(start: Bound, end: Bound) -> Self {
        Self {
            unit: FrameUnit::Rows,
            start,
            end: Some(end),
        }
    }

    /// `RANGE BETWEEN start AND end`: bounds are distances in the ordering value;
    /// rows that tie with the current row are in the frame together.
    #[must_use]
    pub const fn range(start: Bound, end: Bound) -> Self {
        Self {
            unit: FrameUnit::Range,
            start,
            end: Some(end),
        }
    }

    /// `GROUPS BETWEEN start AND end`: bounds count groups of tied rows.
    #[must_use]
    pub const fn groups(start: Bound, end: Bound) -> Self {
        Self {
            unit: FrameUnit::Groups,
            start,
            end: Some(end),
        }
    }
}

/// The window of a window function, over the rows of a query with scope `S`:
/// `OVER (PARTITION BY … ORDER BY … frame)`. `S` is inferred from the query the
/// function is selected in.
pub struct Window<S> {
    ast: WindowAst,
    _marker: PhantomData<fn() -> S>,
}

impl<S> Default for Window<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Clone for Window<S> {
    fn clone(&self) -> Self {
        Self {
            ast: self.ast.clone(),
            _marker: PhantomData,
        }
    }
}

impl<S> Window<S> {
    /// The whole result as one partition, in no order: `OVER ()`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            ast: WindowAst::default(),
            _marker: PhantomData,
        }
    }

    /// `PARTITION BY` one expression or a tuple of expressions.
    #[must_use]
    pub fn partition_by<X, I>(mut self, exprs: X) -> Self
    where
        X: crate::query::Projection<S, I>,
    {
        exprs.nodes(&mut self.ast.partition);
        self
    }

    /// `ORDER BY` inside the window; takes what a query's `order` takes.
    #[must_use]
    pub fn order<O, I>(mut self, order: O) -> Self
    where
        O: IntoOrder<S, I>,
    {
        order.into_orders(&mut self.ast.order);
        self
    }

    /// The frame. Without one the database's default applies: with an `ORDER BY`,
    /// from the start of the partition through the current row and its ties.
    #[must_use]
    pub const fn frame(mut self, frame: Frame) -> Self {
        self.ast.frame = Some((frame.unit, frame.start.ast(), frame.end_ast()));
        self
    }

    /// A reference to a window the query defines with `window(name, ..)`: `OVER "name"`.
    #[must_use]
    pub fn named(name: &'static str) -> Self {
        Self {
            ast: WindowAst {
                named: Some((name, true)),
                ..WindowAst::default()
            },
            _marker: PhantomData,
        }
    }

    /// Like [`Window::named`], with the name written as given instead of quoted: `OVER name`
    /// (Arel's `over(Arel.sql("name"))`).
    #[must_use]
    pub fn named_unquoted(name: &'static str) -> Self {
        Self {
            ast: WindowAst {
                named: Some((name, false)),
                ..WindowAst::default()
            },
            _marker: PhantomData,
        }
    }

    pub(crate) fn into_ast(self) -> WindowAst {
        self.ast
    }
}

fn over(func: Node, window: WindowAst) -> Node {
    func.map_call(|call| Node::Over {
        func: Box::new(call),
        window: Box::new(window),
    })
}

/// A window function that still needs its window: finish it with `over(..)`.
#[must_use = "a window function needs `.over(Window::new()..)`"]
pub struct WindowFn<A, T, N> {
    node: Node,
    #[allow(clippy::type_complexity)]
    _marker: PhantomData<fn() -> (A, T, N)>,
}

impl<A, T, N> WindowFn<A, T, N> {
    fn new(func: Func, args: Vec<Node>) -> Self {
        Self {
            node: Node::Func(func, args),
            _marker: PhantomData,
        }
    }

    /// `OVER (window)`.
    #[must_use]
    pub fn over<S, I>(self, window: Window<S>) -> Expr<Over<S>, T, N>
    where
        A: Within<S, I>,
    {
        Expr::from_node(over(self.node, window.ast))
    }
}

/// `ROW_NUMBER()`: 1, 2, 3 … in the window's order.
pub fn row_number() -> WindowFn<(), i64, NotNull> {
    WindowFn::new(Func::RowNumber, Vec::new())
}

/// `RANK()`: ties share a rank and leave a gap after it.
pub fn rank() -> WindowFn<(), i64, NotNull> {
    WindowFn::new(Func::Rank, Vec::new())
}

/// `DENSE_RANK()`: ties share a rank, with no gaps.
pub fn dense_rank() -> WindowFn<(), i64, NotNull> {
    WindowFn::new(Func::DenseRank, Vec::new())
}

/// `LAG(expr)`: the value in the previous row of the window; NULL in the first.
pub fn lag<X: IntoExpr>(expr: X) -> WindowFn<X::Scope, X::Type, Nullable> {
    WindowFn::new(Func::Lag, vec![expr.into_node()])
}

/// `LEAD(expr)`: the value in the next row of the window; NULL in the last.
pub fn lead<X: IntoExpr>(expr: X) -> WindowFn<X::Scope, X::Type, Nullable> {
    WindowFn::new(Func::Lead, vec![expr.into_node()])
}

/// `LAG(expr, offset)`: the value `offset` rows back in the window; NULL before the first.
pub fn lag_by<X: IntoExpr>(expr: X, offset: i32) -> WindowFn<X::Scope, X::Type, Nullable> {
    WindowFn::new(Func::LagBy, vec![expr.into_node(), val(offset).into_node()])
}

/// `LAG(expr, offset, default)`: like [`lag_by`], with `default` instead of NULL.
pub fn lag_or<X: IntoExpr>(
    expr: X,
    offset: i32,
    default: X::Type,
) -> WindowFn<X::Scope, X::Type, NotNull>
where
    X::Type: SqlType,
{
    WindowFn::new(
        Func::LagBy,
        vec![
            expr.into_node(),
            val(offset).into_node(),
            val(default).into_node(),
        ],
    )
}

/// `LEAD(expr, offset)`: the value `offset` rows ahead in the window; NULL after the last.
pub fn lead_by<X: IntoExpr>(expr: X, offset: i32) -> WindowFn<X::Scope, X::Type, Nullable> {
    WindowFn::new(
        Func::LeadBy,
        vec![expr.into_node(), val(offset).into_node()],
    )
}

/// `LEAD(expr, offset, default)`: like [`lead_by`], with `default` instead of NULL.
pub fn lead_or<X: IntoExpr>(
    expr: X,
    offset: i32,
    default: X::Type,
) -> WindowFn<X::Scope, X::Type, NotNull>
where
    X::Type: SqlType,
{
    WindowFn::new(
        Func::LeadBy,
        vec![
            expr.into_node(),
            val(offset).into_node(),
            val(default).into_node(),
        ],
    )
}

/// `FIRST_VALUE(expr)`: `expr` in the first row of the window frame.
pub fn first_value<X: IntoExpr>(expr: X) -> WindowFn<X::Scope, X::Type, X::Null> {
    WindowFn::new(Func::FirstValue, vec![expr.into_node()])
}

/// `LAST_VALUE(expr)`: `expr` in the last row of the window frame. With the default frame
/// that is the current row; give the window a frame that runs to `UNBOUNDED FOLLOWING`.
pub fn last_value<X: IntoExpr>(expr: X) -> WindowFn<X::Scope, X::Type, X::Null> {
    WindowFn::new(Func::LastValue, vec![expr.into_node()])
}

/// `NTILE(n)`: splits the window's rows into `n` ordered buckets, numbered from 1.
pub fn ntile(buckets: i32) -> WindowFn<(), i32, NotNull> {
    WindowFn::new(Func::Ntile, vec![val(buckets).into_node()])
}

impl<A, T, N> Expr<Agg<A>, T, N> {
    /// The aggregate as a window function: `agg OVER (window)`, one value per row
    /// instead of one per group.
    #[must_use]
    pub fn over<S, I>(self, window: Window<S>) -> Expr<Over<S>, T, N>
    where
        A: Within<S, I>,
    {
        Expr::from_node(over(self.node, window.ast))
    }

    /// A conditional aggregate: `agg FILTER (WHERE cond)`, the aggregate over the
    /// rows that satisfy `cond`.
    #[must_use]
    pub fn filter<C>(self, cond: Cond<C>) -> Expr<Agg<(A, C)>, T, N> {
        Expr::from_node(self.node.map_call(|call| Node::Filter {
            aggregate: Box::new(call),
            cond: Box::new(cond.node),
        }))
    }
}

/// `COUNT(expr)`: the rows where `expr` is not NULL.
pub fn count_of<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, i64, NotNull> {
    func_expr(Func::Count, vec![expr.into_node()])
}

/// `COUNT(DISTINCT expr)`.
pub fn count_distinct<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, i64, NotNull> {
    func_expr(Func::CountDistinct, vec![expr.into_node()])
}

/// A type `SUM` is defined for, and the type of the sum.
#[doc(hidden)]
pub trait Summable: SqlType {
    /// The Rust type of the sum.
    type Sum: SqlType + Default;
    #[doc(hidden)]
    const CAST: Option<LogicalType>;
    /// The sum as Rails reads it (`type_cast_calculated_value`): zero over no rows, cast with the column type.
    #[doc(hidden)]
    fn read_sum<X: IntoExpr<Type = Self>>(sum: Option<Self::Sum>, _: bool) -> Option<Self::Sum> {
        Some(sum.unwrap_or_default())
    }
}

macro_rules! summable {
    ($($t:ty => $sum:ty, $cast:ident;)*) => {$(impl Summable for $t {
        type Sum = $sum;
        const CAST: Option<LogicalType> = Some(LogicalType::$cast);
    })*};
}
summable! { i16 => i64, BigInt; i32 => i64, BigInt; i64 => i64, BigInt; f32 => f64, Double; f64 => f64, Double; }
impl Summable for Decimal {
    type Sum = Self;
    const CAST: Option<LogicalType> = None;
    // SQLite sums a decimal as a float, which Rails casts through the column type; PostgreSQL's numeric sum is exact.
    fn read_sum<X: IntoExpr<Type = Self>>(sum: Option<Self>, sqlite: bool) -> Option<Self> {
        Some(sum.map_or(Self::ZERO, |s| if sqlite { X::post(s) } else { s }))
    }
}

/// `SUM(expr)`; NULL over no rows. Integer sums are cast to 64 bits, so a sum that
/// does not fit is an error rather than a silent change of type.
pub fn sum<X>(expr: X) -> Expr<Agg<X::Scope>, <X::Type as Summable>::Sum, Nullable>
where
    X: IntoExpr,
    X::Type: Summable,
{
    let func = X::SCALE.map_or(Func::Sum, |scale| Func::DecimalSum {
        distinct: false,
        scale,
    });
    let node = Node::Func(func, vec![expr.into_node()]);
    Expr::from_node(match <X::Type as Summable>::CAST {
        Some(to) => Node::Cast(Box::new(node), to),
        None => node,
    })
}

/// `SUM(DISTINCT expr)`: each value counted once. Rails' `distinct.sum(:col)`.
pub fn sum_distinct<X>(expr: X) -> Expr<Agg<X::Scope>, <X::Type as Summable>::Sum, Nullable>
where
    X: IntoExpr,
    X::Type: Summable,
{
    let func = X::SCALE.map_or(Func::SumDistinct, |scale| Func::DecimalSum {
        distinct: true,
        scale,
    });
    let node = Node::Func(func, vec![expr.into_node()]);
    Expr::from_node(match <X::Type as Summable>::CAST {
        Some(to) => Node::Cast(Box::new(node), to),
        None => node,
    })
}

/// `AVG(DISTINCT expr)` as a double: each value counted once. Rails'
/// `distinct.average(:col)`.
pub fn avg_distinct<X>(expr: X) -> Expr<Agg<X::Scope>, f64, Nullable>
where
    X: IntoExpr,
    X::Type: Summable,
{
    let node = Node::Func(Func::AvgDistinct, vec![expr.into_node()]);
    Expr::from_node(Node::Cast(Box::new(node), LogicalType::Double))
}

/// `AVG(expr)` as a double; NULL over no rows.
pub fn avg<X>(expr: X) -> Expr<Agg<X::Scope>, f64, Nullable>
where
    X: IntoExpr,
    X::Type: Summable,
{
    let node = Node::Func(Func::Avg, vec![expr.into_node()]);
    Expr::from_node(Node::Cast(Box::new(node), LogicalType::Double))
}

/// A type whose `AVG` the database computes exactly (integers and decimals).
#[doc(hidden)]
pub trait DecimalAverage: SqlType {}
impl DecimalAverage for i16 {}
impl DecimalAverage for i32 {}
impl DecimalAverage for i64 {}
impl DecimalAverage for Decimal {}

/// `AVG(expr)` as a [`Decimal`], sent as written (no cast); NULL over no rows.
/// Rails' `average` of an integer or decimal column, which is a `BigDecimal`. On
/// PostgreSQL the average is `NUMERIC`; SQLite averages in floating point, so the
/// decimal is the float's shortest text.
pub fn avg_decimal<X>(expr: X) -> Expr<Agg<X::Scope>, Decimal, Nullable>
where
    X: IntoExpr,
    X::Type: DecimalAverage,
{
    func_expr(Func::Avg, vec![expr.into_node()])
}

/// `AVG(DISTINCT expr)` as a [`Decimal`], sent as written: Rails' `distinct.average(:col)` of an
/// integer or decimal column, a `BigDecimal` (see [`avg_decimal`]); NULL over no rows.
pub fn avg_distinct_decimal<X>(expr: X) -> Expr<Agg<X::Scope>, Decimal, Nullable>
where
    X: IntoExpr,
    X::Type: DecimalAverage,
{
    func_expr(Func::AvgDistinct, vec![expr.into_node()])
}

/// `AVG(expr)` of an interval column, an interval (Rails averages an interval column to a
/// duration); NULL over no rows.
pub fn avg_interval<X>(expr: X) -> Expr<Agg<X::Scope>, crate::pg_value::PgInterval, Nullable>
where
    X: IntoExpr<Type = crate::pg_value::PgInterval>,
{
    func_expr(Func::Avg, vec![expr.into_node()])
}

/// `MIN(expr)`; NULL over no rows.
pub fn min<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable> {
    func_expr(Func::Min, vec![expr.into_node()])
}

/// `MAX(expr)`; NULL over no rows.
pub fn max<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable> {
    func_expr(Func::Max, vec![expr.into_node()])
}

/// A function the caller names (Rails `Arel::Nodes::NamedFunction`): `function::<i64>("omg", [raw_expr::<i64>("*")])` is
/// `omg(*)`. The name is written as given and is never request data; `T` is the type the caller says it returns.
#[must_use]
pub fn function<T: SqlType>(
    name: &str,
    args: impl IntoIterator<Item = Expr<(), T, Nullable>>,
) -> Expr<(), T, Nullable> {
    Expr::from_node(Node::Call(
        name.to_owned(),
        args.into_iter().map(Expr::into_node).collect(),
    ))
}

/// An operator the caller names between two expressions (Rails `Arel::Nodes::InfixOperation`):
/// `infix::<f64, _, _, _>(Place::spot, "<->", home)` is `spot <-> $1`. The operator is written as given; `T` is the
/// type the caller says it returns. In a condition, compare it or use `raw::condition`.
#[must_use]
pub fn infix<T, L, U, R>(left: L, operator: &'static str, right: R) -> Expr<R::Out, T, Nullable>
where
    T: SqlType,
    L: IntoExpr,
    R: Operand<Expr<L::Scope, U, L::Null>, U>,
{
    let op = BinOp::Named(operator);
    Expr::from_node(left.into_node().binary(op, right.operand_node().0))
}

/// An operator the caller names in front of an expression (Rails `Arel::Nodes::UnaryOperation`):
/// `prefix::<f64, _>("|/", Shape::area)` is `|/ area`. The operator is written as given; `T` is the type the caller
/// says it returns.
#[must_use]
pub fn prefix<T: SqlType, X: IntoExpr>(
    operator: &'static str,
    expr: X,
) -> Expr<X::Scope, T, Nullable> {
    Expr::from_node(Node::Prefix(operator, Box::new(expr.into_node())))
}

/// `MIN(DISTINCT expr)`; NULL over no rows.
pub fn min_distinct<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable> {
    func_expr(Func::MinDistinct, vec![expr.into_node()])
}

/// `MAX(DISTINCT expr)`; NULL over no rows.
pub fn max_distinct<X: IntoExpr>(expr: X) -> Expr<Agg<X::Scope>, X::Type, Nullable> {
    func_expr(Func::MaxDistinct, vec![expr.into_node()])
}

/// `COALESCE(expr, fallback)`: never NULL.
pub fn coalesce<X, V>(expr: X, fallback: V) -> Expr<X::Scope, X::Type, NotNull>
where
    X: IntoExpr,
    V: Value<X, X::Type>,
{
    func_expr(
        Func::Coalesce,
        vec![expr.into_node(), Node::Bind(fallback.into_bind())],
    )
}

/// `COALESCE(expr, fallback)` over a column of a left-joined table: never NULL, and read as
/// the column's own type, not `Option` of it. `coalesce` keeps the left-joined scope, so a
/// projection still wraps its result in `Option`; this one does not:
/// `select((Variant::sku, coalesce_joined(Stock::available, 0)))` is `(String, i64)`.
pub fn coalesce_joined<X, V>(expr: X, fallback: V) -> Expr<Agg<X::Scope>, X::Type, NotNull>
where
    X: IntoExpr,
    V: Value<X, X::Type>,
{
    func_expr(
        Func::Coalesce,
        vec![expr.into_node(), Node::Bind(fallback.into_bind())],
    )
}

/// The larger of an expression and a value, row by row (`GREATEST(x, v)`; SQLite's scalar
/// `MAX(x, v)`). Both must be non-NULL: the databases disagree on what a NULL does here.
pub fn greatest<X, V>(expr: X, other: V) -> Expr<X::Scope, X::Type, NotNull>
where
    X: IntoExpr,
    V: Value<X, X::Type>,
{
    func_expr(
        Func::Greatest,
        vec![expr.into_node(), Node::Bind(other.into_bind())],
    )
}

/// The smaller of an expression and a value, row by row (`LEAST(x, v)`; SQLite's scalar
/// `MIN(x, v)`). Both must be non-NULL.
pub fn least<X, V>(expr: X, other: V) -> Expr<X::Scope, X::Type, NotNull>
where
    X: IntoExpr,
    V: Value<X, X::Type>,
{
    func_expr(
        Func::Least,
        vec![expr.into_node(), Node::Bind(other.into_bind())],
    )
}

/// The expression `coalesce_of(X, Y)` builds.
pub type Coalesced<X, Y> = Expr<
    (<X as IntoExpr>::Scope, <Y as IntoExpr>::Scope),
    <X as IntoExpr>::Type,
    <Y as IntoExpr>::Null,
>;

/// `COALESCE(a, b)` of two expressions: `a` unless it is NULL, else `b` (the fallback is an
/// expression, possibly of another table).
pub fn coalesce_of<X, Y>(first: X, fallback: Y) -> Coalesced<X, Y>
where
    X: IntoExpr,
    Y: IntoExpr<Type = X::Type>,
{
    func_expr(
        Func::Coalesce,
        vec![first.into_node(), fallback.into_node()],
    )
}

/// A value read from a table the query joins, written as a value of the table being updated
/// (`SET name = pets.name` in `Toy::query().joins(Toy::pet).change().set(Toy::name, joined::<Toy, _>(Pet::name))`,
/// Rails `update_all("name = pets.name")`). The join is the caller's: a table the query does not
/// join is reported by the database.
pub fn joined<M, X: IntoExpr>(expr: X) -> Expr<M, X::Type, X::Null> {
    Expr::from_node(expr.into_node())
}

/// `lower(expr)`.
pub fn lower<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, String, X::Null> {
    func_expr(Func::Lower, vec![expr.into_node()])
}

/// `expr COLLATE collation`: compare, sort or group text under a collation for one statement
/// (Arel's `Attribute#collate`). `Collation::Binary` is `BINARY` on SQLite and `"C"` on
/// PostgreSQL; `Collation::NoCase` is SQLite's `NOCASE` and an `Error::Unsupported` on
/// PostgreSQL (use `lower`); `Collation::Named` is the quoted name on both.
pub fn collate<X: IntoExpr<Type = String>>(
    expr: X,
    collation: crate::migrate::Collation,
) -> Expr<X::Scope, String, X::Null> {
    use crate::ast::ddl::CollationDef;
    use crate::migrate::Collation;
    let def = match collation {
        Collation::Binary => CollationDef::Binary,
        Collation::NoCase => CollationDef::NoCase,
        Collation::Named(name) => CollationDef::Named(name),
    };
    Expr::from_node(Node::Collate(Box::new(expr.into_node()), def))
}

/// `upper(expr)`.
pub fn upper<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, String, X::Null> {
    func_expr(Func::Upper, vec![expr.into_node()])
}

/// `rtrim(expr)`: the text without its trailing spaces. A `char(n)` column is blank-padded to
/// `n`, so `rtrim(city).eq("SPRINGFIELD")` is the comparison that ignores the padding.
pub fn rtrim<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, String, X::Null> {
    func_expr(Func::RTrim, vec![expr.into_node()])
}

/// `ltrim(expr)`: the text without its leading spaces.
pub fn ltrim<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, String, X::Null> {
    func_expr(Func::LTrim, vec![expr.into_node()])
}

/// `trim(expr)`: the text without leading or trailing spaces.
pub fn trim<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, String, X::Null> {
    func_expr(Func::Trim, vec![expr.into_node()])
}

/// `EXTRACT(part FROM expr)`: Arel's `Attribute#extract`. SQLite, which has no `EXTRACT`,
/// reads the field with `strftime`. NULL for a NULL argument. The calendar date is [`date`].
pub fn extract<X: IntoExpr>(part: DatePart, expr: X) -> Expr<X::Scope, i64, Nullable> {
    func_expr(Func::Extract(part), vec![expr.into_node()])
}

/// The calendar date of a timestamp or date expression: `date(x)` on SQLite, `CAST(x AS DATE)`
/// on PostgreSQL. Group by it for per-day buckets. NULL for a NULL argument.
pub fn date<X: IntoExpr>(expr: X) -> Expr<X::Scope, crate::types::Date, X::Null> {
    func_expr(Func::Date, vec![expr.into_node()])
}

/// A timestamp cut down to the start of its hour, day, month or year: `date_trunc` on
/// PostgreSQL, `strftime` on SQLite. Group by it for per-hour buckets. NULL for a NULL argument.
pub fn date_trunc<X: IntoExpr<Type = Timestamp>>(
    unit: TruncUnit,
    expr: X,
) -> Expr<X::Scope, Timestamp, X::Null> {
    func_expr(Func::DateTrunc(unit), vec![expr.into_node()])
}

/// A date moved by `days` whole days, negative to go back: `date(x, '+1 day')` on
/// SQLite, `CAST(x + INTERVAL '1 day' AS DATE)` on PostgreSQL. NULL for a NULL argument. The
/// step of a recursive day series (`Query::recursive_cte`).
pub fn add_days<X: IntoExpr<Type = Date>>(expr: X, days: i32) -> Expr<X::Scope, Date, X::Null> {
    func_expr(Func::AddDays(days), vec![expr.into_node()])
}

/// Whole seconds from `earlier` to `later`: `CAST((julianday(later) - julianday(earlier))
/// times 86400 AS INTEGER)` on SQLite (floating, truncating toward zero), `CAST(FLOOR(EXTRACT(EPOCH
/// FROM later - earlier)) AS BIGINT)` on PostgreSQL. NULL when either side is NULL.
pub fn seconds_between<A, B>(later: A, earlier: B) -> Expr<(A::Scope, B::Scope), i64, Nullable>
where
    A: IntoExpr<Type = Timestamp>,
    B: IntoExpr<Type = Timestamp>,
{
    func_expr(
        Func::SecondsBetween,
        vec![later.into_node(), earlier.into_node()],
    )
}

/// The text of one top-level key of a JSON document: `JsonPath::text_at(&[key])`.
/// The key is a literal, never a path, so a dotted key such as `a.b` names one key. NULL when
/// the key is absent, the value is JSON null or the value is not a string; compare it with
/// `.eq("pro")`.
pub fn json_text<X>(doc: X, key: &str) -> Expr<X::Scope, String, Nullable>
where
    X: IntoExpr,
    X::Type: JsonType,
{
    doc.text_at(&[key])
}

/// Whole days from `earlier` to `later` (`later - earlier`, truncated toward zero). SQLite
/// renders `CAST(julianday(a) - julianday(b) AS INTEGER)`, PostgreSQL `(a::date - b::date)`.
/// NULL when either side is NULL.
pub fn days_between<A: IntoExpr, B: IntoExpr>(
    later: A,
    earlier: B,
) -> Expr<A::Scope, i64, Nullable> {
    func_expr(
        Func::DaysBetween,
        vec![later.into_node(), earlier.into_node()],
    )
}

/// `ABS(expr)`: Arel's `NamedFunction.new("abs", [column])`. The type and nullability are the
/// argument's.
pub fn abs<X: IntoExpr>(expr: X) -> Expr<X::Scope, X::Type, X::Null> {
    func_expr(Func::Abs, vec![expr.into_node()])
}

/// `ROUND(expr, digits)`: the value rounded half away from zero to `digits` places, as
/// SQLite's `round` and PostgreSQL's numeric `round` do. The type and nullability are the
/// argument's. `digits` is bound as a 32-bit integer, the width PostgreSQL's `round(numeric, int)`
/// takes.
pub fn round<X: IntoExpr>(expr: X, digits: i32) -> Expr<X::Scope, X::Type, X::Null> {
    func_expr(
        Func::Round,
        vec![expr.into_node(), Node::Bind(Bind::I32(digits))],
    )
}

/// `expr` rounded to `digits` places by `mode`: the modes `round` (half away from zero)
/// does not cover, as one expression both dialects render. The type and nullability are the
/// argument's. Exact on PostgreSQL `numeric`; on SQLite a double, taken to nine places once scaled.
pub fn round_mode<X: IntoExpr>(
    expr: X,
    digits: i32,
    mode: crate::ast::RoundMode,
) -> Expr<X::Scope, X::Type, X::Null> {
    func_expr(Func::RoundMode(mode, digits), vec![expr.into_node()])
}

/// `CAST(expr AS T)`: the expression read as the SQL type of `T`. The nullability is the
/// argument's.
pub fn cast<T: SqlType, X: IntoExpr>(expr: X) -> Expr<X::Scope, T, X::Null> {
    Expr::from_node(Node::Cast(Box::new(expr.into_node()), T::LOGICAL))
}

/// Read an expression through an attribute type, with no change to the SQL: Rails types a plucked
/// column or a select alias by the attribute of the same name (`pluck("price * 2 AS price")` is read
/// by `attribute :price, :cents`). `X` is what the column stores; the result is the attribute.
pub fn typed_as<A: crate::types::AttributeType, X: IntoExpr<Type = A::Db>>(
    expr: X,
) -> Expr<X::Scope, crate::types::Attr<A>, X::Null> {
    Expr::from_node(expr.into_node())
}

/// The stored value of an attribute column, for SQL that works on it (`price * 2`); the inverse of
/// [`typed_as`].
pub fn as_db<A: crate::types::AttributeType, X: IntoExpr<Type = crate::types::Attr<A>>>(
    expr: X,
) -> Expr<X::Scope, A::Db, X::Null> {
    Expr::from_node(expr.into_node())
}

/// `length(expr)` in characters.
pub fn length<X: IntoExpr<Type = String>>(expr: X) -> Expr<X::Scope, i64, X::Null> {
    Expr::from_node(Node::Cast(
        Box::new(Node::Func(Func::Length, vec![expr.into_node()])),
        LogicalType::BigInt,
    ))
}

/// Arithmetic between an expression and an operand; used by the operator impls that
/// `#[model]` generates for numeric columns. The result is nullable when either side
/// is, and has the type [`Common`] gives the two sides.
#[doc(hidden)]
#[allow(clippy::type_complexity)]
pub fn arithmetic<X, V>(
    left: X,
    op: Arith,
    right: V,
) -> Expr<V::Out, V::Ty, <X::Null as Nullability>::Or<V::Null>>
where
    X: IntoExpr,
    V: ArithRhs<X>,
{
    Expr::from_node(left.into_node().binary(op.op(), right.arith_node().0))
}

/// A comparison between an expression and an operand; used by the comparison
/// methods that `#[model]` generates on column markers.
#[doc(hidden)]
pub fn compare<X, V>(left: X, op: Cmp, right: V) -> Cond<V::Out>
where
    X: IntoExpr,
    V: Operand<X, X::Type>,
{
    let left = if matches!(op, Cmp::Eq | Cmp::Ne) {
        array_cast::<X, V>(left)
    } else {
        left.into_node()
    };
    Cond::from_node(left.binary(op.op(), right.operand_node().0))
}

/// A comparison between an expression and a [`Comparand`]; used by every comparison method on
/// column markers (`eq`/`ne` too, so an integer column compares with a `f64` expression). An
/// `=`/`<>` against a text array casts the left side to `text[]`, as [`Compare::eq`] does:
/// PostgreSQL has no `varchar[] = text[]` operator.
#[doc(hidden)]
pub fn compare_ordered<X, V, W>(left: X, op: Cmp, right: V) -> Cond<V::Out>
where
    X: IntoExpr,
    V: Comparand<X, W>,
{
    let text_array = matches!(op, Cmp::Eq | Cmp::Ne) && V::compares_as_text_array();
    let (left, right) = (
        text_array_cast(left.into_node(), text_array),
        right.comparand_node().0,
    );
    if matches!(op, Cmp::Eq)
        && let Some(encryption) = X::Type::ENCRYPTION
        && let Node::Bind(bind) = &right
        && let Some(forms) = encryption.query_forms(bind)
    {
        let forms = forms.into_iter().map(Node::Bind).collect();
        return Cond::from_node(Node::within(left, forms, false));
    }
    Cond::from_node(left.binary(op.op(), right))
}

/// The key of a polymorphic field as a node: its column, or the row of its columns when the
/// key is composite (`id = (a, b)`).
fn morph_id_node<P: Morph>() -> Node {
    let table = <P::Model as Model>::TABLE;
    match P::ID_COLUMNS {
        [only] => Node::column(table, only),
        columns => Node::Row(
            columns
                .iter()
                .map(|column| Node::column(table, column))
                .collect(),
        ),
    }
}

/// The key of a polymorphic reference split over the field's key columns: the bind itself
/// for one column, the parts of a `Bind::Row` for a composite key (`id = (a, b)`).
#[doc(hidden)]
#[must_use]
pub fn morph_id_columns<P: Morph>(id: Bind) -> Vec<(&'static str, Bind)> {
    split_key(P::ID_COLUMNS, id)
}

/// [`morph_id_columns`] over the columns themselves.
#[doc(hidden)]
#[must_use]
pub fn split_key(columns: &[&'static str], id: Bind) -> Vec<(&'static str, Bind)> {
    match (columns, id) {
        ([only], id) => vec![(*only, id)],
        (columns, Bind::Row(parts)) if columns.len() == parts.len() => {
            columns.iter().copied().zip(parts).collect()
        }
        (columns, _) => unreachable!(
            "a key of {} columns binds as a row of as many parts",
            columns.len()
        ),
    }
}

/// [`split_key`] without the columns an ordinary model field already writes (`shared[at]`): a
/// `#[polymorphic(.., id = (blog_id, parent_id))]` whose `blog_id` is a field of the model.
#[doc(hidden)]
#[must_use]
pub fn split_key_owned(
    columns: &[&'static str],
    shared: &[bool],
    id: Bind,
) -> Vec<(&'static str, Bind)> {
    let all = split_key(columns, id);
    all.into_iter()
        .zip(shared)
        .filter_map(|(part, shared)| (!shared).then_some(part))
        .collect()
}

/// Part `at` of a composite key's bind (the value of its `at`-th column).
#[doc(hidden)]
#[must_use]
pub fn morph_key_part(id: Bind, at: usize) -> Bind {
    match id {
        Bind::Row(mut parts) => parts.swap_remove(at),
        other => other,
    }
}

/// `id_column IS NULL`: the rows with no polymorphic reference (Rails `where(field: nil)`
/// tests the key column only).
#[doc(hidden)]
#[must_use]
pub fn morph_none<P: Morph>() -> Cond<P::Model> {
    let table = <P::Model as Model>::TABLE;
    Cond::from_node(Node::IsNull(Box::new(Node::column(table, P::ID_COLUMN))))
}

/// `id_column IS NOT NULL`: the rows that have a reference.
#[doc(hidden)]
#[must_use]
pub fn morph_some<P: Morph>() -> Cond<P::Model> {
    let table = <P::Model as Model>::TABLE;
    Cond::from_node(Node::IsNotNull(Box::new(Node::column(table, P::ID_COLUMN))))
}

/// What the setter of an optional polymorphic reference accepts: the key enum or a
/// model key, `Some(..)`, or `None`. `W` is an inferred witness, as for [`Assign`].
#[doc(hidden)]
pub trait MorphAssign<K, W> {
    #[doc(hidden)]
    fn into_morph(self) -> Option<K>;
}

impl<K, V: Into<K>> MorphAssign<K, Plain> for V {
    fn into_morph(self) -> Option<K> {
        Some(self.into())
    }
}

impl<K> MorphAssign<K, Optional> for Option<K> {
    fn into_morph(self) -> Self {
        self
    }
}

/// `type_column = stored`: the rows whose polymorphic reference is of one kind.
#[doc(hidden)]
#[must_use]
pub fn morph_is<P: Morph>(stored: &str) -> Cond<P::Model> {
    Cond::from_node(morph_kind::<P>(stored))
}

/// `type_column = stored AND id_column = id`: the rows that refer to one record.
#[doc(hidden)]
#[must_use]
pub fn morph_eq<P: Morph>(stored: &str, id: Bind) -> Cond<P::Model> {
    let key = morph_id_node::<P>().binary(BinOp::Eq, Node::Bind(id));
    Cond::from_node(morph_kind::<P>(stored).and(key))
}

/// The rows that refer to any of `refs` (`(stored kind, key)` pairs; Rails
/// `where(estimate_of: [a, b])`): per kind `type = k AND id = v` (one key) or
/// `type = k AND id IN (..)`, the kinds joined by `OR`, in the order first seen.
#[doc(hidden)]
#[must_use]
pub fn morph_any<P: Morph>(refs: Vec<(&'static str, Bind)>) -> Cond<P::Model> {
    morph_any_opt::<P>(refs.into_iter().map(Some).collect())
}

/// [`morph_any`] over references that may be `nil` (an optional `#[polymorphic]`): a `nil`
/// is `id_column IS NULL` (Rails `where(field: [nil, a])`), in the order first seen.
#[doc(hidden)]
#[must_use]
#[allow(clippy::expect_used, reason = "a group is never empty")]
pub fn morph_any_opt<P: Morph>(refs: Vec<Option<(&'static str, Bind)>>) -> Cond<P::Model> {
    let mut groups: Vec<(Option<&'static str>, Vec<Bind>)> = Vec::new();
    for entry in refs {
        let (kind, id) = match entry {
            Some((stored, id)) => (Some(stored), Some(id)),
            None => (None, None),
        };
        match groups.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, ids)) => ids.extend(id),
            None => groups.push((kind, id.into_iter().collect())),
        }
    }
    let mut terms = groups.into_iter().map(|(stored, mut ids)| {
        let key = morph_id_node::<P>();
        let Some(stored) = stored else {
            return Node::IsNull(Box::new(key));
        };
        let ids = if ids.len() == 1 {
            key.binary(BinOp::Eq, Node::Bind(ids.remove(0)))
        } else if P::ID_COLUMNS.len() > 1 {
            // A row-value list is not portable (SQLite has none): one equality per key.
            ids.into_iter()
                .map(|id| morph_id_node::<P>().binary(BinOp::Eq, Node::Bind(id)))
                .reduce(super::ast::Node::or)
                .expect("a group holds a key")
        } else {
            Node::within(key, ids.into_iter().map(Node::Bind).collect(), false)
        };
        morph_kind::<P>(stored).and(ids)
    });
    let Some(first) = terms.next() else {
        // `where(author: [])`: Rails writes `1=0`, the `IN ()` form.
        return Cond::from_node(Node::within(Node::Const(false), Vec::new(), false));
    };
    Cond::from_node(terms.fold(first, super::ast::Node::or))
}

/// `type = stored AND id IN (select)`: the rows that refer to a row of one kind picked by a
/// subquery.
#[doc(hidden)]
#[must_use]
pub fn morph_in_query<P: Morph>(stored: &str, query: crate::ast::SelectAst) -> Cond<P::Model> {
    let key = morph_id_node::<P>();
    Cond::from_node(morph_kind::<P>(stored).and(Node::InQuery {
        expr: Box::new(key),
        query: Box::new(query),
        negated: false,
    }))
}

fn morph_kind<P: Morph>(stored: &str) -> Node {
    Node::column(<P::Model as Model>::TABLE, P::TYPE_COLUMN)
        .binary(BinOp::Eq, Node::Bind(Bind::Text(stored.to_string())))
}

/// Row values (Rails `where([:a, :b] => [[1, 2], [3, 4]])`): a tuple of two to four
/// expressions is compared as one, `(a, b) IN ((1, 2), (3, 4))`. The columns may belong to
/// different joined tables. One tuple is `a = ? AND b = ?`.
pub trait RowCompare: Sized {
    /// The tables the columns read.
    type Scope;
    /// One value per column, the column's non-null Rust type.
    type Values;
    #[doc(hidden)]
    fn row_node(self) -> Node;
    #[doc(hidden)]
    fn values_node(values: Self::Values) -> Node;

    /// `(a, b) IN ((1, 2), ..)`. An empty list matches nothing. One tuple is `a = ? AND b = ?`,
    /// the shape Rails writes for it.
    fn in_list<L: IntoIterator<Item = Self::Values>>(self, values: L) -> Cond<Self::Scope> {
        let mut list: Vec<Node> = values.into_iter().map(Self::values_node).collect();
        match one_tuple(self.row_node(), &mut list) {
            Ok(all) => Cond::from_node(all),
            Err(columns) => Cond::from_node(Node::within(columns, list, false)),
        }
    }

    /// `(a, b) > (1, 2)`: the row-value comparison keyset pagination is built on.
    fn gt(self, values: Self::Values) -> Cond<Self::Scope> {
        Cond::from_node(self.row_node().binary(BinOp::Gt, Self::values_node(values)))
    }

    /// `(a, b) >= (1, 2)`.
    fn ge(self, values: Self::Values) -> Cond<Self::Scope> {
        Cond::from_node(self.row_node().binary(BinOp::Ge, Self::values_node(values)))
    }

    /// `(a, b) < (1, 2)`.
    fn lt(self, values: Self::Values) -> Cond<Self::Scope> {
        Cond::from_node(self.row_node().binary(BinOp::Lt, Self::values_node(values)))
    }

    /// `(a, b) <= (1, 2)`.
    fn le(self, values: Self::Values) -> Cond<Self::Scope> {
        Cond::from_node(self.row_node().binary(BinOp::Le, Self::values_node(values)))
    }

    /// `(a, b) NOT IN ((1, 2), ..)`. An empty list matches every row. One tuple is
    /// `NOT (a = ? AND b = ?)`, as Rails writes it.
    fn not_in_list<L: IntoIterator<Item = Self::Values>>(self, values: L) -> Cond<Self::Scope> {
        let mut list: Vec<Node> = values.into_iter().map(Self::values_node).collect();
        match one_tuple(self.row_node(), &mut list) {
            Ok(all) => Cond::from_node(all.negate()),
            Err(columns) => Cond::from_node(Node::within(columns, list, true)),
        }
    }
}

/// The columns of a row compared with exactly one tuple, as `a = ? AND b = ?`; any other
/// list gives the columns back.
#[allow(clippy::expect_used, reason = "a row value has at least one column")]
fn one_tuple(columns: Node, list: &mut Vec<Node>) -> std::result::Result<Node, Node> {
    if list.len() != 1 {
        return Err(columns);
    }
    match (columns, list.pop()) {
        (Node::Row(columns), Some(Node::Row(binds))) => Ok(columns
            .into_iter()
            .zip(binds)
            .map(|(column, bind)| column.binary(BinOp::Eq, bind))
            .reduce(|all, next| all.binary(BinOp::And, next))
            .expect("a row has columns")),
        _ => unreachable!("a row compares a row"),
    }
}

macro_rules! row_compare {
    ($(($t:ident, $v:ident, $i:tt)),+) => {
        impl<$($t: Compare),+> RowCompare for ($($t,)+) {
            type Scope = ($($t::Scope,)+);
            type Values = ($($t::Type,)+);
            fn row_node(self) -> Node {
                Node::Row(vec![$(self.$i.into_node()),+])
            }
            fn values_node(values: Self::Values) -> Node {
                Node::Row(vec![$(Node::Bind(SqlType::to_bind(&values.$i))),+])
            }
        }
    };
}
row_compare!((A, a, 0));
row_compare!((A, a, 0), (B, b, 1));
row_compare!((A, a, 0), (B, b, 1), (C, c, 2));
row_compare!((A, a, 0), (B, b, 1), (C, c, 2), (D, d, 3));

macro_rules! expr_arithmetic {
    ($($trait:ident, $method:ident, $op:ident;)+) => {
        $(
            impl<S, T, N, V> std::ops::$trait<V> for Expr<S, T, N>
            where
                T: SqlType,
                N: Nullability,
                V: ArithRhs<Expr<S, T, N>>,
            {
                type Output = Expr<V::Out, V::Ty, <N as Nullability>::Or<V::Null>>;
                fn $method(self, rhs: V) -> Self::Output {
                    arithmetic(self, Arith::$op, rhs)
                }
            }
        )+
    };
}

expr_arithmetic! {
    Add, add, Add;
    Sub, sub, Sub;
    Mul, mul, Mul;
    Div, div, Div;
    Rem, rem, Mod;
}

/// A `GROUP BY` element that groups by several dimensions at once (PostgreSQL's
/// `CUBE`, `ROLLUP` and `GROUPING SETS`). Built by [`cube`], [`rollup`] and
/// [`grouping_sets`], read by `group`. SQLite has none of them: the statement fails
/// with `Error::Unsupported`.
#[derive(Clone, Debug)]
pub struct GroupingElement<S> {
    pub(crate) node: Node,
    _marker: PhantomData<fn() -> S>,
}

/// One dimension of a grouping: a column or expression, or a parenthesised group of them
/// built by [`together`].
pub trait Dimension {
    /// The tables the dimension reads.
    type Scope;
    #[doc(hidden)]
    fn dimension_node(self) -> Node;
}

impl<X: IntoExpr> Dimension for X {
    type Scope = X::Scope;
    fn dimension_node(self) -> Node {
        self.into_node()
    }
}

/// Several columns that form one dimension: `CUBE ((a, b), c)` rather than `CUBE (a, b, c)`.
#[derive(Clone, Debug)]
pub struct Together<T>(T);

/// A parenthesised group of columns taken as one dimension of [`cube`], [`rollup`] or
/// [`grouping_sets`].
pub const fn together<T: RowCompare>(columns: T) -> Together<T> {
    Together(columns)
}

impl<T: RowCompare> Dimension for Together<T> {
    type Scope = T::Scope;
    fn dimension_node(self) -> Node {
        self.0.row_node()
    }
}

/// A tuple of [`Dimension`]s.
#[doc(hidden)]
pub trait Dimensions {
    /// The tables the dimensions read.
    type Scope;
    #[doc(hidden)]
    fn dimension_nodes(self) -> Vec<Node>;
}

macro_rules! dimensions {
    ($(($t:ident, $i:tt)),+) => {
        impl<$($t: Dimension),+> Dimensions for ($($t,)+) {
            type Scope = ($($t::Scope,)+);
            fn dimension_nodes(self) -> Vec<Node> {
                vec![$(self.$i.dimension_node()),+]
            }
        }
    };
}
dimensions!((A, 0));
dimensions!((A, 0), (B, 1));
dimensions!((A, 0), (B, 1), (C, 2));
dimensions!((A, 0), (B, 1), (C, 2), (D, 3));

fn grouping<D: Dimensions>(kind: GroupingKind, dimensions: D) -> GroupingElement<D::Scope> {
    GroupingElement {
        node: Node::Grouping(kind, dimensions.dimension_nodes()),
        _marker: PhantomData,
    }
}

/// `CUBE (a, b, ..)`: a group for every combination of the dimensions (PostgreSQL).
pub fn cube<D: Dimensions>(dimensions: D) -> GroupingElement<D::Scope> {
    grouping(GroupingKind::Cube, dimensions)
}

/// `ROLLUP (a, b, ..)`: a group for every prefix of the dimensions (PostgreSQL).
pub fn rollup<D: Dimensions>(dimensions: D) -> GroupingElement<D::Scope> {
    grouping(GroupingKind::Rollup, dimensions)
}

/// `GROUPING SETS (a, b, ..)`: a group for each listed dimension (PostgreSQL).
pub fn grouping_sets<D: Dimensions>(dimensions: D) -> GroupingElement<D::Scope> {
    grouping(GroupingKind::Sets, dimensions)
}

/// Witness: a [`GroupingElement`] given to `group`.
#[doc(hidden)]
pub struct ByGrouping<I>(PhantomData<fn() -> I>);

/// A column found by its string attribute name at run time (Rails `find_by("name" => ..)`): the
/// name is resolved against the model's own column list, so an unknown name is an error and
/// never reaches SQL. Behind [`Model::where_attribute`].
pub(crate) fn where_attribute<M: Model>(
    name: &str,
    value: &str,
) -> std::result::Result<Cond<M>, crate::error::Error> {
    use crate::error::Error;
    use crate::types::{Bind, LogicalType};
    let attribute = M::ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, attribute)| *attribute);
    let column = M::COLUMNS
        .iter()
        .find(|c| c.name == attribute || c.field == attribute)
        .ok_or_else(|| Error::UnknownAttribute {
            model: M::NAME,
            name: name.to_owned(),
        })?;
    if column.logical != LogicalType::Text {
        return Err(Error::Configuration(format!(
            "{}.{}: a string attribute lookup needs a text column",
            M::NAME,
            column.name
        )));
    }
    let forms = column.encryption.as_ref().map_or_else(
        || vec![value.to_owned()],
        |encryption| (encryption.stored_forms)(value),
    );
    Ok(Cond::from_node(Node::within(
        Node::column(M::TABLE, column.name),
        forms
            .into_iter()
            .map(|text| Node::Bind(Bind::Text(text)))
            .collect(),
        false,
    )))
}

/// The sign of a float infinity bound: `Some(1)` for `+inf`, `Some(-1)` for `-inf`.
fn infinity_sign(bind: &crate::types::Bind) -> Option<i8> {
    use crate::pg_value::PgKind;
    use crate::types::Bind;
    let of = |v: f64| v.is_infinite().then_some(if v > 0.0 { 1 } else { -1 });
    match bind {
        Bind::F64(v) => of(*v),
        Bind::F32(v) => of(f64::from(*v)),
        Bind::Pg(
            PgKind::Date | PgKind::Timestamp | PgKind::Timestamptz | PgKind::Numeric,
            held,
        ) => match held.message() {
            "infinity" | "Infinity" => Some(1),
            "-infinity" | "-Infinity" => Some(-1),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a range holds no value at all: it starts at `+inf` or ends at `-inf` (Arel's `between` writes it `1=0`).
fn empty_by_infinity(
    start: &std::ops::Bound<crate::types::Bind>,
    end: &std::ops::Bound<crate::types::Bind>,
) -> bool {
    use std::ops::Bound;
    let sign = |bound: &Bound<crate::types::Bind>| match bound {
        Bound::Included(bind) | Bound::Excluded(bind) => infinity_sign(bind),
        Bound::Unbounded => None,
    };
    sign(start) == Some(1) || sign(end) == Some(-1)
}

/// The bounds of a range as binds.
fn bound_binds<E, T, V: Clone + Value<E, T>>(
    range: &impl std::ops::RangeBounds<V>,
) -> (
    std::ops::Bound<crate::types::Bind>,
    std::ops::Bound<crate::types::Bind>,
) {
    let bind = |v: &V| v.clone().into_bind();
    (range.start_bound().map(bind), range.end_bound().map(bind))
}

/// `bound`, or no bound when it is infinite: Arel's `open_ended?`. An excluded infinity is dropped
/// too, so `0.0..f64::INFINITY` is `>= 0.0`.
fn unless_infinite(
    bound: std::ops::Bound<crate::types::Bind>,
) -> std::ops::Bound<crate::types::Bind> {
    use std::ops::Bound;
    match &bound {
        Bound::Included(bind) | Bound::Excluded(bind) if infinity_sign(bind).is_some() => {
            Bound::Unbounded
        }
        _ => bound,
    }
}

/// `expr` compared with the bounds there are, two comparisons put together by `join`; `Err(expr)`
/// when there is no bound. `ops` are the operators of an included and of an excluded start, then
/// of an included and of an excluded end.
fn compare_bounds(
    expr: Node,
    start: std::ops::Bound<crate::types::Bind>,
    end: std::ops::Bound<crate::types::Bind>,
    ops: [BinOp; 4],
    join: fn(Node, Node) -> Node,
) -> std::result::Result<Node, Node> {
    use std::ops::Bound;
    let side = |bound, included, excluded| match bound {
        Bound::Included(bind) => Some((included, Node::Bind(bind))),
        Bound::Excluded(bind) => Some((excluded, Node::Bind(bind))),
        Bound::Unbounded => None,
    };
    match (side(start, ops[0], ops[1]), side(end, ops[2], ops[3])) {
        (Some((from, low)), Some((to, high))) => {
            Ok(join(expr.clone().binary(from, low), expr.binary(to, high)))
        }
        (Some((op, bind)), None) | (None, Some((op, bind))) => Ok(expr.binary(op, bind)),
        (None, None) => Err(expr),
    }
}
