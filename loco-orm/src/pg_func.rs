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
    [] Money; [] Oid; [] PgNumeric; [] PgInterval; [] IntervalText; [] Inet; [] Cidr; [] MacAddr; [] Hstore; [] Ltree; [] HstoreArray; [] IntervalArray; [] Citext; [] Tsvector; [] TsQuery;
    [] BitString; [] Xml; [] Vec<Xml>;
    [T: RangeBound] PgRange<T>;
    [R: CustomRangeType] CustomRange<R>;
    [T: RangeBound] PgMultirange<T>;
    [T: RangeBound] Vec<PgRange<T>>;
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
pub trait RangeType: SqlType {}
impl<T: RangeBound> RangeType for PgRange<T> {}

/// A range whose bound type is itself a column type: the element `contains_value` takes and
/// `lower_bound`/`upper_bound` return. A range with infinite bounds (`PgRange<Infinitable<_>>`) has
/// every other operator but not these, its bound being no column type.
#[doc(hidden)]
pub trait RangePoint: RangeType {
    /// The element type.
    type Item: SqlType;
}
impl<T: RangeBound + SqlType> RangePoint for PgRange<T> {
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
    #[allow(
        clippy::wrong_self_convention,
        reason = "consumes the expression like every operator here"
    )]
    fn is_empty(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(Func::Pg("isempty"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> RangeOps for X where X::Type: RangeType {}

/// The operators of a range column that name its element: `contains_value`, `lower_bound`,
/// `upper_bound`. PostgreSQL only.
pub trait RangePointOps: IntoExpr
where
    Self::Type: RangePoint,
{
    /// `self @> value`: the value lies in the range.
    #[allow(clippy::type_complexity)]
    fn contains_value<V>(self, value: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as RangePoint>::Item, Self::Null>,
            <Self::Type as RangePoint>::Item,
        >,
    {
        Cond::from_node(
            self.into_node()
                .binary(BinOp::Pg("@>"), value.operand_node().0),
        )
    }
    /// `lower(self)`: the lower bound, NULL when unbounded or empty.
    fn lower_bound(self) -> Expr<Self::Scope, <Self::Type as RangePoint>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("lower"), vec![self.into_node()]))
    }
    /// `upper(self)`: the upper bound, NULL when unbounded or empty.
    fn upper_bound(self) -> Expr<Self::Scope, <Self::Type as RangePoint>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("upper"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> RangePointOps for X where X::Type: RangePoint {}

/// A multirange type, its element and its member range.
#[doc(hidden)]
pub trait MultirangeType: SqlType {
    /// The element type.
    type Item: SqlType;
    /// The member range type.
    type Member: SqlType;
}
impl<T: RangeBound + SqlType> MultirangeType for PgMultirange<T>
where
    PgRange<T>: SqlType,
{
    type Item = T;
    type Member = PgRange<T>;
}

/// Operators of a multirange column (`int4multirange` and the others, D1611). PostgreSQL only.
///
/// A multirange is never described to sqlx: binds go out as text and a selected multirange
/// reads back as an array of ranges, so these work on the same terms as [`RangeOps`].
pub trait MultirangeOps: IntoExpr
where
    Self::Type: MultirangeType,
{
    /// `self @> other`: this multirange holds the whole of `other`.
    fn contains<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "@>", other)
    }
    /// `self @> range`: one range lies inside the multirange.
    #[allow(clippy::type_complexity)]
    fn contains_range<V>(self, range: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as MultirangeType>::Member, Self::Null>,
            <Self::Type as MultirangeType>::Member,
        >,
    {
        op_as(self, "@>", range)
    }
    /// `self @> value`: the value lies in one of the ranges.
    #[allow(clippy::type_complexity)]
    fn contains_value<V>(self, value: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as MultirangeType>::Item, Self::Null>,
            <Self::Type as MultirangeType>::Item,
        >,
    {
        op_as(self, "@>", value)
    }
    /// `self <@ other`: the whole of this multirange lies in `other`.
    fn contained_by<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<@", other)
    }
    /// `self && other`: the two share a point.
    fn overlaps<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "&&", other)
    }
    /// `self && range`: the multirange shares a point with one range.
    #[allow(clippy::type_complexity)]
    fn overlaps_range<V>(self, range: V) -> Cond<V::Out>
    where
        V: Operand<
            Expr<Self::Scope, <Self::Type as MultirangeType>::Member, Self::Null>,
            <Self::Type as MultirangeType>::Member,
        >,
    {
        op_as(self, "&&", range)
    }
    /// `self << other`: this multirange ends before `other` starts.
    fn strictly_left_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<<", other)
    }
    /// `self >> other`: this multirange starts after `other` ends.
    fn strictly_right_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, ">>", other)
    }
    /// `self -|- other`: the two touch without overlapping.
    fn adjacent_to<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "-|-", other)
    }
    /// `self + other`: every point of either.
    fn union<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("+"), other.operand_node().0),
        )
    }
    /// `self * other`: the points both share.
    fn intersection<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("*"), other.operand_node().0),
        )
    }
    /// `self - other`: this multirange without the points `other` covers.
    fn difference<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("-"), other.operand_node().0),
        )
    }
    /// `isempty(self)`: the multirange holds no point.
    #[allow(clippy::wrong_self_convention)]
    fn is_empty(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(Func::Pg("isempty"), vec![self.into_node()]))
    }
    /// `lower(self)`: the lowest bound, NULL when unbounded or empty.
    fn lower_bound(self) -> Expr<Self::Scope, <Self::Type as MultirangeType>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("lower"), vec![self.into_node()]))
    }
    /// `upper(self)`: the highest bound, NULL when unbounded or empty.
    fn upper_bound(self) -> Expr<Self::Scope, <Self::Type as MultirangeType>::Item, Nullable> {
        Expr::from_node(Node::Func(Func::Pg("upper"), vec![self.into_node()]))
    }
    /// `range_merge(self)`: the smallest single range holding every member.
    fn merged(self) -> Expr<Self::Scope, <Self::Type as MultirangeType>::Member, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("range_merge"), vec![self.into_node()]))
    }
    /// How many member ranges there are: `cardinality` of the unnested array (PostgreSQL has no
    /// `cardinality(multirange)`).
    fn range_count(self) -> Expr<Self::Scope, i32, Self::Null> {
        let members = Node::Func(Func::MultirangeRead, vec![self.into_node()]);
        Expr::from_node(Node::Func(Func::Pg("cardinality"), vec![members]))
    }
}
impl<X: IntoExpr> MultirangeOps for X where X::Type: MultirangeType {}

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
pub trait AreaShape: Geometric {}
impl AreaShape for Box2D {}
impl AreaShape for Path {}
impl AreaShape for Circle {}
#[doc(hidden)]
pub trait LengthShape: Geometric {}
impl LengthShape for LSeg {}
impl LengthShape for Path {}
#[doc(hidden)]
pub trait CenterShape: Geometric {}
impl CenterShape for Box2D {}
impl CenterShape for Circle {}
impl CenterShape for LSeg {}
impl CenterShape for Polygon {}
#[doc(hidden)]
pub trait VertexShape: Geometric {}
impl VertexShape for Path {}
impl VertexShape for Polygon {}

/// `area(self)`: boxes, paths (closed) and circles. PostgreSQL only.
pub trait AreaOps: IntoExpr
where
    Self::Type: AreaShape,
{
    /// The area.
    fn area(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("area"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> AreaOps for X where X::Type: AreaShape {}

/// `length(self)`: segments and paths. PostgreSQL only.
pub trait LengthOps: IntoExpr
where
    Self::Type: LengthShape,
{
    /// The length (a path's, closed or open, a segment's).
    fn shape_length(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("length"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> LengthOps for X where X::Type: LengthShape {}

/// Vertex counts and the path's open/closed state. PostgreSQL only.
pub trait VertexOps: IntoExpr
where
    Self::Type: VertexShape,
{
    /// `npoints(self)`: the number of vertices.
    fn npoints(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("npoints"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> VertexOps for X where X::Type: VertexShape {}

/// `isclosed` / `isopen` of a `path`. PostgreSQL only.
// `is_closed`/`is_open` read as predicates on the value, matching Rails' `closed?`/`open?`.
#[allow(clippy::wrong_self_convention)]
pub trait PathOps: IntoExpr<Type = Path> {
    /// Whether the path is closed.
    #[allow(clippy::wrong_self_convention)]
    fn is_closed(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(Func::Pg("isclosed"), vec![self.into_node()]))
    }
    /// Whether the path is open.
    #[allow(clippy::wrong_self_convention)]
    fn is_open(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(Func::Pg("isopen"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr<Type = Path>> PathOps for X {}

/// Centre and size of a `circle` / `box`. PostgreSQL only.
pub trait CenterOps: IntoExpr
where
    Self::Type: CenterShape,
{
    /// `@@ self`: the centre point (`center(self)`).
    fn center(self) -> Expr<Self::Scope, Point, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("@@"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> CenterOps for X where X::Type: CenterShape {}

/// `radius` / `diameter` of a `circle`. PostgreSQL only.
pub trait CircleOps: IntoExpr<Type = Circle> {
    /// `radius(self)`.
    fn radius(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("radius"), vec![self.into_node()]))
    }
    /// `diameter(self)`.
    fn diameter(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("diameter"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr<Type = Circle>> CircleOps for X {}

/// `width` / `height` of a `box`. PostgreSQL only.
pub trait BoxOps: IntoExpr<Type = Box2D> {
    /// `width(self)`.
    fn width(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("width"), vec![self.into_node()]))
    }
    /// `height(self)`.
    fn height(self) -> Expr<Self::Scope, f64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("height"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr<Type = Box2D>> BoxOps for X {}

/// Relations between two shapes of the same type, and moving a shape. PostgreSQL only.
pub trait ShapeRelations: IntoExpr
where
    Self::Type: Geometric,
{
    /// `self ?# other`: the shapes intersect.
    fn intersects<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "?#", other)
    }
    /// `self << other`: strictly left of.
    fn strictly_left_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "<<", other)
    }
    /// `self >> other`: strictly right of.
    fn strictly_right_of<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, ">>", other)
    }
    /// `self ~= other`: the same shape.
    fn same_as<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "~=", other)
    }
    /// `self + offset`: moved by a point.
    fn translated_by<V: Operand<Expr<Self::Scope, Point, Self::Null>, Point>>(
        self,
        offset: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("+"), offset.operand_node().0),
        )
    }
}
impl<X: IntoExpr> ShapeRelations for X where X::Type: Geometric {}

/// Relations of two `lseg` or `line` values. PostgreSQL only.
pub trait LineRelations: IntoExpr
where
    Self::Type: LineLike,
{
    /// `self ?|| other`: parallel.
    fn parallel<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "?||", other)
    }
    /// `self ?-| other`: perpendicular.
    fn perpendicular<V: Operand<Self, Self::Type>>(self, other: V) -> Cond<V::Out> {
        op(self, "?-|", other)
    }
}
impl<X: IntoExpr> LineRelations for X where X::Type: LineLike {}
#[doc(hidden)]
pub trait LineLike: Geometric {}
impl LineLike for LSeg {}
impl LineLike for Line {}

/// Queries into an `xml` expression. PostgreSQL only.
pub trait XmlOps: IntoExpr<Type = Xml> {
    /// `xpath_exists(path, self)`: the XPath expression selects at least one node.
    fn xpath_exists(self, path: &str) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(
            Func::Pg("xpath_exists"),
            vec![Node::Bind(Bind::Text(path.to_owned())), self.into_node()],
        ))
    }
    /// `xpath(path, self)`: the selected nodes, one `xml` value each.
    fn xpath(self, path: &str) -> Expr<Self::Scope, Vec<Xml>, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("xpath"),
            vec![Node::Bind(Bind::Text(path.to_owned())), self.into_node()],
        ))
    }
}
impl<X: IntoExpr<Type = Xml>> XmlOps for X {}

/// `xml_is_well_formed(self)` of a text expression. PostgreSQL only.
// `is_well_formed_xml` reads as a predicate on the value (`xml_is_well_formed`).
#[allow(clippy::wrong_self_convention)]
pub trait XmlText: IntoExpr<Type = String> {
    /// Whether the text parses as an XML document or fragment.
    #[allow(clippy::wrong_self_convention)]
    fn is_well_formed_xml(self) -> Cond<Self::Scope> {
        Cond::from_node(Node::Func(
            Func::Pg("xml_is_well_formed"),
            vec![self.into_node()],
        ))
    }
}
impl<X: IntoExpr<Type = String>> XmlText for X {}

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
pub trait MoneyType: SqlType {}
impl MoneyType for Money {}

/// Arithmetic and functions of a `money` expression. PostgreSQL only.
pub trait MoneyOps: IntoExpr
where
    Self::Type: MoneyType,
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
    /// `self * factor`, rounded to whole cents.
    fn times<V: Operand<Expr<Self::Scope, f64, Self::Null>, f64>>(
        self,
        factor: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("*"), factor.operand_node().0),
        )
    }
    /// `self / divisor`, rounded to whole cents.
    fn divided_by<V: Operand<Expr<Self::Scope, f64, Self::Null>, f64>>(
        self,
        divisor: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("/"), divisor.operand_node().0),
        )
    }
    /// `self / other`: how many times `other` fits, as a double.
    fn ratio<V: Operand<Self, Self::Type>>(self, other: V) -> Expr<V::Out, f64, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("/"), other.operand_node().0),
        )
    }
    /// `cash_words(self)`: the amount spelled out, `One hundred dollars and five cents`.
    fn cash_words(self) -> Expr<Self::Scope, String, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("cash_words"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr> MoneyOps for X where X::Type: MoneyType {}

#[doc(hidden)]
pub trait BitType: SqlType {}
impl BitType for BitString {}

/// Bit-string operators and functions of a `bit` / `bit varying` expression. PostgreSQL only.
/// `&`, `|` and `#` need operands of equal length, as PostgreSQL does.
pub trait BitOps: IntoExpr
where
    Self::Type: BitType,
{
    /// `self & other`.
    fn bit_and<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("&"), other.operand_node().0),
        )
    }
    /// `self | other`.
    fn bit_or<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("|"), other.operand_node().0),
        )
    }
    /// `self # other`: exclusive or.
    fn bit_xor<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("#"), other.operand_node().0),
        )
    }
    /// `~ self`: every bit flipped.
    fn bit_not(self) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("~"), vec![self.into_node()]))
    }
    /// `self << n`: shifted left, the length kept.
    fn shift_left<V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>>(
        self,
        n: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("<<"), n.operand_node().0))
    }
    /// `self >> n`: shifted right, the length kept.
    fn shift_right<V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>>(
        self,
        n: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg(">>"), n.operand_node().0))
    }
    /// `self || other`: concatenated.
    fn concat_bits<V: Operand<Self, Self::Type>>(
        self,
        other: V,
    ) -> Expr<V::Out, Self::Type, Self::Null> {
        Expr::from_node(
            self.into_node()
                .binary(BinOp::Pg("||"), other.operand_node().0),
        )
    }
    /// `bit_length(self)`: the number of bits.
    fn bit_length(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("bit_length"), vec![self.into_node()]))
    }
    /// `bit_count(self)`: the number of set bits (PostgreSQL 14 and later).
    fn bit_count(self) -> Expr<Self::Scope, i64, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("bit_count"), vec![self.into_node()]))
    }
    /// `get_bit(self, n)`: bit `n` (counted from the left, from 0) as 0 or 1.
    fn get_bit<V: Operand<Expr<Self::Scope, i32, Self::Null>, i32>>(
        self,
        n: V,
    ) -> Expr<V::Out, i32, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("get_bit"),
            vec![self.into_node(), n.operand_node().0],
        ))
    }
    /// `set_bit(self, n, value)`: a copy with bit `n` set to 0 or 1.
    fn set_bit<
        N: Operand<Expr<Self::Scope, i32, Self::Null>, i32>,
        B: Operand<Expr<Self::Scope, i32, Self::Null>, i32>,
    >(
        self,
        n: N,
        value: B,
    ) -> Expr<Self::Scope, Self::Type, Self::Null> {
        Expr::from_node(Node::Func(
            Func::Pg("set_bit"),
            vec![self.into_node(), n.operand_node().0, value.operand_node().0],
        ))
    }
}
impl<X: IntoExpr> BitOps for X where X::Type: BitType {}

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

/// `pg_try_advisory_lock(key)`: take the session-level advisory lock `key` without waiting;
/// the value is `false` when another session holds it (D1064). The pinned-`Connection`
/// helpers over raw SQL are D1153 (`raw::try_advisory_lock`); this is the typed expression form. Run it with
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

// ---- Full-text search (D679) ----
// to_tsvector, the *_tsquery builders, `@@`, ts_rank/ts_rank_cd, setweight, ts_headline.
// Rendered in `render/`; `Unsupported` on SQLite.

mod fulltext {
    #![allow(clippy::wildcard_imports)]
    use crate::ast::{BinOp, Func, Node};
    use crate::expr::{cast, Cond, Expr, IntoExpr};
    use crate::pg_value::{TsQuery, Tsvector};
    use crate::types::{Bind, NotNull};

    fn config_node(config: &str) -> Node {
        Node::Bind(Bind::Text(config.to_string()))
    }

    /// `to_tsvector(config, doc)`: the document as a `tsvector` under a text search configuration
    /// (`"english"`, `"simple"`, ..).
    pub fn to_tsvector<X>(config: &str, doc: X) -> Expr<X::Scope, Tsvector, X::Null>
    where
        X: IntoExpr<Type = String>,
    {
        Expr::from_node(Node::Func(
            Func::TsConfig("to_tsvector"),
            vec![config_node(config), doc.into_node()],
        ))
    }

    fn query(func: &'static str, config: &str, text: &str) -> Expr<(), TsQuery, NotNull> {
        Expr::from_node(Node::Func(
            Func::TsConfig(func),
            vec![
                config_node(config),
                Node::Bind(Bind::Text(text.to_string())),
            ],
        ))
    }

    /// `to_tsquery(config, text)`: `text` is tsquery syntax (`rust & (db | database)`).
    #[must_use]
    pub fn to_tsquery(config: &str, text: &str) -> Expr<(), TsQuery, NotNull> {
        query("to_tsquery", config, text)
    }

    /// `plainto_tsquery(config, text)`: every word of `text`, ANDed; no operators.
    #[must_use]
    pub fn plainto_tsquery(config: &str, text: &str) -> Expr<(), TsQuery, NotNull> {
        query("plainto_tsquery", config, text)
    }

    /// `phraseto_tsquery(config, text)`: the words of `text` as one phrase (`<->`).
    #[must_use]
    pub fn phraseto_tsquery(config: &str, text: &str) -> Expr<(), TsQuery, NotNull> {
        query("phraseto_tsquery", config, text)
    }

    /// `websearch_to_tsquery(config, text)`: search-box syntax: words ANDed, `"a phrase"`,
    /// `or`, and `-excluded`.
    #[must_use]
    pub fn websearch_to_tsquery(config: &str, text: &str) -> Expr<(), TsQuery, NotNull> {
        query("websearch_to_tsquery", config, text)
    }

    /// `ts_headline(config, doc, query, options)`: the document with the matches marked. `options`
    /// is PostgreSQL's option string (`"StartSel=<b>, StopSel=</b>"`), `""` for the defaults.
    pub fn ts_headline<X, Q>(
        config: &str,
        doc: X,
        query: Q,
        options: &str,
    ) -> Expr<(X::Scope, Q::Scope), String, X::Null>
    where
        X: IntoExpr<Type = String>,
        Q: IntoExpr<Type = TsQuery>,
    {
        Expr::from_node(Node::Func(
            Func::TsConfig("ts_headline"),
            vec![
                config_node(config),
                doc.into_node(),
                query.into_node(),
                Node::Bind(Bind::Text(options.to_string())),
            ],
        ))
    }

    /// A lexeme weight for [`TsvectorOps::set_weight`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Weight {
        /// The heaviest.
        A,
        /// `B`.
        B,
        /// `C`.
        C,
        /// The lightest, and the default of an unweighted vector.
        D,
    }

    impl Weight {
        const fn letter(self) -> char {
            match self {
                Self::A => 'A',
                Self::B => 'B',
                Self::C => 'C',
                Self::D => 'D',
            }
        }
    }

    /// Operators and functions of a `tsvector` expression. PostgreSQL only.
    pub trait TsvectorOps: IntoExpr<Type = Tsvector> {
        /// `self @@ query`: the document matches the query.
        fn matches<Q: IntoExpr<Type = TsQuery>>(self, query: Q) -> Cond<(Self::Scope, Q::Scope)> {
            Cond::from_node(self.into_node().binary(BinOp::Pg("@@"), query.into_node()))
        }
        /// `ts_rank(self, query)` as a double: how well the document matches, by term frequency.
        fn rank<Q: IntoExpr<Type = TsQuery>>(
            self,
            query: Q,
        ) -> Expr<(Self::Scope, Q::Scope), f64, Self::Null> {
            rank_expr("ts_rank", self.into_node(), query.into_node())
        }
        /// `ts_rank_cd(self, query)` as a double: the cover-density rank, which also weighs how
        /// close the matched terms are.
        fn rank_cd<Q: IntoExpr<Type = TsQuery>>(
            self,
            query: Q,
        ) -> Expr<(Self::Scope, Q::Scope), f64, Self::Null> {
            rank_expr("ts_rank_cd", self.into_node(), query.into_node())
        }
        /// `setweight(self, 'A')`: every lexeme labelled with the weight.
        fn set_weight(self, weight: Weight) -> Expr<Self::Scope, Tsvector, Self::Null> {
            Expr::from_node(Node::Func(
                Func::TsSetWeight(weight.letter()),
                vec![self.into_node()],
            ))
        }
        /// `self || other`: the two vectors joined (positions of `other` shift past `self`).
        fn concat_vector<V: IntoExpr<Type = Tsvector>>(
            self,
            other: V,
        ) -> Expr<(Self::Scope, V::Scope), Tsvector, Self::Null> {
            Expr::from_node(self.into_node().binary(BinOp::Pg("||"), other.into_node()))
        }
    }

    impl<X: IntoExpr<Type = Tsvector>> TsvectorOps for X {}

    fn rank_expr<S, N: crate::types::Nullability>(
        name: &'static str,
        vector: Node,
        query: Node,
    ) -> Expr<S, f64, N> {
        cast::<f64, _>(Expr::<S, f64, N>::from_node(Node::Func(
            Func::Pg(name),
            vec![vector, query],
        )))
    }
}
pub use fulltext::*;

/// Operators of a `tsquery` expression that combine queries. PostgreSQL only.
pub trait TsQueryOps: IntoExpr<Type = TsQuery> {
    /// `self && other`: both queries must match.
    fn and<V: IntoExpr<Type = TsQuery>>(
        self,
        other: V,
    ) -> Expr<(Self::Scope, V::Scope), TsQuery, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("&&"), other.into_node()))
    }
    /// `self || other`: either query may match.
    fn or<V: IntoExpr<Type = TsQuery>>(
        self,
        other: V,
    ) -> Expr<(Self::Scope, V::Scope), TsQuery, Self::Null> {
        Expr::from_node(self.into_node().binary(BinOp::Pg("||"), other.into_node()))
    }
    /// `!! self`: the query must not match.
    fn negate(self) -> Expr<Self::Scope, TsQuery, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("!!"), vec![self.into_node()]))
    }
    /// `self @> other`: every document `other` matches, this query matches too.
    fn contains<V: IntoExpr<Type = TsQuery>>(self, other: V) -> Cond<(Self::Scope, V::Scope)> {
        Cond::from_node(self.into_node().binary(BinOp::Pg("@>"), other.into_node()))
    }
}
impl<X: IntoExpr<Type = TsQuery>> TsQueryOps for X {}

/// More functions of a `tsvector` expression. PostgreSQL only.
pub trait TsvectorMore: IntoExpr<Type = Tsvector> {
    /// `strip(self)`: the lexemes without positions or weights.
    fn strip(self) -> Expr<Self::Scope, Tsvector, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("strip"), vec![self.into_node()]))
    }
    /// `length(self)`: the number of lexemes.
    fn lexeme_count(self) -> Expr<Self::Scope, i32, Self::Null> {
        Expr::from_node(Node::Func(Func::Pg("length"), vec![self.into_node()]))
    }
}
impl<X: IntoExpr<Type = Tsvector>> TsvectorMore for X {}

/// The select node for a column or expression of `logical`: a multirange is wrapped so it
/// reads as an array of ranges (D1611).
pub(crate) fn read_node(node: Node, logical: crate::types::LogicalType) -> Node {
    if matches!(logical, crate::types::LogicalType::Pg(k) if k.is_multirange()) {
        crate::ast::Node::Func(crate::ast::Func::MultirangeRead, vec![node])
    } else {
        node
    }
}

impl crate::exec::Connection {
    /// Try to take the session-level advisory lock `key` without waiting; `false` when another
    /// session holds it (Rails `get_advisory_lock`). PostgreSQL only: `Error::Unsupported`
    /// elsewhere. The lock belongs to this connection: [`Self::release_advisory_lock`] or closing
    /// it frees it. Runs [`try_advisory_lock`] through `select`.
    pub async fn advisory_lock(&self, key: i64) -> crate::error::Result<bool> {
        self.advisory_call(false, key).await
    }

    /// Take the session-level advisory lock `key`, waiting while another session holds it
    /// (`pg_advisory_lock`; [`Self::advisory_lock`] is the non-waiting `pg_try_advisory_lock`).
    /// The wait has no timeout of its own: put `tokio::time::timeout` around it, or take
    /// the lock in a transaction with a `lock_timeout`. PostgreSQL only: `Error::Unsupported`
    /// elsewhere.
    pub async fn advisory_lock_wait(&self, key: i64) -> crate::error::Result<()> {
        use crate::exec::Executor;
        if self.dialect() != crate::error::Dialect::Postgres {
            return Err(crate::error::Error::Unsupported {
                feature: "advisory_lock_wait",
                dialect: self.dialect(),
            });
        }
        crate::raw::execute(&format!("SELECT pg_advisory_lock({key})"))
            .run(self)
            .await?;
        Ok(())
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

// ----- columns_for_distinct --------------------------------------------------------------

/// The select list of a `SELECT DISTINCT` that is ordered (Rails PostgreSQL
/// `columns_for_distinct(columns, orders)`): PostgreSQL wants every `ORDER BY` expression in
/// the select list, so each is added as `<expression> AS alias_<n>`, without its `ASC` / `DESC`
/// and `NULLS FIRST` / `NULLS LAST`, ahead of `columns`. Blank orders are skipped.
#[must_use]
pub fn columns_for_distinct(columns: &str, orders: &[&str]) -> String {
    fn strip(order: &str) -> String {
        // `\s+(?:ASC|DESC)\b` then `\s+NULLS\s+(?:FIRST|LAST)\b`, case-insensitively.
        let words: Vec<&str> = order.split_whitespace().collect();
        let mut end = words.len();
        let is = |w: &str, names: &[&str]| names.iter().any(|n| w.eq_ignore_ascii_case(n));
        if end >= 3 && is(words[end - 2], &["nulls"]) && is(words[end - 1], &["first", "last"]) {
            end -= 2;
        }
        if end >= 2 && is(words[end - 1], &["asc", "desc"]) {
            end -= 1;
        }
        // Keep the text's own spacing: cut after the last kept word.
        let kept = &words[..end];
        let mut at = 0;
        let mut cut = 0;
        for word in kept {
            at += order[at..].find(word).map_or(0, |i| i) + word.len();
            cut = at;
        }
        order[..cut].trim_start().to_owned()
    }
    let mut parts: Vec<String> = orders
        .iter()
        .filter(|o| !o.trim().is_empty())
        .map(|o| strip(o))
        .filter(|o| !o.trim().is_empty())
        .enumerate()
        .map(|(i, column)| format!("{column} AS alias_{i}"))
        .collect();
    parts.push(columns.to_owned());
    parts.join(", ")
}

#[cfg(test)]
mod distinct_tests {
    use super::columns_for_distinct;

    #[test]
    fn orders_join_the_select_list() {
        assert_eq!(columns_for_distinct("posts.id", &[]), "posts.id");
        assert_eq!(
            columns_for_distinct(
                "posts.id",
                &["posts.created_at desc", "", "   ", "posts.position asc"]
            ),
            "posts.created_at AS alias_0, posts.position AS alias_1, posts.id"
        );
        assert_eq!(
            columns_for_distinct(
                "posts.title",
                &["posts.updater_id desc nulls first", "x nulls last"]
            ),
            "posts.updater_id AS alias_0, x AS alias_1, posts.title"
        );
    }
}
