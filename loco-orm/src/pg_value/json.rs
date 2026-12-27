//! The PostgreSQL value types in JSON and YAML: a text that a file or a request can hold, and what a model with such a
//! field needs to derive `Serialize` and `Deserialize`.

use std::borrow::Cow;

use serde::de::{value::StrDeserializer, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{
    BitString, Box2D, Cidr, Circle, Inet, Infinitable, LSeg, Line, Ltree, MacAddr, Path,
    PgInterval, PgLiteral, PgMultirange, PgNumeric, PgRange, Polygon, RangeBound,
};

/// `$t` as the text `$write` gives, which `$read` reads.
macro_rules! as_text {
    ($({$($bound:tt)*})? $t:ty, $what:literal, |$v:ident| $write:expr, |$s:ident| $read:expr) => {
        impl$(<$($bound)*>)? Serialize for $t {
            fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                let $v = self;
                to.collect_str(&$write)
            }
        }
        impl<'de $(, $($bound)*)?> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                let text = Cow::<'de, str>::deserialize(from)?;
                let $s: &str = &text;
                $read.ok_or_else(|| D::Error::custom(concat!("not ", $what)))
            }
        }
    };
}

as_text!(Line, "a PostgreSQL line", |v| v, |s| s.parse().ok());
as_text!(LSeg, "a PostgreSQL lseg", |v| v, |s| s.parse().ok());
as_text!(Box2D, "a PostgreSQL box", |v| v, |s| s.parse().ok());
as_text!(Path, "a PostgreSQL path", |v| v, |s| s.parse().ok());
as_text!(Polygon, "a PostgreSQL polygon", |v| v, |s| s.parse().ok());
as_text!(Circle, "a PostgreSQL circle", |v| v, |s| s.parse().ok());
as_text!(Inet, "an IP address", |v| v, |s| s.parse().ok());
as_text!(Cidr, "an IP network", |v| v, |s| s.parse().ok());
as_text!(MacAddr, "a MAC address", |v| v, |s| s.parse().ok());
as_text!(BitString, "a string of bits", |v| v, |s| Self::parse(s));
as_text!(Ltree, "an ltree path", |v| v, |s| Self::parse(s));
as_text!(PgInterval, "an ISO 8601 duration", |v| v.iso8601(), |s| {
    Self::parse_iso8601(s)
});
as_text!(
    PgNumeric,
    "a number",
    |v| match v {
        Self::Finite(number) => Cow::Owned(number.to_string()),
        Self::NaN => Cow::Borrowed("NaN"),
        Self::Infinity => Cow::Borrowed("Infinity"),
        Self::NegInfinity => Cow::Borrowed("-Infinity"),
    },
    |s| Self::literal(s)
);
as_text!({T: RangeBound} PgRange<T>, "a PostgreSQL range", |v| v, |s| Self::literal(s));
as_text!(
    {T: RangeBound} PgMultirange<T>,
    "a PostgreSQL multirange",
    |v| super::braced(&v.0, ',', |out, range| out.push_str(&range.to_string())),
    |s| Self::literal(s)
);

/// The value as `T` has it, or `infinity` and `-infinity`.
impl<T: Serialize> Serialize for Infinitable<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::NegInfinity => to.serialize_str("-infinity"),
            Self::Finite(value) => value.serialize(to),
            Self::Infinity => to.serialize_str("infinity"),
        }
    }
}

impl<'de, T: serde::de::DeserializeOwned> Deserialize<'de> for Infinitable<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = Cow::<'de, str>::deserialize(from)?;
        match &*text {
            "infinity" => Ok(Self::Infinity),
            "-infinity" => Ok(Self::NegInfinity),
            text => T::deserialize(StrDeserializer::new(text)).map(Self::Finite),
        }
    }
}
