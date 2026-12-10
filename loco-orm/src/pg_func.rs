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
    [] Money; [] Oid; [] PgInterval; [] IntervalText; [] Inet; [] Cidr; [] MacAddr; [] Hstore; [] Ltree; [] HstoreArray; [] IntervalArray; [] Citext; [] Tsvector; [] Tsquery;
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

/// Like [`op`], the right side of another type than the left (an `inet` against a `cidr`).
fn op_as<X: IntoExpr, T, V: Operand<Expr<X::Scope, T, X::Null>, T>>(
    left: X,
    op: &'static str,
    right: V,
) -> Cond<V::Out> {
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
    /// `self <@ shape`: this point lies in a `box`, circle or polygon (the mirror of
    /// [`contains_point`](Self::contains_point)); a point column searched by viewport.
    fn lies_in<G, V>(self, shape: V) -> Cond<V::Out>
    where
        G: Geometric,
        V: Operand<Expr<Self::Scope, G, Self::Null>, G>,
    {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("<@"), shape.operand_node().0),
        )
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
    fn within<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        network: V,
    ) -> Cond<V::Out> {
        op_as(self, "<<=", network)
    }
    /// `self >>= other`: this network holds the address or network (or is it).
    fn holds<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        other: V,
    ) -> Cond<V::Out> {
        op_as(self, ">>=", other)
    }
    /// `self && other`: either holds the other.
    fn overlaps<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        other: V,
    ) -> Cond<V::Out> {
        op_as(self, "&&", other)
    }
}
impl<X: IntoExpr> NetOps for X where X::Type: NetType {}

/// Functions and arithmetic of an `inet` or `cidr` expression. PostgreSQL only.
pub trait NetFuncs: IntoExpr
where
    Self::Type: NetType,
{
    /// `self << network`: strictly inside the network (not equal to it).
    fn strictly_within<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        network: V,
    ) -> Cond<V::Out> {
        op_as(self, "<<", network)
    }
    /// `self >> other`: strictly holds the address or network (not equal to it).
    fn strictly_holds<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        other: V,
    ) -> Cond<V::Out> {
        op_as(self, ">>", other)
    }
    /// `family(self)`: 4 or 6.
    fn family(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("family"), vec![self.into_node()]))
    }
    /// `masklen(self)`: the prefix length.
    fn masklen(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("masklen"), vec![self.into_node()]))
    }
    /// `host(self)`: the address as text, without the prefix length.
    fn host_text(self) -> Expr<Self::Scope, String, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("host"), vec![self.into_node()]))
    }
    /// `abbrev(self)`: the short text form.
    fn abbrev(self) -> Expr<Self::Scope, String, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("abbrev"), vec![self.into_node()]))
    }
    /// `network(self)`: the network this address lies in, as a `cidr`.
    fn network(self) -> Expr<Self::Scope, Cidr, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("network"), vec![self.into_node()]))
    }
    /// `netmask(self)`.
    fn netmask(self) -> Expr<Self::Scope, Inet, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("netmask"), vec![self.into_node()]))
    }
    /// `hostmask(self)`.
    fn hostmask(self) -> Expr<Self::Scope, Inet, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("hostmask"), vec![self.into_node()]))
    }
    /// `broadcast(self)`: the broadcast address of the network.
    fn broadcast(self) -> Expr<Self::Scope, Inet, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("broadcast"), vec![self.into_node()]))
    }
    /// `set_masklen(self, bits)`: the same address under a new prefix length.
    fn set_masklen<V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>>(
        self,
        bits: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("set_masklen"),
            vec![self.into_node(), bits.operand_node().0],
        ))
    }
    /// `self & mask`: bitwise AND of two addresses.
    fn bit_and<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        mask: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("&"), mask.operand_node().0),
        )
    }
    /// `self | mask`: bitwise OR of two addresses.
    fn bit_or<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        mask: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("|"), mask.operand_node().0),
        )
    }
    /// `self + n`: the address `n` steps up.
    fn plus<V: Operand<Expr<Self::Scope, i64, Self::Null>, i64>>(
        self,
        n: V,
    ) -> Expr<V::Out, Inet, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("+"), n.operand_node().0))
    }
    /// `self - n`: the address `n` steps down.
    fn minus<V: Operand<Expr<Self::Scope, i64, Self::Null>, i64>>(
        self,
        n: V,
    ) -> Expr<V::Out, Inet, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("-"), n.operand_node().0))
    }
    /// `self - other`: how many addresses apart the two are.
    fn diff<T: NetType, V: Operand<Expr<Self::Scope, T, Self::Null>, T>>(
        self,
        other: V,
    ) -> Expr<V::Out, i64, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("-"), other.operand_node().0),
        )
    }
}
impl<X: IntoExpr> NetFuncs for X where X::Type: NetType {}

#[doc(hidden)]
pub trait IntervalType: SqlType {}
impl IntervalType for PgInterval {}

/// Arithmetic and functions of an `interval` expression. PostgreSQL only.
pub trait IntervalOps: IntoExpr
where
    Self::Type: IntervalType,
{
    /// `self + other`.
    fn plus<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("+"), other.operand_node().0),
        )
    }
    /// `self - other`.
    fn minus<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("-"), other.operand_node().0),
        )
    }
    /// `self * factor`: each part scaled.
    fn times<V: Operand<Expr<Self::Scope, f64, Self::Null>, f64>>(
        self,
        factor: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("*"), factor.operand_node().0),
        )
    }
    /// `self / divisor`.
    fn divided_by<V: Operand<Expr<Self::Scope, f64, Self::Null>, f64>>(
        self,
        divisor: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("/"), divisor.operand_node().0),
        )
    }
    /// `- self`.
    fn negate(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("-"), vec![self.into_node()]))
    }
    /// `justify_hours(self)`: 24 hours become a day.
    fn justify_hours(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("justify_hours"),
            vec![self.into_node()],
        ))
    }
    /// `justify_days(self)`: 30 days become a month.
    fn justify_days(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("justify_days"), vec![self.into_node()]))
    }
    /// `justify_interval(self)`: both of the above, with signs aligned.
    fn justify(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("justify_interval"),
            vec![self.into_node()],
        ))
    }
    /// `EXTRACT(EPOCH FROM self)`: the length in seconds (a month counts as 30 days).
    fn epoch_seconds(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("date_part"),
            vec![Node::Bind(Bind::Text("epoch".to_owned())), self.into_node()],
        ))
    }
}
impl<X: IntoExpr> IntervalOps for X where X::Type: IntervalType {}

/// `timestamp ± interval`. PostgreSQL only.
pub trait TimestampShift: IntoExpr<Type = crate::types::Timestamp> {
    /// `self + interval`.
    fn shifted_by<V: Operand<Expr<Self::Scope, PgInterval, Self::Null>, PgInterval>>(
        self,
        by: V,
    ) -> Expr<V::Out, crate::types::Timestamp, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("+"), by.operand_node().0))
    }
    /// `self - interval`.
    fn shifted_back_by<V: Operand<Expr<Self::Scope, PgInterval, Self::Null>, PgInterval>>(
        self,
        by: V,
    ) -> Expr<V::Out, crate::types::Timestamp, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("-"), by.operand_node().0))
    }
}
impl<X: IntoExpr<Type = crate::types::Timestamp>> TimestampShift for X {}

#[doc(hidden)]
pub trait MacType: SqlType {}
impl MacType for MacAddr {}

/// Functions of a `macaddr` expression. PostgreSQL only.
pub trait MacOps: IntoExpr
where
    Self::Type: MacType,
{
    /// `trunc(self)`: the last three bytes set to zero (the manufacturer prefix).
    fn trunc(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("trunc"), vec![self.into_node()]))
    }
    /// `self & mask`.
    fn bit_and<V: Operand<Self, Self::Type>>(
        self,
        mask: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("&"), mask.operand_node().0),
        )
    }
    /// `self | mask`.
    fn bit_or<V: Operand<Self, Self::Type>>(self, mask: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("|"), mask.operand_node().0),
        )
    }
    /// `~ self`: every bit flipped.
    fn bit_not(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("~"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> MacOps for X where X::Type: MacType {}

/// `SUM(money)` is `money`.
impl crate::expr::Summable for Money {
    type Sum = Money;
    const CAST: Option<crate::types::LogicalType> = None;
}

#[doc(hidden)]
pub trait LtreeType: SqlType {}
impl LtreeType for Ltree {}

/// Operators of an `ltree` column. PostgreSQL only, with the `ltree` extension enabled.
pub trait LtreeOps: IntoExpr
where
    Self::Type: LtreeType,
{
    /// `self @> other`: this path is an ancestor of `other` (or equal to it).
    fn ancestor_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
    /// `self <@ other`: this path is a descendant of `other` (or equal to it).
    fn descendant_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<@", other)
    }
}
impl<X: IntoExpr> LtreeOps for X where X::Type: LtreeType {}

// ----- full-text search ------------------------------------------------------------------

#[doc(hidden)]
pub trait TsvectorType: SqlType {}
impl TsvectorType for Tsvector {}

#[doc(hidden)]
pub trait TsqueryType: SqlType {}
impl TsqueryType for Tsquery {}

fn regconfig(config: &str) -> Node {
    Node::Bind(Bind::Pg(
        PgKind::Regconfig,
        crate::types::Held::by_text(config.to_owned(), ()),
    ))
}

/// `to_tsvector(config, text)`: the document of a text value under a text search configuration
/// (`"english"`), words stemmed and stop words dropped. PostgreSQL only.
pub fn to_tsvector<X>(config: &str, text: X) -> Expr<X::Scope, Tsvector, X::Null>
where
    X: IntoExpr<Type = String>,
{
    Expr::from_node(Node::Func(
        Func::Pg("to_tsvector"),
        vec![regconfig(config), text.into_node()],
    ))
}

macro_rules! tsquery_builders {
    ($($(#[$doc:meta])* $name:ident => $sql:literal;)+) => {$(
        $(#[$doc])*
        #[must_use]
        pub fn $name(config: &str, text: &str) -> Expr<(), Tsquery, crate::types::NotNull> {
            Expr::from_node(Node::Func(
                Func::Pg($sql),
                vec![regconfig(config), Node::Bind(Bind::Text(text.to_owned()))],
            ))
        }
    )+};
}

tsquery_builders! {
    /// `to_tsquery(config, text)`: a query from words joined by `&`, `|`, `!` and `<->`
    /// (`"cat & dog"`); malformed query text is a database error. PostgreSQL only.
    to_tsquery => "to_tsquery";
    /// `plainto_tsquery(config, text)`: every word of the text, `&`-joined; punctuation is ignored.
    plainto_tsquery => "plainto_tsquery";
    /// `phraseto_tsquery(config, text)`: the words in order, `<->`-joined.
    phraseto_tsquery => "phraseto_tsquery";
    /// `websearch_to_tsquery(config, text)`: search-box syntax (`"quoted phrase"`, `or`, `-not`);
    /// never fails on user input.
    websearch_to_tsquery => "websearch_to_tsquery";
}

/// A weight label of a lexeme, for [`TsvectorOps::set_weight`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TsWeight {
    /// The highest weight.
    A,
    /// The second weight.
    B,
    /// The third weight.
    C,
    /// The default weight.
    D,
}

impl TsWeight {
    const fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}

/// Operators and functions of a `tsvector` column. PostgreSQL only.
pub trait TsvectorOps: IntoExpr
where
    Self::Type: TsvectorType,
{
    /// `self @@ query`: the document matches the query.
    fn matches<V>(self, query: V) -> Cond<V::Out>
    where
        V: Operand<Expr<Self::Scope, Tsquery, Self::Null>, Tsquery>,
    {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("@@"), query.operand_node().0),
        )
    }
    /// `ts_rank(self, query)`: how well the document matches, for `order_by_desc`.
    fn rank<V>(self, query: V) -> Expr<V::Out, f32, Self::Null>
    where
        V: Operand<Expr<Self::Scope, Tsquery, Self::Null>, Tsquery>,
    {
        Expr::from_node(Node::Func(
            Func::Pg("ts_rank"),
            vec![self.into_node(), query.operand_node().0],
        ))
    }
    /// `setweight(self, label)`: every lexeme gets the weight.
    fn set_weight(self, weight: TsWeight) -> Expr<Self::Scope, Tsvector, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("setweight"),
            vec![
                self.into_node(),
                Node::Bind(Bind::Pg(
                    PgKind::Char1,
                    crate::types::Held::by_text(weight.letter().to_owned(), ()),
                )),
            ],
        ))
    }
    /// `self || other`: the two documents joined (positions of the second shift).
    fn concat<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("||"), other.operand_node().0),
        )
    }
    /// `strip(self)`: the lexemes without positions or weights.
    fn strip(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("strip"), vec![self.into_node()]))
    }
    /// `length(self)`: the number of lexemes.
    fn lexeme_count(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("length"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> TsvectorOps for X where X::Type: TsvectorType {}

/// Operators of a `tsquery` expression. PostgreSQL only.
pub trait TsqueryOps: IntoExpr
where
    Self::Type: TsqueryType,
{
    /// `self && other`: both queries must match.
    fn and<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("&&"), other.operand_node().0),
        )
    }
    /// `self || other`: either query may match.
    fn or<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("||"), other.operand_node().0),
        )
    }
    /// `!! self`: the query must not match.
    fn negate(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("!!"), vec![self.into_node()]))
    }
    /// `self @> other`: every document `other` matches, this query matches too.
    fn contains<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
}
impl<X: IntoExpr> TsqueryOps for X where X::Type: TsqueryType {}
