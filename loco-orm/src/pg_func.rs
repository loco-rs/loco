//! Operators and column plumbing for the PostgreSQL value types (D960, D963): the `Operand`/
//! `Value` impls a column of those types needs and the `RangeOps`, `HstoreOps`, `GeometricOps` and
//! `NetOps` traits. The values themselves live in `pg_value`; `loco_orm::pg` shows both.

use crate::pg_value::*;
use crate::types::{Bind, SqlType};

// ----- what a column of these types takes ------------------------------------------------

macro_rules! column_values {
    ($([$($g:tt)*] $t:ty;)+) => {$(
        impl<X, $($g)*> crate::expr::Operand<X, Self> for $t
        where
            Self: SqlType,
            X: crate::expr::IntoExpr<Type = Self>,
        {
            type Out = X::Scope;
            type Null = crate::types::NotNull;
            fn operand_node(self) -> crate::expr::Fragment {
                crate::expr::Fragment(crate::ast::Node::Bind(self.to_bind()))
            }
        }
        impl<X, $($g)*> crate::expr::Value<X, Self> for $t
        where
            Self: SqlType,
        {
            fn into_bind(self) -> Bind {
                self.to_bind()
            }
        }
        impl<X, Y, $($g)*> crate::expr::Present<X, Y> for $t {}
    )+};
}

column_values! {
    [] Point; [] Line; [] LSeg; [] Box2D; [] Path; [] Polygon; [] Circle;
    [] Vec<Point>; [] Vec<Line>; [] Vec<LSeg>; [] Vec<Box2D>; [] Vec<Path>; [] Vec<Polygon>;
    [] Vec<Circle>; [] Vec<PgInterval>; [] Vec<Inet>; [] Vec<Cidr>; [] Vec<MacAddr>;
    [] Money; [] PgInterval; [] IntervalText; [] Inet; [] Cidr; [] MacAddr; [] Hstore; [] HstoreArray; [] Citext;
    [] BitString; [] Xml;
    [T: RangeBound] PgRange<T>;
    [C: CompositeType] Composite<C>;
    [T] Infinitable<T>;
}

// ----- operators -------------------------------------------------------------------------

use crate::ast::{BinOp, Func, Node};
use crate::expr::{Cond, Expr, IntoExpr, Operand};
use crate::types::Nullable;

fn op<X: IntoExpr, V: Operand<X, X::Type>>(left: X, op: &'static str, right: V) -> Cond<V::Out> {
    Cond::from_node(
        left.into_node()
            .binary(BinOp::Pg(op), right.operand_node().0),
    )
}

/// A range type and its element.
#[doc(hidden)]
pub trait RangeType: SqlType {
    /// The element type.
    type Item: SqlType;
}
impl<T: RangeBound + SqlType> RangeType for PgRange<T> {
    type Item = T;
}

/// Operators of a range column (`int4range` and the others). PostgreSQL only.
pub trait RangeOps: IntoExpr
where
    Self::Type: RangeType,
{
    /// `self @> other`: this range holds the whole of `other`.
    fn contains<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
    /// `self @> value`: the value lies in the range.
    #[allow(clippy::type_complexity)]
    fn contains_value<V>(self, value: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as RangeType>::Item, Self::Null>,
            <Self::Type as RangeType>::Item,
        >,
    {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("@>"), value.operand_node().0),
        )
    }
    /// `self <@ other`: the whole of this range lies in `other`.
    fn contained_by<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<@", other)
    }
    /// `self && other`: the two ranges share a point.
    fn overlaps<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "&&", other)
    }
    /// `self << other`: this range ends before `other` starts.
    fn strictly_left_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<<", other)
    }
    /// `self >> other`: this range starts after `other` ends.
    fn strictly_right_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, ">>", other)
    }
    /// `self -|- other`: the ranges touch without overlapping.
    fn adjacent_to<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "-|-", other)
    }
    /// `self + other`: the union of two ranges that touch or overlap.
    fn union<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("+"), other.operand_node().0),
        )
    }
    /// `self * other`: the part both ranges share.
    fn intersection<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("*"), other.operand_node().0),
        )
    }
    /// `self - other`: this range without the part `other` covers.
    fn difference<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("-"), other.operand_node().0),
        )
    }
    /// `range_merge(self, other)`: the smallest range holding both.
    fn merge<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("range_merge"),
            vec![self.into_node(), other.operand_node().0],
        ))
    }
    /// `isempty(self)`: the range holds no point.
    fn is_empty(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(Func::Pg("isempty"), vec![self.into_node()]))
    }
    /// `lower(self)`: the lower bound, NULL when unbounded or empty.
    fn lower_bound(self) -> Expr<Self::Scope, <Self::Type as RangeType>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("lower"), vec![self.into_node()]))
    }
    /// `upper(self)`: the upper bound, NULL when unbounded or empty.
    fn upper_bound(self) -> Expr<Self::Scope, <Self::Type as RangeType>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("upper"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> RangeOps for X where X::Type: RangeType {}

#[doc(hidden)]
pub trait HstoreType: SqlType {}
impl HstoreType for Hstore {}

/// Operators of an `hstore` column. PostgreSQL only, with the `hstore` extension enabled.
pub trait HstoreOps: IntoExpr
where
    Self::Type: HstoreType,
{
    /// `self @> other`: every key and value of `other` is in this store.
    fn contains<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
    /// `self <@ other`: every key and value of this store is in `other`.
    fn contained_by<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<@", other)
    }
    /// `self ? key`: the key is present.
    fn has_key(self, key: &str) -> Cond<Self::Scope> {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("?"), Node::Bind(Bind::Text(key.to_owned()))),
        )
    }
    /// `self -> key`: the value of a key, NULL when the key is absent or its value is NULL.
    fn value(self, key: &str) -> Expr<Self::Scope, String, Nullable> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("->"), Node::Bind(Bind::Text(key.to_owned()))),
        )
    }
}
impl<X: IntoExpr> HstoreOps for X where X::Type: HstoreType {}

/// The key tests and edits PostgreSQL has over an `hstore`, beyond [`HstoreOps`] (D969).
pub trait HstoreEdit: IntoExpr
where
    Self::Type: HstoreType,
{
    /// `self ?& keys`: every key is present (an empty list is true).
    fn has_all_keys(self, keys: &[&str]) -> Cond<Self::Scope> {
        let node = self.into_node();
        Cond::from_node(keys.iter().fold(Node::Const(true), |acc, k| {
            acc.and(
                node.clone()
                    .binary(BinOp::Pg("?"), Node::Bind(Bind::Text((*k).to_owned()))),
            )
        }))
    }
    /// `self ?| keys`: at least one key is present (an empty list is false).
    fn has_any_key(self, keys: &[&str]) -> Cond<Self::Scope> {
        let node = self.into_node();
        let mut tests = keys.iter().map(|k| {
            node.clone()
                .binary(BinOp::Pg("?"), Node::Bind(Bind::Text((*k).to_owned())))
        });
        let Some(first) = tests.next() else {
            return Cond::from_node(Node::Const(false));
        };
        Cond::from_node(tests.fold(first, |acc, t| acc.or(t)))
    }
    /// `self || other`: the keys of `other` win. Use it in `update_all` to set keys in place.
    fn merge<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("||"), other.operand_node().0),
        )
    }
    /// `self - key`: the store without a key.
    fn without_key(self, key: &str) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("-"), Node::Bind(Bind::Text(key.to_owned()))),
        )
    }
}
impl<X: IntoExpr> HstoreEdit for X where X::Type: HstoreType {}

#[doc(hidden)]
pub trait Geometric: SqlType {}
impl Geometric for Point {}
impl Geometric for Circle {}
impl Geometric for Box2D {}
impl Geometric for Polygon {}
impl Geometric for Path {}
impl Geometric for LSeg {}
impl Geometric for Line {}

/// Operators of a geometric column. PostgreSQL only.
pub trait GeometricOps: IntoExpr
where
    Self::Type: Geometric,
{
    /// `self <-> other`: the distance between the two.
    fn distance<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, f64, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("<->"), other.operand_node().0),
        )
    }
    /// `self @> other`: this shape holds the whole of `other`.
    fn contains<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
    /// `self @> point`: the point lies in this shape.
    fn contains_point<V>(self, point: V) -> Cond<V::Out>
    where
        V: Operand<Expr<Self::Scope, Point, Self::Null>, Point>,
    {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("@>"), point.operand_node().0),
        )
    }
    /// `self <@ other`: the whole of this shape lies in `other`.
    fn contained_by<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<@", other)
    }
    /// `self && other`: the two shapes overlap.
    fn overlaps<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "&&", other)
    }
}
impl<X: IntoExpr> GeometricOps for X where X::Type: Geometric {}

#[doc(hidden)]
pub trait NetType: SqlType {}
impl NetType for Inet {}
impl NetType for Cidr {}

/// Operators of an `inet` or `cidr` column. PostgreSQL only.
pub trait NetOps: IntoExpr
where
    Self::Type: NetType,
{
    /// `self <<= network`: this address lies in the network (or is it).
    fn within<V: Operand<Self, Self::Type>>(self, network: V) -> Cond<V::Out> {
        op(self, "<<=", network)
    }
    /// `self >>= other`: this network holds the address or network (or is it).
    fn holds<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, ">>=", other)
    }
    /// `self && other`: either holds the other.
    fn overlaps<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "&&", other)
    }
}
impl<X: IntoExpr> NetOps for X where X::Type: NetType {}

/// `SUM(money)` is `money`.
impl crate::expr::Summable for Money {
    type Sum = Money;
    const CAST: Option<crate::types::LogicalType> = None;
}

/// `pg_try_advisory_lock(key)`: take the session-level advisory lock `key` without waiting;
/// the value is `false` when another session holds it (D1064). Run it with
/// [`select`](crate::query::select) on one connection: the lock belongs to that
/// session. PostgreSQL only.
pub fn try_advisory_lock<X: IntoExpr<Type = i64>>(
    key: X,
) -> Expr<X::Scope, bool, crate::types::NotNull> {
    Expr::from_node(Node::Func(
        Func::Pg("pg_try_advisory_lock"),
        vec![key.into_node()],
    ))
}

/// `pg_advisory_unlock(key)`: release a session-level advisory lock taken on this session;
/// `false` when the session did not hold it (D1064). PostgreSQL only.
pub fn advisory_unlock<X: IntoExpr<Type = i64>>(
    key: X,
) -> Expr<X::Scope, bool, crate::types::NotNull> {
    Expr::from_node(Node::Func(
        Func::Pg("pg_advisory_unlock"),
        vec![key.into_node()],
    ))
}

impl crate::exec::Connection {
    /// Try to take the session-level advisory lock `key` without waiting; `false` when another
    /// session holds it (Rails `get_advisory_lock`). PostgreSQL only: `Error::Unsupported`
    /// elsewhere. The lock belongs to this connection: [`Self::release_advisory_lock`] or closing
    /// it frees it. Runs [`try_advisory_lock`] through `select`.
    pub async fn advisory_lock(&self, key: i64) -> crate::error::Result<bool> {
        self.advisory_call(false, key).await
    }

    /// Release a session-level advisory lock taken on this connection; `false` when this
    /// connection did not hold it (Rails `release_advisory_lock`). PostgreSQL only.
    pub async fn release_advisory_lock(&self, key: i64) -> crate::error::Result<bool> {
        self.advisory_call(true, key).await
    }

    async fn advisory_call(&self, unlock: bool, key: i64) -> crate::error::Result<bool> {
        use crate::exec::Executor;
        use crate::expr::val;
        if self.dialect() != crate::error::Dialect::Postgres {
            return Err(crate::error::Error::Unsupported {
                feature: "advisory_lock",
                dialect: self.dialect(),
            });
        }
        let (held,) = if unlock {
            crate::query::select((advisory_unlock(val(key)),))
                .one(self)
                .await?
        } else {
            crate::query::select((try_advisory_lock(val(key)),))
                .one(self)
                .await?
        };
        Ok(held)
    }
}
