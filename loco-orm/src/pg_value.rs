//! PostgreSQL value types (rank 1: the values only; the operators over them are in `pg_func`): ranges, `hstore`, geometric types, `money`, network
//! addresses and dates that may be `infinity`.
//!
//! A value goes out as its text form under a cast (`$1::int4range`), as arrays do, and comes
//! back in PostgreSQL's binary format, parsed here. The driver only hands over the raw bytes
//! (`Row::get_raw`), so no driver code is needed per type. Every type is PostgreSQL only: on
//! SQLite a statement that binds one is `Error::Unsupported`.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::{Bound, Range, RangeFrom, RangeFull, RangeInclusive, RangeTo};

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};

use crate::driver::Row;
use crate::error::{Error, Result};
use crate::exec::DefaultTimezone;
use crate::once_map::OnceMap;
use crate::types::{stored_text, Bind, Date, Decimal, Held, LogicalType, SqlType, Timestamp};

mod json;

/// The PostgreSQL type of a [`Bind::Pg`] value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[doc(hidden)]
pub enum PgKind {
    Int4Range,
    Int8Range,
    NumRange,
    DateRange,
    TsRange,
    TstzRange,
    Int4Multirange,
    Int8Multirange,
    NumMultirange,
    DateMultirange,
    TsMultirange,
    TstzMultirange,
    Hstore,
    HstoreArray,
    Ltree,
    IntervalArray,
    Citext,
    Tsvector,
    Tsquery,
    Bits,
    Point,
    Line,
    LSeg,
    Box,
    Path,
    Polygon,
    Circle,
    Money,
    Oid,
    /// A `numeric` that may be `NaN` or infinite ([`PgNumeric`]).
    Numeric,
    Interval,
    Inet,
    Cidr,
    MacAddr,
    Xml,
    /// A user-defined composite type, by name (`CREATE TYPE name AS (..)`).
    Composite(&'static str),
    /// The multirange type of a user-defined range type, by name (`CustomRangeType::MULTI_NAME`).
    CustomMultirange(&'static str),
    /// A user-defined range type, by name (`CustomRangeType::NAME`).
    CustomRange(&'static str),
    Date,
    Timestamp,
    Timestamptz,
    /// A `bit(n)` or `bit varying(n)` value. Both are sent as `varbit`, so a value whose
    /// length is not the column's `n` is refused by the server, as Rails' `StatementInvalid`.
    /// An array of the kind (`point[]`, `inet[]`); the geometric, network and interval kinds.
    Array(&'static Self),
}

impl PgKind {
    /// The cast a text bind of this kind is sent under.
    #[must_use]
    pub fn cast(self) -> &'static str {
        match self {
            Self::Int4Range => "int4range",
            Self::Int8Range => "int8range",
            Self::NumRange => "numrange",
            Self::DateRange => "daterange",
            Self::TsRange => "tsrange",
            Self::TstzRange => "tstzrange",
            Self::Int4Multirange => "int4multirange",
            Self::Int8Multirange => "int8multirange",
            Self::NumMultirange => "nummultirange",
            Self::DateMultirange => "datemultirange",
            Self::TsMultirange => "tsmultirange",
            Self::TstzMultirange => "tstzmultirange",
            Self::Hstore => "hstore",
            Self::HstoreArray => "hstore[]",
            Self::IntervalArray => "interval[]",
            Self::Citext => "citext",
            Self::Tsvector => "tsvector",
            Self::Tsquery => "tsquery",
            // A bit string binds as `varbit`; the column decides `bit(n)` or `bit varying(n)`.
            Self::Bits => "varbit",
            Self::Point => "point",
            Self::Line => "line",
            Self::LSeg => "lseg",
            Self::Box => "box",
            Self::Path => "path",
            Self::Polygon => "polygon",
            Self::Circle => "circle",
            // Sent as `CAST(CAST($n AS numeric) AS money)`: `money` parses text by `lc_monetary`.
            Self::Money => "money",
            Self::Ltree => "ltree",
            Self::Oid => "oid",
            Self::Numeric => "numeric",
            Self::Interval => "interval",
            Self::Inet => "inet",
            Self::Cidr => "cidr",
            Self::MacAddr => "macaddr",
            Self::Xml => "xml",
            Self::Composite(name) | Self::CustomMultirange(name) | Self::CustomRange(name) => {
                type_cast(name)
            }
            Self::Date => "date",
            Self::Timestamp => "timestamp",
            Self::Timestamptz => "timestamptz",
            Self::Array(inner) => match inner {
                Self::Point => "point[]",
                Self::Line => "line[]",
                Self::LSeg => "lseg[]",
                Self::Box => "box[]",
                Self::Path => "path[]",
                Self::Polygon => "polygon[]",
                Self::Circle => "circle[]",
                Self::Interval => "interval[]",
                Self::Inet => "inet[]",
                Self::Cidr => "cidr[]",
                Self::MacAddr => "macaddr[]",
                Self::Xml => "xml[]",
                Self::Int4Range => "int4range[]",
                Self::Int8Range => "int8range[]",
                Self::NumRange => "numrange[]",
                Self::DateRange => "daterange[]",
                Self::TsRange => "tsrange[]",
                Self::TstzRange => "tstzrange[]",
                Self::CustomRange(name) => array_of(name),
                _ => "text[]",
            },
        }
    }
}

/// [`type_name`] of a type named in a model, kept once per name.
#[allow(
    clippy::redundant_pub_crate,
    reason = "`pg` exports what is `pub` here"
)]
pub(crate) fn type_cast(name: &'static str) -> &'static str {
    interned(name, false)
}

/// The array type of [`type_cast`].
#[allow(
    clippy::redundant_pub_crate,
    reason = "`pg` exports what is `pub` here"
)]
pub(crate) fn array_of(name: &'static str) -> &'static str {
    interned(name, true)
}

fn interned(name: &'static str, array: bool) -> &'static str {
    static NAMES: OnceMap<(&str, bool), String> = OnceMap::new();
    NAMES.get_or_insert_with((name, array), || {
        let suffix = if array { "[]" } else { "" };
        format!("{}{suffix}", type_name(name))
    })
}

/// A PostgreSQL type as SQL, from its name as the database holds it: `order` is `"order"`,
/// `app.Mood` is `"app"."Mood"`. The parts PostgreSQL writes after a name stay outside the
/// quotes (`zip[]`, `geometry(Point,4326)`), a part already in quotes is not quoted again, and
/// the types SQL spells with keywords (`character varying(20)`) are written as they are.
#[allow(
    clippy::redundant_pub_crate,
    reason = "`pg` exports what is `pub` here"
)]
pub(crate) fn type_name(name: &str) -> String {
    let mut base = name.trim_end();
    while let Some((head, size)) = base.strip_suffix(']').and_then(|b| b.rsplit_once('[')) {
        if !size.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        base = head.trim_end();
    }
    let arrays = &name[base.len()..];
    if is_keyword_type(base) {
        return name.to_owned();
    }
    let modifier = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ',' | ' ');
    let (base, args) = match base.strip_suffix(')').and_then(|b| b.rsplit_once('(')) {
        Some((head, args))
            if !head.is_empty() && !args.is_empty() && args.chars().all(modifier) =>
        {
            (head.trim_end(), &base[head.len()..])
        }
        _ => (base, ""),
    };
    format!("{}{args}{arrays}", crate::render::ddl::quote_table(base))
}

/// Whether `ty` is a type SQL has its own syntax for, which quotes would turn into a name.
fn is_keyword_type(ty: &str) -> bool {
    let mut words = ty.to_ascii_lowercase();
    let mut sized = false;
    if let Some((head, rest)) = words.split_once('(') {
        let Some((size, tail)) = rest.split_once(')') else {
            return false;
        };
        let number = |n: &str| n.trim().trim_start_matches('-').parse::<u32>().is_ok();
        if size.split(',').count() > 2 || !size.split(',').all(number) {
            return false;
        }
        sized = true;
        words = format!("{head} {tail}");
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(fields) = words.strip_prefix("interval ") {
        return fields
            .split(" to ")
            .all(|f| ["year", "month", "day", "hour", "minute", "second"].contains(&f));
    }
    match words.as_str() {
        "bigint" | "int" | "integer" | "smallint" | "real" | "boolean" | "double precision" => {
            !sized
        }
        "bit"
        | "bit varying"
        | "dec"
        | "decimal"
        | "numeric"
        | "float"
        | "interval"
        | "char"
        | "character"
        | "varchar"
        | "nchar"
        | "char varying"
        | "character varying"
        | "nchar varying"
        | "national char"
        | "national character"
        | "national char varying"
        | "national character varying"
        | "time"
        | "time with time zone"
        | "time without time zone"
        | "timestamp"
        | "timestamp with time zone"
        | "timestamp without time zone" => true,
        _ => false,
    }
}

impl PgKind {
    /// The name `Error::Unsupported` reports for this kind on SQLite.
    #[must_use]
    pub const fn feature(self) -> &'static str {
        match self {
            Self::Int4Multirange
            | Self::Int8Multirange
            | Self::NumMultirange
            | Self::DateMultirange
            | Self::TsMultirange
            | Self::TstzMultirange
            | Self::CustomMultirange(_) => "multirange columns",
            Self::Hstore | Self::HstoreArray => "hstore columns",
            Self::Citext => "citext columns",
            Self::Tsvector => "tsvector columns",
            Self::Tsquery => "tsquery values",
            Self::Bits => "bit string columns",
            Self::Point
            | Self::Line
            | Self::LSeg
            | Self::Box
            | Self::Path
            | Self::Polygon
            | Self::Circle => "geometric columns",
            Self::Money => "money columns",
            Self::Ltree => "ltree columns",
            Self::Oid => "oid columns",
            Self::Numeric => "NaN numerics",
            Self::Interval | Self::IntervalArray => "interval columns",
            Self::Xml => "xml columns",
            Self::Composite(_) => "composite columns",
            Self::Int4Range
            | Self::Int8Range
            | Self::NumRange
            | Self::DateRange
            | Self::TsRange
            | Self::TstzRange
            | Self::CustomRange(_) => "range columns",
            Self::Inet | Self::Cidr | Self::MacAddr => "network address columns",
            Self::Date | Self::Timestamp | Self::Timestamptz => "infinite dates",
            Self::Array(inner) => inner.feature(),
        }
    }
}

fn bind(kind: PgKind, text: String, value: impl serde::Serialize + Send + Sync + 'static) -> Bind {
    Bind::Pg(kind, Held::by_text_with_json(text, value))
}

fn typed<T: PgLiteral + Clone + 'static>(bind: &Bind, want: PgKind) -> Option<T> {
    held(bind, want, T::literal)
}

/// The `T` behind a bind of the kind `want`; `literal` reads it from a column default's text.
fn held<T: Clone + 'static>(
    bind: &Bind,
    want: PgKind,
    literal: impl FnOnce(&str) -> Option<T>,
) -> Option<T> {
    let Bind::Pg(kind, held) = bind else {
        return None;
    };
    if *kind != want {
        return None;
    }
    held.get::<T>().cloned().or_else(|| {
        let LiteralText(text) = held.get()?;
        literal(text)
    })
}

/// The text of a column's literal default: only the reader knows which Rust type it is wanted as (an `interval` is a
/// [`PgInterval`] or an [`IntervalText`]).
struct LiteralText(String);

/// A value read from the text PostgreSQL prints for it.
trait PgLiteral: Sized {
    fn literal(text: &str) -> Option<Self>;
}

/// The bind of a column of this kind whose literal default is `text`; `None` when the text is no value of the kind.
/// A time without an offset is a wall time in `zone`.
#[allow(
    clippy::redundant_pub_crate,
    reason = "`pg` exports what is `pub` here"
)]
pub(crate) fn literal_bind(kind: PgKind, text: &str, zone: DefaultTimezone) -> Option<Bind> {
    /// The text a bind of the same value has, so that the two are equal.
    fn canonical<T: PgLiteral + SqlType>(text: &str) -> Option<String> {
        match T::literal(text)?.to_bind() {
            Bind::Pg(_, held) => Some(held.message().to_owned()),
            _ => None,
        }
    }
    let zoned = (kind == PgKind::Timestamptz)
        .then(|| stored_text::instant(text, zone))
        .flatten()
        .map(|t| tz_text(&t));
    let text = zoned.as_deref().unwrap_or(text);
    let shown = match kind {
        PgKind::Int4Range => canonical::<PgRange<i32>>(text)?,
        PgKind::Int8Range => canonical::<PgRange<i64>>(text)?,
        PgKind::NumRange => canonical::<PgRange<Infinitable<Decimal>>>(text)?,
        PgKind::DateRange => canonical::<PgRange<Infinitable<Date>>>(text)?,
        PgKind::TsRange => canonical::<PgRange<Infinitable<NaiveDateTime>>>(text)?,
        PgKind::TstzRange => canonical::<PgRange<Infinitable<Timestamp>>>(text)?,
        PgKind::Int4Multirange => canonical::<PgMultirange<i32>>(text)?,
        PgKind::Int8Multirange => canonical::<PgMultirange<i64>>(text)?,
        PgKind::NumMultirange => canonical::<PgMultirange<Infinitable<Decimal>>>(text)?,
        PgKind::DateMultirange => canonical::<PgMultirange<Infinitable<Date>>>(text)?,
        PgKind::TsMultirange => canonical::<PgMultirange<Infinitable<NaiveDateTime>>>(text)?,
        PgKind::TstzMultirange => canonical::<PgMultirange<Infinitable<Timestamp>>>(text)?,
        PgKind::Hstore => canonical::<Hstore>(text)?,
        PgKind::HstoreArray => canonical::<HstoreArray>(text)?,
        PgKind::Ltree => canonical::<Ltree>(text)?,
        PgKind::IntervalArray => canonical::<IntervalArray>(text)?,
        PgKind::Citext => canonical::<Citext>(text)?,
        PgKind::Tsvector => canonical::<Tsvector>(text)?,
        PgKind::Tsquery => canonical::<TsQuery>(text)?,
        PgKind::Bits => canonical::<BitString>(text)?,
        PgKind::Point => canonical::<Point>(text)?,
        PgKind::Line => canonical::<Line>(text)?,
        PgKind::LSeg => canonical::<LSeg>(text)?,
        PgKind::Box => canonical::<Box2D>(text)?,
        PgKind::Path => canonical::<Path>(text)?,
        PgKind::Polygon => canonical::<Polygon>(text)?,
        PgKind::Circle => canonical::<Circle>(text)?,
        PgKind::Money => canonical::<Money>(text)?,
        PgKind::Oid => canonical::<Oid>(text)?,
        PgKind::Numeric => canonical::<PgNumeric>(text)?,
        PgKind::Interval => canonical::<PgInterval>(text)?,
        PgKind::Inet => canonical::<Inet>(text)?,
        PgKind::Cidr => canonical::<Cidr>(text)?,
        PgKind::MacAddr => canonical::<MacAddr>(text)?,
        PgKind::Xml => canonical::<Xml>(text)?,
        PgKind::Date => canonical::<Infinitable<Date>>(text)?,
        PgKind::Timestamp => canonical::<Infinitable<NaiveDateTime>>(text)?,
        PgKind::Timestamptz => canonical::<Infinitable<Timestamp>>(text)?,
        PgKind::Array(inner) => match inner {
            PgKind::Point => canonical::<Vec<Point>>(text)?,
            PgKind::Line => canonical::<Vec<Line>>(text)?,
            PgKind::LSeg => canonical::<Vec<LSeg>>(text)?,
            PgKind::Box => canonical::<Vec<Box2D>>(text)?,
            PgKind::Path => canonical::<Vec<Path>>(text)?,
            PgKind::Polygon => canonical::<Vec<Polygon>>(text)?,
            PgKind::Circle => canonical::<Vec<Circle>>(text)?,
            PgKind::Interval => canonical::<Vec<PgInterval>>(text)?,
            PgKind::Inet => canonical::<Vec<Inet>>(text)?,
            PgKind::Cidr => canonical::<Vec<Cidr>>(text)?,
            PgKind::MacAddr => canonical::<Vec<MacAddr>>(text)?,
            PgKind::Xml => canonical::<Vec<Xml>>(text)?,
            PgKind::Int4Range => canonical::<Vec<PgRange<i32>>>(text)?,
            PgKind::Int8Range => canonical::<Vec<PgRange<i64>>>(text)?,
            PgKind::NumRange => canonical::<Vec<PgRange<Infinitable<Decimal>>>>(text)?,
            PgKind::DateRange => canonical::<Vec<PgRange<Infinitable<Date>>>>(text)?,
            PgKind::TsRange => canonical::<Vec<PgRange<Infinitable<NaiveDateTime>>>>(text)?,
            PgKind::TstzRange => canonical::<Vec<PgRange<Infinitable<Timestamp>>>>(text)?,
            _ => text.to_owned(),
        },
        // The application's own types.
        PgKind::Composite(_) | PgKind::CustomRange(_) | PgKind::CustomMultirange(_) => {
            text.to_owned()
        }
    };
    let literal = LiteralText(text.to_owned());
    Some(Bind::Pg(kind, Held::by_text(shown, literal)))
}

/// The elements of an array's text, none of them `NULL`.
fn literal_vec<T: PgLiteral>(text: &str, delimiter: char) -> Option<Vec<T>> {
    stored_text::list(text, delimiter)?
        .into_iter()
        .map(|item| T::literal(&item?))
        .collect()
}

/// The elements of an array's text, each possibly `NULL`.
fn literal_options<T: PgLiteral>(text: &str) -> Option<Vec<Option<T>>> {
    stored_text::list(text, ',')?
        .into_iter()
        .map(|item| match item {
            Some(text) => T::literal(&text).map(Some),
            None => Some(None),
        })
        .collect()
}

fn raw(row: &Row, index: usize) -> Result<Option<Vec<u8>>> {
    row.get_raw(index)
}

fn bad(index: usize, what: &str) -> Error {
    Error::decode(index, format!("malformed binary {what}"))
}

/// A cursor over a binary value.
struct Cur<'a> {
    bytes: &'a [u8],
    at: usize,
    index: usize,
    what: &'static str,
}

impl<'a> Cur<'a> {
    const fn new(bytes: &'a [u8], index: usize, what: &'static str) -> Self {
        Self {
            bytes,
            at: 0,
            index,
            what,
        }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at + n;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| bad(self.index, self.what))?;
        self.at = end;
        Ok(slice)
    }
    /// The next `N` bytes, for a big-endian `from_be_bytes`.
    #[inline]
    fn be<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> Result<i16> {
        self.be().map(i16::from_be_bytes)
    }
    fn u16(&mut self) -> Result<u16> {
        self.be().map(u16::from_be_bytes)
    }
    fn i32(&mut self) -> Result<i32> {
        self.be().map(i32::from_be_bytes)
    }
    fn i64(&mut self) -> Result<i64> {
        self.be().map(i64::from_be_bytes)
    }
    fn f64(&mut self) -> Result<f64> {
        self.be().map(f64::from_be_bytes)
    }
    /// An `interval`: microseconds, days, months.
    fn interval(&mut self) -> Result<PgInterval> {
        let micros = self.i64()?;
        let days = self.i32()?;
        let months = self.i32()?;
        Ok(PgInterval {
            months,
            days,
            micros,
        })
    }
    fn done(&self) -> Result<()> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(bad(self.index, self.what))
        }
    }
}

/// A value read from one binary value (a column, or an array element).
trait PgElem: Sized {
    fn read(bytes: &[u8], index: usize) -> Result<Self>;
}

macro_rules! pg_type {
    ($t:ty, $kind:expr, $what:literal, |$text:ident| $fmt:expr, |$cur:ident| $parse:expr, |$lit:ident| $literal:expr) => {
        impl PgLiteral for $t {
            fn literal($lit: &str) -> Option<Self> {
                $literal
            }
        }
        impl PgElem for $t {
            #[allow(
                clippy::redundant_closure_for_method_calls,
                reason = "`$parse` is caller-written; no method path fits every type"
            )]
            fn read(bytes: &[u8], index: usize) -> Result<Self> {
                let mut $cur = Cur::new(bytes, index, $what);
                let value: Self = $parse?;
                $cur.done()?;
                Ok(value)
            }
        }
        impl SqlType for $t {
            const LOGICAL: LogicalType = LogicalType::Pg($kind);
            fn to_bind(&self) -> Bind {
                let $text = self;
                bind($kind, $fmt, self.clone())
            }
            fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
                raw(row, index)?
                    .map(|b| <$t as PgElem>::read(&b, index))
                    .transpose()
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                typed(bind, $kind)
            }
        }
    };
}

/// Read a one-dimensional binary array of non-null elements.
fn read_array<T: PgElem>(bytes: &[u8], index: usize) -> Result<Vec<T>> {
    let mut cur = Cur::new(bytes, index, "array");
    let ndim = cur.i32()?;
    let _has_null = cur.i32()?;
    let _oid = cur.i32()?;
    if ndim == 0 {
        cur.done()?;
        return Ok(Vec::new());
    }
    if ndim != 1 {
        return Err(bad(index, "array of more than one dimension"));
    }
    let len = cur.i32()?;
    let _lower = cur.i32()?;
    // Four bytes hold the length of an element, so no more of them can follow.
    let mut out = Vec::with_capacity(usize::try_from(len).unwrap_or(0).min(bytes.len() / 4));
    for _ in 0..len {
        let n = cur.i32()?;
        let n = usize::try_from(n).map_err(|_| bad(index, "array with a null element"))?;
        out.push(T::read(cur.take(n)?, index)?);
    }
    cur.done()?;
    Ok(out)
}

/// `{"a","b"}`: an array literal of the elements' text, quoted.
fn array_text(items: impl IntoIterator<Item = String>, delimiter: char) -> String {
    braced(items, delimiter, |out, item| quoted(out, &item))
}

/// `{a,b}`: each item written by `each`, separated by `delimiter`.
fn braced<I: IntoIterator>(
    items: I,
    delimiter: char,
    mut each: impl FnMut(&mut String, I::Item),
) -> String {
    let mut out = String::from("{");
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            out.push(delimiter);
        }
        each(&mut out, item);
    }
    out.push('}');
    out
}

/// `Vec<T>` of a value type is an array column (`point[]`, `inet[]`).
macro_rules! pg_array {
    ($($t:ty, $kind:expr;)+) => {$(
        impl PgLiteral for Vec<$t> {
            fn literal(text: &str) -> Option<Self> {
                literal_vec(text, if matches!($kind, PgKind::Box) { ';' } else { ',' })
            }
        }
        impl SqlType for Vec<$t> {
            const LOGICAL: LogicalType = LogicalType::Pg(PgKind::Array(&$kind));
            fn to_bind(&self) -> Bind {
                // `box[]` separates its elements with `;`, every other array type with `,`.
                let delimiter = if matches!($kind, PgKind::Box) { ';' } else { ',' };
                let text = braced(self, delimiter, |out, v| match v.to_bind() {
                    Bind::Pg(_, held) => quoted(out, held.message()),
                    _ => quoted(out, ""),
                });
                bind(PgKind::Array(&$kind), text, self.clone())
            }
            fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
                raw(row, index)?.map(|b| read_array::<$t>(&b, index)).transpose()
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                typed(bind, PgKind::Array(&$kind))
            }
        }
    )+};
}

// ----- geometric types -------------------------------------------------------------------

/// A `point`.
#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Point {
    /// The x coordinate.
    pub x: f64,
    /// The y coordinate.
    pub y: f64,
}

impl Point {
    /// A point.
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    fn read(cur: &mut Cur<'_>) -> Result<Self> {
        Ok(Self::new(cur.f64()?, cur.f64()?))
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({},{})", self.x, self.y)
    }
}

/// A `line`, the infinite line `a*x + b*y + c = 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The x coefficient.
    pub a: f64,
    /// The y coefficient.
    pub b: f64,
    /// The constant.
    pub c: f64,
}

/// An `lseg`, a line segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LSeg {
    /// One end.
    pub start: Point,
    /// The other end.
    pub end: Point,
}

/// A `box`, stored by PostgreSQL as its upper-right and lower-left corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2D {
    /// The upper-right corner.
    pub upper_right: Point,
    /// The lower-left corner.
    pub lower_left: Point,
}

/// A `path`, open or closed.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// Closed paths are written `((..))`, open ones `[(..)]`.
    pub closed: bool,
    /// The vertices.
    pub points: Vec<Point>,
}

/// A `polygon`.
#[derive(Clone, Debug, PartialEq)]
pub struct Polygon {
    /// The vertices.
    pub points: Vec<Point>,
}

/// A `circle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    /// The centre.
    pub center: Point,
    /// The radius.
    pub radius: f64,
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{},{},{}}}", self.a, self.b, self.c)
    }
}

impl fmt::Display for LSeg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{},{}]", self.start, self.end)
    }
}

impl fmt::Display for Box2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.upper_right, self.lower_left)
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.closed {
            write!(f, "({})", points(&self.points))
        } else {
            write!(f, "[{}]", points(&self.points))
        }
    }
}

impl fmt::Display for Polygon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({})", points(&self.points))
    }
}

impl fmt::Display for Circle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{},{}>", self.center, self.radius)
    }
}

fn points(list: &[Point]) -> String {
    list.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn read_points(cur: &mut Cur<'_>) -> Result<Vec<Point>> {
    let n = cur.i32()?;
    (0..n).map(|_| Point::read(cur)).collect()
}

pg_type!(
    Point,
    PgKind::Point,
    "point",
    |v| v.to_string(),
    |c| { Point::read(&mut c) },
    |s| s.parse().ok()
);
pg_type!(
    Line,
    PgKind::Line,
    "line",
    |v| v.to_string(),
    |c| Ok::<_, Error>(Line {
        a: c.f64()?,
        b: c.f64()?,
        c: c.f64()?
    }),
    |s| s.parse().ok()
);
pg_type!(
    LSeg,
    PgKind::LSeg,
    "lseg",
    |v| v.to_string(),
    |c| Ok::<_, Error>(LSeg {
        start: Point::read(&mut c)?,
        end: Point::read(&mut c)?
    }),
    |s| s.parse().ok()
);
pg_type!(
    Box2D,
    PgKind::Box,
    "box",
    |v| v.to_string(),
    |c| Ok::<_, Error>(Box2D {
        upper_right: Point::read(&mut c)?,
        lower_left: Point::read(&mut c)?
    }),
    |s| s.parse().ok()
);
pg_type!(
    Path,
    PgKind::Path,
    "path",
    |v| v.to_string(),
    |c| {
        let closed = c.u8()? != 0;
        Ok::<_, Error>(Path {
            closed,
            points: read_points(&mut c)?,
        })
    },
    |s| s.parse().ok()
);
pg_type!(
    Polygon,
    PgKind::Polygon,
    "polygon",
    |v| v.to_string(),
    |c| Ok::<_, Error>(Polygon {
        points: read_points(&mut c)?
    }),
    |s| s.parse().ok()
);
pg_type!(
    Circle,
    PgKind::Circle,
    "circle",
    |v| v.to_string(),
    |c| Ok::<_, Error>(Circle {
        center: Point::read(&mut c)?,
        radius: c.f64()?
    }),
    |s| s.parse().ok()
);

// ----- money -----------------------------------------------------------------------------

/// A `money` amount. PostgreSQL stores whole cents; the fractional digits are the database's
/// `lc_monetary` (two for the usual locales).
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Money(pub Decimal);

impl Money {
    /// Rails' `OID::Money#cast` over a string: `$`, `,` or `.` thousands separators, either decimal
    /// mark, a leading `-` or surrounding parentheses for a negative amount. In any other text it is the
    /// number the text starts with (`"12abc"` is 12), or zero, as in `String#to_d`. An amount past what a
    /// [`Decimal`] holds is its limit, which no `money` column takes. Linear in the input (no regular
    /// expression).
    #[must_use]
    pub fn cast(input: &str) -> Self {
        // Ruby's `$` matches before a final newline.
        let line = input.strip_suffix('\n').unwrap_or(input);
        let text = match line.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            Some(inner) if !inner.is_empty() => format!("-{inner}"),
            _ => line.to_owned(),
        };
        let rest = text.strip_prefix('-').unwrap_or(&text);
        // `\D*[\d<group>]+<mark>\d{2}` with the group and mark characters swapped between forms.
        let shaped = |group: char, mark: char| -> bool {
            let b = rest.as_bytes();
            let n = b.len();
            if n < 3
                || b[n - 3] != mark as u8
                || !b[n - 2].is_ascii_digit()
                || !b[n - 1].is_ascii_digit()
            {
                return false;
            }
            let head = &rest[..n - 3];
            let body = head.trim_start_matches(|c: char| !c.is_ascii_digit() && c != group);
            !body.is_empty() && body.chars().all(|c| c.is_ascii_digit() || c == group)
        };
        let kept = |mark: char| -> String {
            text.chars()
                .filter(|c| c.is_ascii_digit() || matches!(c, '-') || *c == mark)
                .collect()
        };
        Self(crate::validate::string_to_d(&if shaped(',', '.') {
            kept('.')
        } else if shaped('.', ',') {
            kept(',').replacen(',', ".", 1)
        } else {
            text.clone()
        }))
    }
}

pg_type!(
    Money,
    PgKind::Money,
    "money",
    |v| v.0.to_string(),
    |c| { Ok::<_, Error>(Money(Decimal::new(c.i64()?, 2))) },
    |s| Some(Self::cast(s))
);

/// An `oid`: PostgreSQL's unsigned 32-bit object identifier (Rails' `:oid`).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Oid(pub u32);

pg_type!(
    Oid,
    PgKind::Oid,
    "oid",
    |v| v.0.to_string(),
    |c| { c.be().map(|b| Oid(u32::from_be_bytes(b))) },
    |s| s.parse().ok().map(Self)
);

/// A `numeric` value that may be `NaN` or (PostgreSQL 14+) infinite, which a [`Decimal`] cannot hold
/// (Rails' `BigDecimal("NaN")`). `NaN` equals `NaN` here, as it does in PostgreSQL, so
/// `col.eq(PgNumeric::NaN)` finds the rows holding `NaN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PgNumeric {
    /// An ordinary `numeric` value, exactly as stored (Rails `BigDecimal`).
    Finite(Decimal),
    /// The special `NaN` value (Rails `BigDecimal("NaN")`); it equals itself, as in PostgreSQL.
    NaN,
    /// PostgreSQL 14+ `Infinity` (Rails `BigDecimal("Infinity")`).
    Infinity,
    /// PostgreSQL 14+ `-Infinity` (Rails `BigDecimal("-Infinity")`).
    NegInfinity,
}

impl PgNumeric {
    /// Rails `nan?`.
    #[must_use]
    pub const fn is_nan(&self) -> bool {
        matches!(self, Self::NaN)
    }

    /// The finite value, `None` for `NaN` and the infinities.
    #[must_use]
    pub const fn finite(&self) -> Option<Decimal> {
        match self {
            Self::Finite(d) => Some(*d),
            _ => None,
        }
    }
}

impl From<Decimal> for PgNumeric {
    fn from(d: Decimal) -> Self {
        Self::Finite(d)
    }
}

/// The binary form of a `numeric`: `ndigits`, `weight`, `sign`, `dscale`, then base-10000 digits.
#[allow(clippy::cast_sign_loss, reason = "bit pattern or known non-negative")]
fn read_numeric(c: &mut Cur<'_>) -> Result<PgNumeric> {
    let ndigits = c.i16()?;
    let weight = i32::from(c.i16()?);
    let sign = c.i16()? as u16;
    let dscale = usize::try_from(c.i16()?).unwrap_or(0);
    match sign {
        0xC000 => return Ok(PgNumeric::NaN),
        0xD000 => return Ok(PgNumeric::Infinity),
        0xF000 => return Ok(PgNumeric::NegInfinity),
        _ => {}
    }
    let mut digits = Vec::new();
    for _ in 0..ndigits {
        digits.push(c.i16()?);
    }
    let mut int_part = String::new();
    for i in 0..=weight {
        let d = usize::try_from(i)
            .ok()
            .and_then(|i| digits.get(i))
            .copied()
            .unwrap_or(0);
        if int_part.is_empty() {
            int_part.push_str(&d.to_string());
        } else {
            let _ = write!(int_part, "{d:04}");
        }
    }
    if int_part.is_empty() {
        int_part.push('0');
    }
    let mut frac = String::new();
    let mut i = weight + 1;
    while frac.len() < dscale {
        let d = usize::try_from(i)
            .ok()
            .and_then(|i| digits.get(i))
            .copied()
            .unwrap_or(0);
        let _ = write!(frac, "{d:04}");
        i += 1;
    }
    frac.truncate(dscale);
    let text = if frac.is_empty() {
        format!("{}{int_part}", if sign == 0x4000 { "-" } else { "" })
    } else {
        format!("{}{int_part}.{frac}", if sign == 0x4000 { "-" } else { "" })
    };
    text.parse::<Decimal>()
        .map(PgNumeric::Finite)
        .map_err(|_| bad(0, "numeric"))
}

pg_type!(
    PgNumeric,
    PgKind::Numeric,
    "numeric",
    |v| match v {
        PgNumeric::Finite(d) => d.to_string(),
        PgNumeric::NaN => "NaN".to_owned(),
        PgNumeric::Infinity => "Infinity".to_owned(),
        PgNumeric::NegInfinity => "-Infinity".to_owned(),
    },
    |c| read_numeric(&mut c),
    |s| match s {
        "NaN" => Some(Self::NaN),
        "Infinity" => Some(Self::Infinity),
        "-Infinity" => Some(Self::NegInfinity),
        s => s.parse().ok().map(Self::Finite),
    }
);

// ----- interval --------------------------------------------------------------------------

/// An `interval`, PostgreSQL's three-part duration: months, days and microseconds. The parts
/// are kept apart because a month or a day has no fixed length (daylight saving, 28-31 day
/// months); `PgInterval::days(1)` is not `hours(24)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct PgInterval {
    /// Whole months (a year is twelve).
    pub months: i32,
    /// Whole days.
    pub days: i32,
    /// Microseconds below a day.
    pub micros: i64,
}

impl PgInterval {
    /// An interval of the three parts.
    #[must_use]
    pub const fn new(months: i32, days: i32, micros: i64) -> Self {
        Self {
            months,
            days,
            micros,
        }
    }
    /// `n` months.
    #[must_use]
    pub const fn months(n: i32) -> Self {
        Self::new(n, 0, 0)
    }
    /// `n` years.
    #[must_use]
    pub const fn years(n: i32) -> Self {
        Self::new(n * 12, 0, 0)
    }
    /// `n` days.
    #[must_use]
    pub const fn days(n: i32) -> Self {
        Self::new(0, n, 0)
    }
    /// `n` hours.
    #[must_use]
    pub const fn hours(n: i64) -> Self {
        Self::new(0, 0, n * 3_600_000_000)
    }
    /// `n` minutes.
    #[must_use]
    pub const fn minutes(n: i64) -> Self {
        Self::new(0, 0, n * 60_000_000)
    }
    /// `n` seconds.
    #[must_use]
    pub const fn seconds(n: i64) -> Self {
        Self::new(0, 0, n * 1_000_000)
    }
    /// The interval a number of seconds is (Rails `Duration.build`, which an `interval` attribute assigned a
    /// number goes through): years of 31 556 952 seconds, then months of a twelfth of that, days, and the rest as time.
    /// `from_seconds(36_000.0)` is `PT10H`, `from_seconds(31_556_952.0)` is `P1Y`. `None` when it is not finite or
    /// has more years than an interval holds.
    #[must_use]
    pub fn from_seconds(seconds: f64) -> Option<Self> {
        use rust_decimal::prelude::ToPrimitive as _;
        const MONTH: i64 = 2_629_746;
        const DAY: i64 = 86_400;
        let whole = seconds.trunc().to_i64()?;
        let micros = ((seconds - seconds.trunc()) * 1e6).round().to_i64()?;
        let (months, rest) = (whole / MONTH, whole % MONTH);
        Some(Self {
            months: i32::try_from(months).ok()?,
            days: i32::try_from(rest / DAY).ok()?,
            micros: rest % DAY * 1_000_000 + micros,
        })
    }
    /// The sum of two intervals, part by part.
    #[must_use]
    pub const fn plus(self, other: Self) -> Self {
        Self::new(
            self.months + other.months,
            self.days + other.days,
            self.micros + other.micros,
        )
    }
    /// The ISO 8601 duration of this interval (`P1Y2M3DT4H5M6.234567S`); zero is `PT0S`.
    /// Months fold into years and months, days stay days, and the time part is split into
    /// hours, minutes and (fractional) seconds, as Rails' `ActiveSupport::Duration#iso8601`.
    #[must_use]
    pub fn iso8601(self) -> String {
        let (years, months) = (self.months / 12, self.months % 12);
        let mut out = String::from("P");
        for (n, unit) in [(years, 'Y'), (months, 'M'), (self.days, 'D')] {
            if n != 0 {
                let _ = write!(out, "{n}{unit}");
            }
        }
        if self.micros != 0 {
            let neg = self.micros < 0;
            let m = self.micros.unsigned_abs();
            let (h, rem) = (m / 3_600_000_000, m % 3_600_000_000);
            let (min, rem) = (rem / 60_000_000, rem % 60_000_000);
            let (sec, frac) = (rem / 1_000_000, rem % 1_000_000);
            let sign = if neg { "-" } else { "" };
            out.push('T');
            if h != 0 {
                let _ = write!(out, "{sign}{h}H");
            }
            if min != 0 {
                let _ = write!(out, "{sign}{min}M");
            }
            if sec != 0 || frac != 0 {
                let f = format!("{frac:06}");
                let f = f.trim_end_matches('0');
                if f.is_empty() {
                    let _ = write!(out, "{sign}{sec}S");
                } else {
                    let _ = write!(out, "{sign}{sec}.{f}S");
                }
            }
        }
        if out == "P" {
            out.push_str("T0S");
        }
        out
    }

    /// Parse an ISO 8601 duration (`P1Y2M3DT4H5M6.5S`); `None` for anything else (Rails casts
    /// a string that is not one to nil). Weeks count as seven days.
    #[must_use]
    pub fn parse_iso8601(text: &str) -> Option<Self> {
        let rest = text.strip_prefix('P')?;
        if rest.is_empty() {
            return None;
        }
        let (date, time) = match rest.split_once('T') {
            Some((d, t)) if !t.is_empty() => (d, t),
            Some(_) => return None,
            None => (rest, ""),
        };
        let (mut months, mut days, mut micros) = (0i32, 0i32, 0i64);
        for (number, unit) in iso8601_parts(date)? {
            let number: i32 = number.parse().ok()?;
            let (total, size) = match unit {
                'Y' => (&mut months, 12),
                'M' => (&mut months, 1),
                'W' => (&mut days, 7),
                'D' => (&mut days, 1),
                _ => return None,
            };
            *total = total.checked_add(number.checked_mul(size)?)?;
        }
        for (number, unit) in iso8601_parts(time)? {
            let unit = match unit {
                'H' => 3_600_000_000,
                'M' => 60_000_000,
                'S' => 1_000_000,
                _ => return None,
            };
            micros = micros.checked_add(scaled(number, unit)?)?;
        }
        Some(Self::new(months, days, micros))
    }

    /// The microsecond part as a `chrono::Duration`.
    #[must_use]
    pub const fn time(self) -> Duration {
        Duration::microseconds(self.micros)
    }
}

/// The parts of half an ISO 8601 duration (`1Y2M`), each a number and its unit.
fn iso8601_parts(text: &str) -> Option<Vec<(&str, char)>> {
    let mut rest = text;
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let at = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))?;
        let unit = rest[at..].chars().next()?;
        parts.push((&rest[..at], unit));
        rest = &rest[at + unit.len_utf8()..];
    }
    Some(parts)
}

/// `number * unit` for a decimal number, rounded half away from zero.
fn scaled(number: &str, unit: i128) -> Option<i64> {
    let (sign, digits) = number.strip_prefix('-').map_or((1, number), |n| (-1, n));
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    // What is past the 18th digit is no part of a microsecond.
    let fraction = fraction.get(..18).unwrap_or(fraction);
    let number = format!("{whole}{fraction}");
    if !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let divisor = 10_i128.pow(u32::try_from(fraction.len()).ok()?);
    let value = number.parse::<i128>().ok()?.checked_mul(unit)?;
    i64::try_from(sign * (value.checked_add(divisor / 2)? / divisor)).ok()
}

impl From<Duration> for PgInterval {
    /// A duration is time only: it lands in the microsecond part.
    fn from(d: Duration) -> Self {
        Self::new(0, 0, d.num_microseconds().unwrap_or(i64::MAX))
    }
}

pg_type!(
    PgInterval,
    PgKind::Interval,
    "interval",
    |v| format!(
        "{} months {} days {} microseconds",
        v.months, v.days, v.micros
    ),
    |c| c.interval(),
    |s| Self::parse_iso8601(s)
);

/// A string attribute over an `interval` column (Rails `attribute :legacy_term, :string`).
///
/// A write sends the text for PostgreSQL to parse (`"33 years"`, `"1 day 02:00"`, ISO 8601), and
/// a read gives the interval back as ISO 8601 (`"P33Y"`), as Rails does with `intervalstyle`
/// set to `iso_8601`. A string PostgreSQL cannot parse is a database error.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct IntervalText(pub String);

impl IntervalText {
    /// A text value.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

pg_type!(
    IntervalText,
    PgKind::Interval,
    "interval",
    |v| v.0.clone(),
    |c| c.interval().map(|i| IntervalText(i.iso8601())),
    |s| Some(Self::new(s))
);

/// An `interval[]` column: a one-dimensional array of intervals, each possibly `NULL`.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct IntervalArray(pub Vec<Option<PgInterval>>);

impl IntervalArray {
    /// An array of non-null intervals.
    #[must_use]
    pub fn of(items: impl IntoIterator<Item = PgInterval>) -> Self {
        Self(items.into_iter().map(Some).collect())
    }
}

fn interval_array_text(array: &IntervalArray) -> String {
    braced(&array.0, ',', |out, i| match i {
        Some(v) => {
            let _ = write!(
                out,
                "\"{} months {} days {} microseconds\"",
                v.months, v.days, v.micros
            );
        }
        None => out.push_str("NULL"),
    })
}

/// A one-dimensional binary array whose elements may be `NULL`, each read by `elem` (which must
/// consume the whole element).
#[allow(
    clippy::redundant_closure_for_method_calls,
    reason = "macro-generated reader; no method path can be named"
)]
fn read_nullable_array<T>(
    cur: &mut Cur<'_>,
    elem: impl Fn(&mut Cur<'_>) -> Result<T>,
) -> Result<Vec<Option<T>>> {
    let dims = cur.i32()?;
    let _has_null = cur.i32()?;
    let _element_oid = cur.i32()?;
    if dims == 0 {
        return Ok(Vec::new());
    }
    if dims != 1 {
        return Err(bad(cur.index, cur.what));
    }
    let count = usize::try_from(cur.i32()?).map_err(|_| bad(cur.index, cur.what))?;
    let _lower_bound = cur.i32()?;
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let len = cur.i32()?;
        items.push(match usize::try_from(len) {
            Ok(n) => {
                let mut inner = Cur::new(cur.take(n)?, cur.index, cur.what);
                let item = elem(&mut inner)?;
                inner.done()?;
                Some(item)
            }
            Err(_) => None,
        });
    }
    Ok(items)
}

pg_type!(
    IntervalArray,
    PgKind::IntervalArray,
    "interval array",
    |v| interval_array_text(v),
    |c| read_nullable_array(&mut c, |i| i.interval()).map(IntervalArray),
    |s| literal_options(s).map(Self)
);

// ----- network addresses -----------------------------------------------------------------

/// An `inet`: a host address with an optional netmask length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Inet {
    /// The address.
    pub addr: IpAddr,
    /// The netmask length; the whole address (32 or 128) for a host.
    pub prefix: u8,
}

/// A `cidr`: a network, whose host bits are zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cidr {
    /// The network address.
    pub addr: IpAddr,
    /// The netmask length.
    pub prefix: u8,
}

/// A `macaddr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MacAddr(pub [u8; 6]);

impl Inet {
    /// A host address (`/32` or `/128`).
    #[must_use]
    pub const fn host(addr: IpAddr) -> Self {
        let prefix = if addr.is_ipv4() { 32 } else { 128 };
        Self { addr, prefix }
    }
}

impl fmt::Display for Inet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}
impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}
impl fmt::Display for MacAddr {
    #[allow(
        clippy::many_single_char_names,
        reason = "follow the algorithm's names"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

fn read_net(cur: &mut Cur<'_>) -> Result<(IpAddr, u8)> {
    let family = cur.u8()?;
    let prefix = cur.u8()?;
    let _is_cidr = cur.u8()?;
    let len = cur.u8()?;
    let addr = match (family, len) {
        (2, 4) => {
            let b = cur.take(4)?;
            IpAddr::V4(Ipv4Addr::new(b[0], b[1], b[2], b[3]))
        }
        (3, 16) => {
            let b = cur.take(16)?;
            let mut octets = [0u8; 16];
            octets.copy_from_slice(b);
            IpAddr::V6(Ipv6Addr::from(octets))
        }
        _ => return Err(bad(cur.index, cur.what)),
    };
    Ok((addr, prefix))
}

pg_type!(
    Inet,
    PgKind::Inet,
    "inet",
    |v| v.to_string(),
    |c| read_net(&mut c).map(|(addr, prefix)| Inet { addr, prefix }),
    |s| s.parse().ok()
);
pg_type!(
    Cidr,
    PgKind::Cidr,
    "cidr",
    |v| v.to_string(),
    |c| read_net(&mut c).map(|(addr, prefix)| Cidr { addr, prefix }),
    |s| s.parse().ok()
);
pg_type!(
    MacAddr,
    PgKind::MacAddr,
    "macaddr",
    |v| v.to_string(),
    |c| {
        let b = c.take(6)?;
        Ok::<_, Error>(MacAddr([b[0], b[1], b[2], b[3], b[4], b[5]]))
    },
    |s| s.parse().ok()
);

// ----- hstore ----------------------------------------------------------------------------

/// An `hstore`: text keys, each with a text value or `NULL`. The `hstore` extension must be
/// enabled (`enable_extension`).
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Hstore(pub BTreeMap<String, Option<String>>);

impl Hstore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Set a key to a value.
    #[must_use]
    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.0.insert(key.to_owned(), Some(value.to_owned()));
        self
    }
    /// Set a key to `NULL`.
    #[must_use]
    pub fn with_null(mut self, key: &str) -> Self {
        self.0.insert(key.to_owned(), None);
        self
    }
    /// The value of a key; `None` when the key is absent or its value is `NULL`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|v| v.as_deref())
    }
    /// Whether the key is present (its value may be `NULL`).
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
    /// The number of keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether there are no keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The store without a key.
    #[must_use]
    pub fn without(mut self, key: &str) -> Self {
        self.0.remove(key);
        self
    }
    /// The keys of `other` added over this store's.
    #[must_use]
    pub fn merge(mut self, other: Self) -> Self {
        self.0.extend(other.0);
        self
    }
}

/// Keys and values are stringified, as Rails' hstore type casts a hash on assignment
/// (`Hstore.new(tags: {"bool" => true, "number" => 5})` reads back `{"bool" => "true", "number" => "5"}`).
impl Hstore {
    /// The text form the database reads (`"hi"=>"hi"`), as Rails' hstore type serialises a hash.
    #[must_use]
    pub fn to_text(&self) -> String {
        hstore_text(self)
    }
}

impl<K: ToString, V: ToString> FromIterator<(K, V)> for Hstore {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(pairs: I) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(k, v)| (k.to_string(), Some(v.to_string())))
                .collect(),
        )
    }
}

fn quoted(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        if ch == '"' || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
}

fn hstore_text(store: &Hstore) -> String {
    let mut out = String::new();
    for (i, (key, value)) in store.0.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        quoted(&mut out, key);
        out.push_str("=>");
        match value {
            Some(v) => quoted(&mut out, v),
            None => out.push_str("NULL"),
        }
    }
    out
}

impl Hstore {
    /// Rails `OID::Hstore#deserialize`: read the text form of an hstore (`"1"=>"2", "k"=>NULL`): keys and values
    /// quoted (`\"` and `\\` escape inside) or bare, `NULL` for a missing value, `""` for an empty store.
    pub fn from_text(text: &str) -> Result<Self> {
        fn skip(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
        }
        // A token and whether it was quoted (a bare `NULL` is no value).
        fn token(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<(String, bool)> {
            if chars.peek() == Some(&'"') {
                chars.next();
                let mut out = String::new();
                loop {
                    match chars.next()? {
                        '\\' => out.push(chars.next()?),
                        '"' => return Some((out, true)),
                        c => out.push(c),
                    }
                }
            }
            let mut out = String::new();
            while let Some(&c) = chars.peek() {
                if c == '=' || c == ',' || c.is_whitespace() {
                    break;
                }
                out.push(c);
                chars.next();
            }
            (!out.is_empty()).then_some((out, false))
        }
        let bad = || crate::error::Error::Configuration(format!("malformed hstore text: {text:?}"));
        let mut chars = text.chars().peekable();
        let mut map = BTreeMap::new();
        loop {
            skip(&mut chars);
            if chars.peek().is_none() {
                break;
            }
            let (key, _) = token(&mut chars).ok_or_else(bad)?;
            skip(&mut chars);
            if chars.next() != Some('=') || chars.next() != Some('>') {
                return Err(bad());
            }
            skip(&mut chars);
            let (value, quoted) = token(&mut chars).ok_or_else(bad)?;
            map.insert(key, (quoted || value != "NULL").then_some(value));
            skip(&mut chars);
            match chars.next() {
                None => break,
                Some(',') => {}
                Some(_) => return Err(bad()),
            }
        }
        Ok(Self(map))
    }
}

fn text_of(cur: &mut Cur<'_>, len: usize) -> Result<String> {
    String::from_utf8(cur.take(len)?.to_vec()).map_err(|_| bad(cur.index, cur.what))
}

fn read_hstore(cur: &mut Cur<'_>) -> Result<Hstore> {
    let count = cur.i32()?;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let klen = usize::try_from(cur.i32()?).map_err(|_| bad(cur.index, cur.what))?;
        let key = text_of(cur, klen)?;
        let vlen = cur.i32()?;
        let value = match usize::try_from(vlen) {
            Ok(n) => Some(text_of(cur, n)?),
            Err(_) => None,
        };
        map.insert(key, value);
    }
    Ok(Hstore(map))
}

pg_type!(
    Hstore,
    PgKind::Hstore,
    "hstore",
    |v| hstore_text(v),
    |c| { read_hstore(&mut c) },
    |s| Self::from_text(s).ok()
);

/// An `hstore[]` column: a one-dimensional array of stores, each possibly `NULL`.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct HstoreArray(pub Vec<Option<Hstore>>);

impl HstoreArray {
    /// An array of non-null stores.
    #[must_use]
    pub fn of(stores: impl IntoIterator<Item = Hstore>) -> Self {
        Self(stores.into_iter().map(Some).collect())
    }
}

fn hstore_array_text(array: &HstoreArray) -> String {
    braced(&array.0, ',', |out, item| match item {
        Some(store) => quoted(out, &hstore_text(store)),
        None => out.push_str("NULL"),
    })
}

pg_type!(
    HstoreArray,
    PgKind::HstoreArray,
    "hstore array",
    |v| hstore_array_text(v),
    |c| read_nullable_array(&mut c, read_hstore).map(HstoreArray),
    |s| literal_options(s).map(Self)
);

// ----- citext ----------------------------------------------------------------------------

/// A `citext` value: text that PostgreSQL compares case-insensitively. The `citext` extension
/// must be enabled (`enable_extension`). It reads back with the case it was written in.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Citext(pub String);

impl Citext {
    /// A value from text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// The text, in the case it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// Whether two values are equal the way PostgreSQL compares `citext` (ignoring case).
    #[must_use]
    pub fn eq_ignore_case(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl From<&str> for Citext {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

pg_type!(
    Citext,
    PgKind::Citext,
    "citext",
    |v| v.0.clone(),
    |c| {
        let len = c.bytes.len();
        text_of(&mut c, len).map(Citext)
    },
    |s| Some(Self::new(s))
);

// ----- tsvector --------------------------------------------------------------------------

/// A `tsvector` value (full-text search document), held in PostgreSQL's text form:
/// `'text' 'vector'`, with positions and weights as `'cat':3A,5`. A value written as text is
/// normalised by the server (lexemes sorted and de-duplicated), so a read returns that form.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Tsvector(pub String);

impl Tsvector {
    /// A value from tsvector text, such as `'a' 'b':2`.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// The text form.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Tsvector {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Decode the binary form: an int32 lexeme count, then per lexeme a NUL-terminated string and a
/// uint16 position count with that many uint16 positions (weight in the top two bits).
fn read_tsvector(cur: &mut Cur<'_>) -> Result<Tsvector> {
    let count = cur.i32()?;
    let mut parts = Vec::new();
    for _ in 0..count {
        let mut lexeme = Vec::new();
        loop {
            match cur.u8()? {
                0 => break,
                b => lexeme.push(b),
            }
        }
        let lexeme = String::from_utf8(lexeme).map_err(|_| bad(cur.index, cur.what))?;
        let mut part = format!("'{}'", lexeme.replace('\\', "\\\\").replace('\'', "''"));
        let n = cur.u16()?;
        for i in 0..n {
            let pos = cur.u16()?;
            part.push(if i == 0 { ':' } else { ',' });
            part.push_str(&(pos & 0x3FFF).to_string());
            match pos >> 14 {
                3 => part.push('A'),
                2 => part.push('B'),
                1 => part.push('C'),
                _ => {}
            }
        }
        parts.push(part);
    }
    Ok(Tsvector(parts.join(" ")))
}

pg_type!(
    Tsvector,
    PgKind::Tsvector,
    "tsvector",
    |v| v.0.clone(),
    |c| { read_tsvector(&mut c) },
    |s| Some(Self::new(s))
);

/// A `tsquery` (full-text search query), held in PostgreSQL's text form. It is the type of
/// `to_tsquery`, `plainto_tsquery`, `phraseto_tsquery` and `websearch_to_tsquery`, which build
/// one in the database; a `tsquery` column reads back as the server's text form.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct TsQuery(pub String);

impl TsQuery {
    /// A query from its text form.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// The text form.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for TsQuery {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// How tightly an operator binds: `!` over `<->` over `&` over `|`.
const fn ts_priority(op: u8) -> u8 {
    match op {
        1 => 4,
        4 => 3,
        2 => 2,
        _ => 1,
    }
}

/// One node of a decoded `tsquery`: its text and the operator at its root (0 for a word).
fn read_tsquery_node(cur: &mut Cur<'_>) -> Result<(String, u8)> {
    match cur.u8()? {
        1 => {
            let weight = cur.u8()?;
            let prefix = cur.u8()?;
            let mut word = Vec::new();
            loop {
                match cur.u8()? {
                    0 => break,
                    b => word.push(b),
                }
            }
            let word = String::from_utf8(word).map_err(|_| bad(cur.index, cur.what))?;
            let mut out = format!("'{}'", word.replace('\\', "\\\\").replace('\'', "''"));
            if weight != 0 || prefix != 0 {
                out.push(':');
                if prefix != 0 {
                    out.push('*');
                }
                for (bit, letter) in [(8u8, 'A'), (4, 'B'), (2, 'C'), (1, 'D')] {
                    if weight & bit != 0 {
                        out.push(letter);
                    }
                }
            }
            Ok((out, 0))
        }
        2 => {
            let op = cur.u8()?;
            if op == 1 {
                let (inner, inner_op) = read_tsquery_node(cur)?;
                let inner = if inner_op == 0 {
                    inner
                } else {
                    format!("( {inner} )")
                };
                return Ok((format!("!{inner}"), 1));
            }
            let distance = if op == 4 { cur.u16()? } else { 0 };
            // Stored as operator, right operand, left operand.
            let (right, right_op) = read_tsquery_node(cur)?;
            let (left, left_op) = read_tsquery_node(cur)?;
            let wrap = |text: String, child: u8| {
                if child != 0 && ts_priority(child) < ts_priority(op) {
                    format!("( {text} )")
                } else {
                    text
                }
            };
            let symbol = match op {
                2 => "&".to_owned(),
                3 => "|".to_owned(),
                4 if distance == 1 => "<->".to_owned(),
                4 => format!("<{distance}>"),
                _ => return Err(bad(cur.index, cur.what)),
            };
            Ok((
                format!("{} {symbol} {}", wrap(left, left_op), wrap(right, right_op)),
                op,
            ))
        }
        _ => Err(bad(cur.index, cur.what)),
    }
}

/// Decode the binary form: an int32 item count, then the items in prefix order.
fn read_tsquery(cur: &mut Cur<'_>) -> Result<TsQuery> {
    let count = cur.i32()?;
    if count == 0 {
        return Ok(TsQuery(String::new()));
    }
    let (text, _) = read_tsquery_node(cur)?;
    Ok(TsQuery(text))
}

pg_type!(
    TsQuery,
    PgKind::Tsquery,
    "tsquery",
    |v| v.0.clone(),
    |c| { read_tsquery(&mut c) },
    |s| Some(Self::new(s))
);

// ----- bit strings -----------------------------------------------------------------------

/// A `bit(n)` or `bit varying(n)` value: a string of bits, written `0` and `1`. The column
/// decides the type; PostgreSQL rejects a value whose length a `bit(n)` column does not take.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct BitString(Vec<bool>);

impl BitString {
    /// From the bits, most significant first.
    #[must_use]
    pub fn from_bits(bits: impl Into<Vec<bool>>) -> Self {
        Self(bits.into())
    }
    /// Parse `"0101"`; `None` when a character is not `0` or `1`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        text.chars()
            .map(|ch| match ch {
                '0' => Some(false),
                '1' => Some(true),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }
    /// The bits, most significant first.
    #[must_use]
    pub fn bits(&self) -> &[bool] {
        &self.0
    }
    /// The number of bits.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }
    /// Whether there are no bits.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Display for BitString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0
            .iter()
            .try_for_each(|b| f.write_str(if *b { "1" } else { "0" }))
    }
}

fn read_bits(cur: &mut Cur<'_>) -> Result<BitString> {
    let n = usize::try_from(cur.i32()?).map_err(|_| bad(cur.index, cur.what))?;
    let bytes = cur.take(n.div_ceil(8))?;
    let bits = (0..n)
        .map(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0)
        .collect();
    Ok(BitString(bits))
}

pg_type!(
    BitString,
    PgKind::Bits,
    "bit string",
    |v| v.to_string(),
    |c| { read_bits(&mut c) },
    |s| Self::parse(s)
);

// ----- xml --------------------------------------------------------------------------------

/// An `xml` value: the document text, as `xml_in` accepts and `xml_out` returns it. PostgreSQL
/// checks that it is well formed on write.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Xml(pub String);

impl Xml {
    /// A value from text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// The document text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Xml {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pg_type!(
    Xml,
    PgKind::Xml,
    "xml",
    |v| v.0.clone(),
    |c| {
        let len = c.bytes.len();
        text_of(&mut c, len).map(Xml)
    },
    |s| Some(Self::new(s))
);

// ----- composite types -------------------------------------------------------------------

/// How a value is stored in a column of a user-defined composite type (`CREATE TYPE full_address
/// AS (city varchar(90), street varchar(90))`), Rails' `type_map.register_type "full_address"`.
pub trait CompositeType: Send + Sync + 'static {
    /// The type's name as the database holds it (`order`, `MyType`, `app.mood`); the bind is
    /// sent under a cast to it, with the name quoted.
    const NAME: &'static str;
    /// The Rust value the column holds.
    type Value: Clone + Send + Sync + 'static;
    /// The composite literal for a value, as the database parses it: `(Paris,"Rue Basse")`.
    fn dump(value: &Self::Value) -> String;
    /// The value for the fields of a row of this type, text fields as UTF-8 text.
    fn load(fields: &[Option<String>]) -> std::result::Result<Self::Value, String>;
}

/// A column of the composite type `C`; the value is `.0`.
pub struct Composite<C: CompositeType>(pub C::Value);

impl<C: CompositeType> Clone for Composite<C> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C: CompositeType> fmt::Debug for Composite<C>
where
    C::Value: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Composite").field(&self.0).finish()
    }
}

impl<C: CompositeType> PartialEq for Composite<C>
where
    C::Value: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

/// The composite literal PostgreSQL writes for these fields (`record_out`): a field is quoted when
/// it is empty or holds a quote, backslash, parenthesis, comma or space; NULL is nothing.
#[must_use]
pub fn composite_text(fields: &[Option<String>]) -> String {
    let mut out = String::from("(");
    for (i, field) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let Some(text) = field else { continue };
        let plain = !text.is_empty()
            && !text
                .chars()
                .any(|c| matches!(c, '"' | '\\' | '(' | ')' | ',') || c.is_whitespace());
        if plain {
            out.push_str(text);
        } else {
            out.push('"');
            for c in text.chars() {
                if c == '"' || c == '\\' {
                    out.push(c);
                }
                out.push(c);
            }
            out.push('"');
        }
    }
    out.push(')');
    out
}

impl<C: CompositeType> SqlType for Composite<C> {
    const LOGICAL: LogicalType = LogicalType::Pg(PgKind::Composite(C::NAME));
    fn to_bind(&self) -> Bind {
        let held = Held::by_text(C::dump(&self.0), self.0.clone());
        Bind::Pg(PgKind::Composite(C::NAME), held)
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let Some(bytes) = raw(row, index)? else {
            return Ok(None);
        };
        let mut c = Cur::new(&bytes, index, "composite");
        let count = usize::try_from(c.i32()?).map_err(|_| bad(index, "composite"))?;
        let mut fields = Vec::with_capacity(count);
        for _ in 0..count {
            let _oid = c.i32()?;
            let field = match usize::try_from(c.i32()?) {
                Ok(len) => Some(text_of(&mut c, len)?),
                Err(_) => None,
            };
            fields.push(field);
        }
        c.done()?;
        C::load(&fields)
            .map(|v| Some(Self(v)))
            .map_err(|m| Error::decode(index, m))
    }
    fn from_bind(b: &Bind) -> Option<Self> {
        held(b, PgKind::Composite(C::NAME), |text| {
            let body = text.strip_prefix('(')?.strip_suffix(')')?;
            let fields: Vec<Option<String>> = split_fields(body)?
                .into_iter()
                .map(|(field, quoted)| (quoted || !field.is_empty()).then_some(field))
                .collect();
            C::load(&fields).ok()
        })
        .map(Self)
    }
}

// ----- ltree -----------------------------------------------------------------------------

/// An `ltree`: a dot-separated label path such as `1.2.3.4`. Each label is one or more of
/// `A-Z`, `a-z`, `0-9`, `_`. The `ltree` extension must be enabled (`enable_extension`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Ltree(String);

impl Ltree {
    /// The label path `text`; `None` when a label is empty or has a character `ltree` rejects.
    /// The empty path is valid.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let valid = text.is_empty()
            || text.split('.').all(|label| {
                !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
        valid.then(|| Self(text.to_owned()))
    }
    /// The path as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// The labels of the path, root first.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.0.split('.').filter(|label| !label.is_empty())
    }
}

impl fmt::Display for Ltree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pg_type!(
    Ltree,
    PgKind::Ltree,
    "ltree",
    |v| v.0.clone(),
    |c| {
        // The binary form is a version byte (1) followed by the text.
        let version = c.take(1)?[0];
        if version != 1 {
            return Err(bad(c.index, c.what));
        }
        let rest = c.bytes.len() - c.at;
        let text = text_of(&mut c, rest)?;
        Ltree::parse(&text).ok_or_else(|| bad(c.index, c.what))
    },
    |s| Self::parse(s)
);

// ----- infinity --------------------------------------------------------------------------

/// A date or timestamp that may be `-infinity` or `infinity`, which `chrono` cannot hold.
/// `Infinitable<Date>`, `Infinitable<NaiveDateTime>` and `Infinitable<Timestamp>` are columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Infinitable<T> {
    /// `-infinity`, before every date.
    NegInfinity,
    /// An ordinary value.
    Finite(T),
    /// `infinity`, after every date.
    Infinity,
}

impl<T> Infinitable<T> {
    /// The finite value, when there is one.
    pub const fn finite(&self) -> Option<&T> {
        match self {
            Self::Finite(v) => Some(v),
            _ => None,
        }
    }
    /// Whether this is `infinity` or `-infinity`.
    pub const fn is_infinite(&self) -> bool {
        !matches!(self, Self::Finite(_))
    }
    /// The infinities as they are, a finite value changed by `finite`.
    pub fn map<U>(self, finite: impl FnOnce(T) -> U) -> Infinitable<U> {
        match self {
            Self::NegInfinity => Infinitable::NegInfinity,
            Self::Finite(v) => Infinitable::Finite(finite(v)),
            Self::Infinity => Infinitable::Infinity,
        }
    }
    /// PostgreSQL text, a finite value written by `finite`.
    fn text_with(&self, finite: impl FnOnce(&T) -> String) -> String {
        match self {
            Self::NegInfinity => "-infinity".to_owned(),
            Self::Infinity => "infinity".to_owned(),
            Self::Finite(x) => finite(x),
        }
    }
    /// A range bound's text (any case), a finite value read by `finite`.
    fn parse_with(text: &str, finite: impl FnOnce(&str) -> Option<T>) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "-infinity" => Some(Self::NegInfinity),
            "infinity" | "+infinity" => Some(Self::Infinity),
            _ => finite(text).map(Self::Finite),
        }
    }
}

impl<T: crate::types::Precision> crate::types::Precision for Infinitable<T> {
    fn truncated(self, digits: u32) -> Self {
        self.map(|v| v.truncated(digits))
    }
}

impl<T> From<T> for Infinitable<T> {
    fn from(value: T) -> Self {
        Self::Finite(value)
    }
}

/// Rails casts the strings `"infinity"` and `"-infinity"` (any case) on a date or datetime
/// column to the infinities; anything else parses as the finite type.
impl<T: std::str::FromStr> std::str::FromStr for Infinitable<T> {
    type Err = T::Err;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("infinity") || t.eq_ignore_ascii_case("+infinity") {
            Ok(Self::Infinity)
        } else if t.eq_ignore_ascii_case("-infinity") {
            Ok(Self::NegInfinity)
        } else {
            t.parse().map(Self::Finite)
        }
    }
}

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(NaiveDate::MIN)
}

/// `YYYY-MM-DD`, with `BC` for years before 1 (chrono year 0 is 1 BC; PostgreSQL has no year 0).
#[allow(clippy::trivially_copy_pass_by_ref, reason = "public signature kept")]
fn date_text(d: &Date) -> String {
    let year = d.year();
    if year >= 1 {
        d.format("%Y-%m-%d").to_string()
    } else {
        format!("{:04}-{} BC", 1 - year, d.format("%m-%d"))
    }
}
fn clock_text(year: i32, rest: String) -> String {
    if year >= 1 {
        rest
    } else {
        format!("{rest} BC")
    }
}
fn naive_text(d: &NaiveDateTime) -> String {
    let date = date_text(&d.date());
    let (day, bc) = date
        .split_once(" BC")
        .map_or((date.as_str(), false), |(a, _)| (a, true));
    clock_text(
        i32::from(!bc),
        format!("{day} {}", d.format("%H:%M:%S%.6f")),
    )
}
fn tz_text(d: &Timestamp) -> String {
    let naive = naive_text(&d.naive_utc());
    match naive.strip_suffix(" BC") {
        Some(head) => format!("{head}+00 BC"),
        None => format!("{naive}+00"),
    }
}

fn pg_date(days: i32) -> Option<Date> {
    epoch().checked_add_signed(Duration::days(i64::from(days)))
}
fn pg_naive(micros: i64) -> Option<NaiveDateTime> {
    epoch()
        .and_hms_opt(0, 0, 0)?
        .checked_add_signed(Duration::microseconds(micros))
}
fn pg_tz(micros: i64) -> Option<Timestamp> {
    pg_naive(micros).map(|n| n.and_utc())
}

macro_rules! infinitable {
    ($t:ty, $kind:expr, $what:literal, $fmt:ident, |$c:ident| $read:expr) => {
        pg_type!(
            Infinitable<$t>,
            $kind,
            $what,
            |v| v.text_with($fmt),
            |$c| { $read },
            |s| Self::parse_with(s, <$t as RangeBound>::parse_bound)
        );
    };
}

infinitable!(Date, PgKind::Date, "date", date_text, |c| {
    match c.i32()? {
        i32::MIN => Ok(Infinitable::NegInfinity),
        i32::MAX => Ok(Infinitable::Infinity),
        days => pg_date(days)
            .map(Infinitable::Finite)
            .ok_or_else(|| bad(c.index, c.what)),
    }
});

infinitable!(
    NaiveDateTime,
    PgKind::Timestamp,
    "timestamp",
    naive_text,
    |c| {
        match c.i64()? {
            i64::MIN => Ok(Infinitable::NegInfinity),
            i64::MAX => Ok(Infinitable::Infinity),
            us => pg_naive(us)
                .map(Infinitable::Finite)
                .ok_or_else(|| bad(c.index, c.what)),
        }
    }
);
infinitable!(
    Timestamp,
    PgKind::Timestamptz,
    "timestamptz",
    tz_text,
    |c| {
        match c.i64()? {
            i64::MIN => Ok(Infinitable::NegInfinity),
            i64::MAX => Ok(Infinitable::Infinity),
            us => pg_tz(us)
                .map(Infinitable::Finite)
                .ok_or_else(|| bad(c.index, c.what)),
        }
    }
);

// ----- ranges ----------------------------------------------------------------------------

/// A PostgreSQL range of `T`: `int4range` (`PgRange<i32>`), `int8range` (`i64`), `numrange`
/// ([`Decimal`]), `daterange` ([`Date`]), `tsrange` ([`NaiveDateTime`]) and `tstzrange`
/// ([`Timestamp`]).
///
/// PostgreSQL canonicalises discrete ranges to `[lower, upper)`: `PgRange::from(1..=5)` reads
/// back as `1..6`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PgRange<T> {
    /// The empty range.
    Empty,
    /// A range with a bound at each end.
    Bounded {
        /// The lower bound.
        lower: Bound<T>,
        /// The upper bound.
        upper: Bound<T>,
    },
}

impl<T> PgRange<T> {
    /// A range from its two bounds.
    #[must_use]
    pub const fn new(lower: Bound<T>, upper: Bound<T>) -> Self {
        Self::Bounded { lower, upper }
    }
    /// The empty range.
    #[must_use]
    pub const fn empty() -> Self {
        Self::Empty
    }
    /// The lower bound, when the range is not empty.
    #[must_use]
    pub const fn lower(&self) -> Option<&Bound<T>> {
        match self {
            Self::Bounded { lower, .. } => Some(lower),
            Self::Empty => None,
        }
    }
    /// The upper bound, when the range is not empty.
    #[must_use]
    pub const fn upper(&self) -> Option<&Bound<T>> {
        match self {
            Self::Bounded { upper, .. } => Some(upper),
            Self::Empty => None,
        }
    }
    /// Whether this is the empty range.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }
}

impl<T> From<Range<T>> for PgRange<T> {
    fn from(r: Range<T>) -> Self {
        Self::new(Bound::Included(r.start), Bound::Excluded(r.end))
    }
}
impl<T> From<RangeInclusive<T>> for PgRange<T> {
    fn from(r: RangeInclusive<T>) -> Self {
        let (a, b) = r.into_inner();
        Self::new(Bound::Included(a), Bound::Included(b))
    }
}
impl<T> From<RangeFrom<T>> for PgRange<T> {
    fn from(r: RangeFrom<T>) -> Self {
        Self::new(Bound::Included(r.start), Bound::Unbounded)
    }
}
impl<T> From<RangeTo<T>> for PgRange<T> {
    fn from(r: RangeTo<T>) -> Self {
        Self::new(Bound::Unbounded, Bound::Excluded(r.end))
    }
}
impl<T> From<RangeFull> for PgRange<T> {
    fn from(_: RangeFull) -> Self {
        Self::new(Bound::Unbounded, Bound::Unbounded)
    }
}

/// What a range of `T` needs from its element type.
#[doc(hidden)]
pub trait RangeBound: Clone + Send + Sync + 'static {
    /// The range type over this element.
    const RANGE: PgKind;
    /// The multirange type over this element.
    const MULTI: PgKind;
    /// The bound as PostgreSQL text.
    fn text(&self) -> String;
    /// [`RangeSubtype::infinity`].
    fn infinity(&self) -> Option<bool> {
        None
    }
    /// A bound from its binary form.
    fn read(bytes: &[u8], index: usize) -> Result<Self>;
    /// A bound from its text form, as [`PgRange`]'s `FromStr` reads it.
    fn parse_bound(text: &str) -> Option<Self>;
}

fn fixed<const N: usize>(bytes: &[u8], index: usize, what: &str) -> Result<[u8; N]> {
    bytes.try_into().map_err(|_| bad(index, what))
}

impl RangeBound for i32 {
    const RANGE: PgKind = PgKind::Int4Range;
    const MULTI: PgKind = PgKind::Int4Multirange;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        Ok(Self::from_be_bytes(fixed(bytes, index, "int4range")?))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}
impl RangeBound for i64 {
    const RANGE: PgKind = PgKind::Int8Range;
    const MULTI: PgKind = PgKind::Int8Multirange;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        Ok(Self::from_be_bytes(fixed(bytes, index, "int8range")?))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}
impl RangeBound for Date {
    const RANGE: PgKind = PgKind::DateRange;
    const MULTI: PgKind = PgKind::DateMultirange;
    fn text(&self) -> String {
        date_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_date(i32::from_be_bytes(fixed(bytes, index, "daterange")?))
            .ok_or_else(|| bad(index, "daterange"))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        Self::parse_from_str(text, "%Y-%m-%d")
            .ok()
            .or_else(|| stored_text::date(text))
    }
}
impl RangeBound for NaiveDateTime {
    const RANGE: PgKind = PgKind::TsRange;
    const MULTI: PgKind = PgKind::TsMultirange;
    fn text(&self) -> String {
        naive_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_naive(i64::from_be_bytes(fixed(bytes, index, "tsrange")?))
            .ok_or_else(|| bad(index, "tsrange"))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        parse_naive(text)
    }
}
impl RangeBound for Timestamp {
    const RANGE: PgKind = PgKind::TstzRange;
    const MULTI: PgKind = PgKind::TstzMultirange;
    fn text(&self) -> String {
        tz_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_tz(i64::from_be_bytes(fixed(bytes, index, "tstzrange")?))
            .ok_or_else(|| bad(index, "tstzrange"))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        parse_tz(text).map(|t| t.with_timezone(&chrono::Utc))
    }
}
/// A `tstzrange` over offset-carrying instants. PostgreSQL stores the instant, not the
/// offset: it writes as UTC and reads back at offset zero, equal to the value written.
impl RangeBound for chrono::DateTime<chrono::FixedOffset> {
    const RANGE: PgKind = PgKind::TstzRange;
    const MULTI: PgKind = PgKind::TstzMultirange;
    fn text(&self) -> String {
        tz_text(&self.with_timezone(&chrono::Utc))
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        <Timestamp as RangeBound>::read(bytes, index).map(|t| t.fixed_offset())
    }
    fn parse_bound(text: &str) -> Option<Self> {
        parse_tz(text)
    }
}
/// A range whose bounds may be `infinity` or `-infinity`: `PgRange<Infinitable<Timestamp>>` is a
/// `tstzrange`, and likewise for `Date` and `NaiveDateTime`. `PgRange<Timestamp>` holds
/// finite bounds only; reading an infinite bound into it is a decode error.
macro_rules! infinitable_bound {
    ($($t:ty, $what:literal, $text:ident, $int:ty, $conv:ident;)+) => {$(
        impl RangeBound for Infinitable<$t> {
            const RANGE: PgKind = <$t as RangeBound>::RANGE;
            const MULTI: PgKind = <$t as RangeBound>::MULTI;
            fn text(&self) -> String {
                self.text_with($text)
            }
            fn parse_bound(text: &str) -> Option<Self> {
                Self::parse_with(text, <$t as RangeBound>::parse_bound)
            }
            fn read(bytes: &[u8], index: usize) -> Result<Self> {
                match <$int>::from_be_bytes(fixed(bytes, index, $what)?) {
                    <$int>::MIN => Ok(Infinitable::NegInfinity),
                    <$int>::MAX => Ok(Infinitable::Infinity),
                    n => $conv(n)
                        .map(Infinitable::Finite)
                        .ok_or_else(|| bad(index, $what)),
                }
            }
        }
    )+};
}
infinitable_bound! {
    Date, "daterange", date_text, i32, pg_date;
    NaiveDateTime, "tsrange", naive_text, i64, pg_naive;
    Timestamp, "tstzrange", tz_text, i64, pg_tz;
}
impl RangeBound for Decimal {
    const RANGE: PgKind = PgKind::NumRange;
    const MULTI: PgKind = PgKind::NumMultirange;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        numeric(bytes, index)
    }
    fn parse_bound(text: &str) -> Option<Self> {
        text.parse().ok()
    }
}

/// `PgRange<Infinitable<Decimal>>` is a `numrange` whose bounds may be `-infinity`/`infinity`
/// (PostgreSQL 14+ `numeric` infinities). A NaN bound is still a decode error.
impl RangeBound for Infinitable<Decimal> {
    const RANGE: PgKind = PgKind::NumRange;
    const MULTI: PgKind = PgKind::NumMultirange;
    fn text(&self) -> String {
        self.text_with(Decimal::to_string)
    }
    fn parse_bound(text: &str) -> Option<Self> {
        Self::parse_with(text, <Decimal as RangeBound>::parse_bound)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        match bytes.get(4..6).map(|b| u16::from_be_bytes([b[0], b[1]])) {
            Some(0xD000) => Ok(Self::Infinity),
            Some(0xF000) => Ok(Self::NegInfinity),
            _ => numeric(bytes, index).map(Infinitable::Finite),
        }
    }
}

// ----- ranges over a user-defined subtype -------------------------------------------------

/// A subtype a user-defined range can be over (`float8`, `text`).
pub trait RangeSubtype: crate::types::SqlType {
    /// The bound as PostgreSQL text.
    fn bound_text(&self) -> String;
    /// `Some(true)` for positive infinity, `Some(false)` for negative infinity. A range that ends at the one or starts
    /// at the other is written without that bound, as Rails writes `Float::INFINITY`.
    fn infinity(&self) -> Option<bool> {
        None
    }
    /// A bound from its binary form.
    fn read_bound(bytes: &[u8], index: usize) -> Result<Self>;
    /// A bound from its text (range `FromStr`); `None` when the text is not a value.
    #[must_use]
    fn parse_text(_text: &str) -> Option<Self> {
        None
    }
}

impl RangeSubtype for f64 {
    fn parse_text(text: &str) -> Option<Self> {
        text.parse().ok()
    }
    fn bound_text(&self) -> String {
        self.to_string()
    }
    fn infinity(&self) -> Option<bool> {
        self.is_infinite().then_some(*self > 0.0)
    }
    fn read_bound(bytes: &[u8], index: usize) -> Result<Self> {
        Ok(Self::from_be_bytes(fixed(bytes, index, "float8 range")?))
    }
}

impl RangeSubtype for String {
    fn parse_text(text: &str) -> Option<Self> {
        Some(text.to_owned())
    }
    fn bound_text(&self) -> String {
        self.clone()
    }
    fn read_bound(bytes: &[u8], index: usize) -> Result<Self> {
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|e| Error::decode(index, e.to_string()))
    }
}

/// A user-defined range type (`CREATE TYPE floatrange AS RANGE (subtype = float8)`), Rails'
/// `test_custom_range_values`. `PgRange<CustomRange<R>>` is a column of it; a bound is the
/// subtype value `.0`.
pub trait CustomRangeType: Send + Sync + 'static {
    /// The range type's name as the database holds it; it is quoted in SQL.
    const NAME: &'static str;
    /// Its multirange type's name (PostgreSQL names it `<name>_multirange` unless told).
    const MULTI_NAME: &'static str;
    /// The element type.
    type Subtype: RangeSubtype;
}

/// A bound of the user-defined range type `R`.
pub struct CustomRange<R: CustomRangeType>(pub R::Subtype);

impl<R: CustomRangeType> Clone for CustomRange<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<R: CustomRangeType> fmt::Debug for CustomRange<R>
where
    R::Subtype: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CustomRange").field(&self.0).finish()
    }
}

impl<R: CustomRangeType> PartialEq for CustomRange<R>
where
    R::Subtype: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<R: CustomRangeType> RangeBound for CustomRange<R> {
    const RANGE: PgKind = PgKind::CustomRange(R::NAME);
    const MULTI: PgKind = PgKind::CustomMultirange(R::MULTI_NAME);
    fn text(&self) -> String {
        self.0.bound_text()
    }
    fn infinity(&self) -> Option<bool> {
        self.0.infinity()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        R::Subtype::read_bound(bytes, index).map(Self)
    }
    fn parse_bound(text: &str) -> Option<Self> {
        R::Subtype::parse_text(text).map(Self)
    }
}

/// A bound of a user-defined range is a value of its subtype: that lets `RangeOps` compare a
/// column of the range with one (`contains_value`, `lower_bound`).
impl<R: CustomRangeType> crate::types::SqlType for CustomRange<R> {
    const LOGICAL: LogicalType = <R::Subtype as crate::types::SqlType>::LOGICAL;
    fn to_bind(&self) -> Bind {
        self.0.to_bind()
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        Ok(<R::Subtype as crate::types::SqlType>::decode(row, index)?.map(Self))
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        <R::Subtype as crate::types::SqlType>::from_bind(bind).map(Self)
    }
}

/// A binary `numeric` as a [`Decimal`].
fn numeric(bytes: &[u8], index: usize) -> Result<Decimal> {
    let mut c = Cur::new(bytes, index, "numrange");
    let ndigits = usize::try_from(c.i16()?).map_err(|_| bad(index, "numrange"))?;
    let weight = i32::from(c.i16()?);
    let sign = c.u16()?;
    let dscale = usize::try_from(c.i16()?).map_err(|_| bad(index, "numrange"))?;
    if sign == 0xC000 {
        return Err(Error::decode(index, "a NaN numeric is not a Decimal"));
    }
    let mut digits = Vec::with_capacity(ndigits);
    for _ in 0..ndigits {
        digits.push(c.i16()?);
    }
    c.done()?;
    let mut text = String::new();
    if sign == 0x4000 {
        text.push('-');
    }
    let group = |i: i32| -> i16 {
        usize::try_from(i)
            .ok()
            .and_then(|i| digits.get(i).copied())
            .unwrap_or(0)
    };
    if weight < 0 {
        text.push('0');
    } else {
        for i in 0..=weight {
            let g = group(i);
            if i == 0 {
                let _ = write!(text, "{g}");
            } else {
                let _ = write!(text, "{g:04}");
            }
        }
    }
    if dscale > 0 {
        text.push('.');
        let mut frac = String::new();
        let mut i = weight + 1;
        while frac.len() < dscale {
            // Groups before the first stored one are zero.
            let _ = write!(frac, "{:04}", group(i));
            i += 1;
        }
        frac.truncate(dscale);
        text.push_str(&frac);
    }
    text.parse::<Decimal>()
        .map_err(|e| Error::decode(index, e.to_string()))
}

/// The range's text, each bound's text written by `bound` (`[1,10)`, `empty`).
fn range_text_with<T>(range: &PgRange<T>, mut bound: impl FnMut(&mut String, &T)) -> String {
    let PgRange::Bounded { lower, upper } = range else {
        return "empty".to_owned();
    };
    let mut out = String::new();
    out.push(if matches!(lower, Bound::Included(_)) {
        '['
    } else {
        '('
    });
    if let Bound::Included(v) | Bound::Excluded(v) = lower {
        bound(&mut out, v);
    }
    out.push(',');
    if let Bound::Included(v) | Bound::Excluded(v) = upper {
        bound(&mut out, v);
    }
    out.push(if matches!(upper, Bound::Included(_)) {
        ']'
    } else {
        ')'
    });
    out
}

fn range_text<T: RangeBound>(range: &PgRange<T>) -> String {
    let open = |bound: &Bound<T>, up: bool| match bound {
        Bound::Included(v) | Bound::Excluded(v) if v.infinity() == Some(up) => Bound::Unbounded,
        kept => kept.clone(),
    };
    let write = |range: &PgRange<T>| range_text_with(range, |out, v| quoted(out, &v.text()));
    match range {
        PgRange::Bounded { lower, upper } => write(&PgRange::Bounded {
            lower: open(lower, false),
            upper: open(upper, true),
        }),
        PgRange::Empty => write(range),
    }
}

fn parse_naive(text: &str) -> Option<NaiveDateTime> {
    [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
    ]
    .iter()
    .find_map(|f| NaiveDateTime::parse_from_str(text, f).ok())
    .or_else(|| match stored_text::stamp(text)? {
        (stamp, None) => Some(stamp),
        _ => None,
    })
}

/// An instant with an offset (`2010-01-01 14:30:00+05`); no offset means UTC.
fn parse_tz(text: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    [
        "%Y-%m-%d %H:%M:%S%.f%#z",
        "%Y-%m-%dT%H:%M:%S%.f%#z",
        "%Y-%m-%d %H:%M%#z",
    ]
    .iter()
    .find_map(|f| chrono::DateTime::parse_from_str(text, f).ok())
    .or_else(|| stored_text::instant(text, DefaultTimezone::Utc).map(|t| t.fixed_offset()))
    .or_else(|| parse_naive(text).map(|n| n.and_utc().fixed_offset()))
}

/// The two bounds of range text as written (`1,10`, `"a,b",c`): `None` for an omitted bound.
/// A bound may be double-quoted (`""` is a quote), and `\` escapes the next character.
fn split_bounds(body: &str) -> Option<(Option<String>, Option<String>)> {
    let mut parts = split_fields(body)?.into_iter().map(|(text, quoted)| {
        let text = if quoted { text } else { text.trim().to_owned() };
        (quoted || !text.is_empty()).then_some(text)
    });
    let (lower, upper) = (parts.next()?, parts.next()?);
    parts.next().is_none().then_some((lower, upper))
}

/// The comma-separated fields of a range's or a row's text, each with whether a part of it was quoted.
fn split_fields(body: &str) -> Option<Vec<(String, bool)>> {
    let mut parts = Vec::new();
    let (mut cur, mut quoted, mut open) = (String::new(), false, false);
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => cur.push(chars.next()?),
            '"' if open && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => {
                open = !open;
                quoted = true;
            }
            ',' if !open => parts.push((std::mem::take(&mut cur), std::mem::take(&mut quoted))),
            c => cur.push(c),
        }
    }
    parts.push((cur, quoted));
    (!open).then_some(parts)
}

/// The ranges of a multirange's text without its braces: `[1,3),[5,6)`.
fn split_ranges(body: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let (mut start, mut open) = (0, false);
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next()?;
            }
            '"' => open = !open,
            ']' | ')' if !open => {
                out.push(body[start..=at].trim_start_matches([',', ' ']));
                start = at + 1;
            }
            _ => {}
        }
    }
    (!open && body[start..].trim().is_empty()).then_some(out)
}

impl<T: RangeBound> std::str::FromStr for PgRange<T> {
    type Err = ParseError;

    /// Reads PostgreSQL range text: `[1,10)`, `(,5]`, `empty`. Quoted bounds follow PostgreSQL
    /// (`["a,b","c")`).
    ///
    /// # Errors
    /// The text is not a range of `T` (a blank string is none, as on the server; for a nullable
    /// column [`parse_blank_as_none`] reads it as `None`, as Rails does), or its lower bound is excluded (Rails refuses `(1, 10]`
    /// for the same reason: a range starts at a value it contains).
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        // The shape is refused before the bounds are read, as Rails does: `(` with a bound after it.
        let bounds = s.trim().strip_prefix('(').and_then(|rest| {
            let end = rest.char_indices().next_back()?.0;
            split_bounds(&rest[..end])
        });
        if let Some((Some(_), _)) = bounds {
            return Err(refused("range with an excluded lower bound", s));
        }
        Self::read_text(s)
    }
}

impl<T: RangeBound> PgRange<T> {
    /// The range PostgreSQL's text names.
    fn read_text(s: &str) -> std::result::Result<Self, ParseError> {
        let text = s.trim();
        if text.eq_ignore_ascii_case("empty") {
            return Ok(Self::Empty);
        }
        let bad = || refused("range", s);
        let (open, rest) = text.split_at_checked(1).ok_or_else(bad)?;
        let tail = rest.chars().last().map_or(0, char::len_utf8);
        let (body, close) = rest.split_at(rest.len() - tail);
        if !matches!(open, "[" | "(") || !matches!(close, "]" | ")") {
            return Err(bad());
        }
        let (lower, upper) = split_bounds(body).ok_or_else(bad)?;
        let bound =
            |v: Option<String>, closed: bool| -> std::result::Result<Bound<T>, ParseError> {
                match v {
                    None => Ok(Bound::Unbounded),
                    Some(v) => {
                        let v = T::parse_bound(&v).ok_or_else(bad)?;
                        Ok(if closed {
                            Bound::Included(v)
                        } else {
                            Bound::Excluded(v)
                        })
                    }
                }
            };
        Ok(Self::Bounded {
            lower: bound(lower, open == "[")?,
            upper: bound(upper, close == "]")?,
        })
    }
}

impl<T: RangeBound> TryFrom<&str> for PgRange<T> {
    type Error = ParseError;
    fn try_from(s: &str) -> std::result::Result<Self, ParseError> {
        s.parse()
    }
}

/// PostgreSQL's own text for the range: `[1,10)`, `empty`; a bound is quoted only when it has to be.
impl<T: RangeBound> fmt::Display for PgRange<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&range_text_with(self, |out, v| {
            let text = v.text();
            if !text.is_empty() && !text.contains(|c: char| " ,()[]\"\\".contains(c)) {
                out.push_str(&text);
            } else {
                quoted(out, &text);
            }
        }))
    }
}

impl<T: RangeBound> PgLiteral for PgRange<T> {
    fn literal(text: &str) -> Option<Self> {
        Self::read_text(text).ok()
    }
}

impl<T: RangeBound> PgElem for PgRange<T> {
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        let mut c = Cur::new(bytes, index, "range");
        let flags = c.u8()?;
        if flags & 0x01 != 0 {
            c.done()?;
            return Ok(Self::Empty);
        }
        let mut side = |present: bool, inclusive: bool, infinite: bool| -> Result<Bound<T>> {
            if infinite || !present {
                return Ok(Bound::Unbounded);
            }
            let len = usize::try_from(c.i32()?).map_err(|_| bad(index, "range"))?;
            let value = T::read(c.take(len)?, index)?;
            Ok(if inclusive {
                Bound::Included(value)
            } else {
                Bound::Excluded(value)
            })
        };
        let lower = side(true, flags & 0x02 != 0, flags & 0x08 != 0)?;
        let upper = side(true, flags & 0x04 != 0, flags & 0x10 != 0)?;
        c.done()?;
        Ok(Self::Bounded { lower, upper })
    }
}

impl<T: RangeBound> SqlType for PgRange<T> {
    const LOGICAL: LogicalType = LogicalType::Pg(T::RANGE);
    fn to_bind(&self) -> Bind {
        bind(T::RANGE, range_text(self), self.clone())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        raw(row, index)?
            .map(|b| <Self as PgElem>::read(&b, index))
            .transpose()
    }
    fn from_bind(b: &Bind) -> Option<Self> {
        typed(b, T::RANGE)
    }
}

// ----- multiranges -----------------------------------------------------------------------

/// A PostgreSQL multirange of `T`: an ordered set of disjoint ranges (`int4multirange` is
/// `PgMultirange<i32>`, and so on for `i64`, [`Decimal`], [`Date`], `NaiveDateTime`, [`Timestamp`]).
///
/// The server normalises on write (sorts, merges overlapping and adjacent members, drops
/// empty ones), so a multirange reads back normalised.
///
/// sqlx cannot describe a multirange type, so loco-orm never lets the driver see one: a
/// bind goes out as text under `CAST(CAST($n AS text) AS int4multirange)`, and a selected
/// multirange is read as `ARRAY(SELECT unnest(x))`, an array of ranges.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PgMultirange<T>(pub Vec<PgRange<T>>);

impl<T> PgMultirange<T> {
    /// A multirange from its member ranges.
    #[must_use]
    pub const fn new(ranges: Vec<PgRange<T>>) -> Self {
        Self(ranges)
    }
    /// The member ranges.
    #[must_use]
    pub fn ranges(&self) -> &[PgRange<T>] {
        &self.0
    }
    /// Whether there are no member ranges.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T, R: Into<PgRange<T>>> FromIterator<R> for PgMultirange<T> {
    fn from_iter<I: IntoIterator<Item = R>>(iter: I) -> Self {
        Self(iter.into_iter().map(Into::into).collect())
    }
}

fn multirange_text<T: RangeBound>(m: &PgMultirange<T>) -> String {
    braced(&m.0, ',', |out, r| out.push_str(&range_text(r)))
}

impl<T: RangeBound> PgLiteral for PgMultirange<T> {
    fn literal(text: &str) -> Option<Self> {
        let body = text.trim().strip_prefix('{')?.strip_suffix('}')?;
        split_ranges(body)?
            .into_iter()
            .map(PgRange::literal)
            .collect::<Option<_>>()
            .map(Self)
    }
}

impl<T: RangeBound> SqlType for PgMultirange<T> {
    const LOGICAL: LogicalType = LogicalType::Pg(T::MULTI);
    fn to_bind(&self) -> Bind {
        bind(T::MULTI, multirange_text(self), self.clone())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        raw(row, index)?
            .map(|b| read_array(&b, index).map(Self))
            .transpose()
    }
    fn from_bind(b: &Bind) -> Option<Self> {
        typed(b, T::MULTI)
    }
}

impl<T: RangeBound> PgLiteral for Vec<PgRange<T>> {
    fn literal(text: &str) -> Option<Self> {
        literal_vec(text, ',')
    }
}

/// `Vec<PgRange<T>>` is a range-array column (`int4range[]`, `tstzrange[]`).
impl<T: RangeBound> SqlType for Vec<PgRange<T>> {
    const LOGICAL: LogicalType = LogicalType::Pg(PgKind::Array(&T::RANGE));
    fn to_bind(&self) -> Bind {
        let text = array_text(self.iter().map(range_text), ',');
        bind(PgKind::Array(&T::RANGE), text, self.clone())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        raw(row, index)?.map(|b| read_array(&b, index)).transpose()
    }
    fn from_bind(b: &Bind) -> Option<Self> {
        typed(b, PgKind::Array(&T::RANGE))
    }
}

/// Marks a `RETURNING` name as a multirange column.
pub const MULTIRANGE_MARK: &str = "\u{1}";

/// The name a `RETURNING` list uses for a column: marked when it is a multirange.
pub fn returning_name(name: &'static str, logical: LogicalType) -> &'static str {
    static NAMES: OnceMap<&str, String> = OnceMap::new();
    if !matches!(logical, LogicalType::Pg(k) if k.is_multirange()) {
        return name;
    }
    NAMES.get_or_insert_with(name, || format!("{MULTIRANGE_MARK}{name}"))
}

impl PgKind {
    /// Whether a value of this kind is a multirange, which sqlx cannot describe.
    #[must_use]
    pub const fn is_multirange(self) -> bool {
        matches!(
            self,
            Self::Int4Multirange
                | Self::Int8Multirange
                | Self::NumMultirange
                | Self::DateMultirange
                | Self::TsMultirange
                | Self::TstzMultirange
                | Self::CustomMultirange(_)
        )
    }
}

pg_array! {
    Point, PgKind::Point; Line, PgKind::Line; LSeg, PgKind::LSeg; Box2D, PgKind::Box;
    Path, PgKind::Path; Polygon, PgKind::Polygon; Circle, PgKind::Circle;
    PgInterval, PgKind::Interval; Inet, PgKind::Inet; Cidr, PgKind::Cidr;
    MacAddr, PgKind::MacAddr; Xml, PgKind::Xml;
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod tests {
    use super::*;

    #[test]
    fn bc_text_forms() {
        let d = NaiveDate::from_ymd_opt(0, 2, 29).unwrap();
        assert_eq!(date_text(&d), "0001-02-29 BC");
        assert_eq!(
            naive_text(&d.and_hms_opt(1, 2, 3).unwrap()),
            "0001-02-29 01:02:03.000000 BC"
        );
        assert_eq!(
            tz_text(&d.and_hms_opt(1, 2, 3).unwrap().and_utc()),
            "0001-02-29 01:02:03.000000+00 BC"
        );
        let ad = NaiveDate::from_ymd_opt(2024, 1, 2).unwrap();
        assert_eq!(date_text(&ad), "2024-01-02");
    }

    fn wire(entries: &[(&str, Option<&str>)]) -> Vec<u8> {
        let mut out = i32::try_from(entries.len()).unwrap().to_be_bytes().to_vec();
        for (key, value) in entries {
            out.extend(i32::try_from(key.len()).unwrap().to_be_bytes());
            out.extend(key.as_bytes());
            match value {
                Some(v) => {
                    out.extend(i32::try_from(v.len()).unwrap().to_be_bytes());
                    out.extend(v.as_bytes());
                }
                None => out.extend((-1_i32).to_be_bytes()),
            }
        }
        out
    }

    #[test]
    fn hstore_binary_reads_values_nulls_and_empties() {
        let bytes = wire(&[
            ("a", Some("1")),
            ("b", None),
            ("", Some("")),
            ("é", Some("ü")),
        ]);
        let mut cur = Cur::new(&bytes, 0, "hstore");
        let store = read_hstore(&mut cur).unwrap();
        assert_eq!(store.get("a"), Some("1"));
        assert_eq!(store.get("b"), None);
        assert!(store.0.contains_key("b"));
        assert_eq!(store.get(""), Some(""));
        assert_eq!(store.get("é"), Some("ü"));
        let empty = wire(&[]);
        assert_eq!(
            read_hstore(&mut Cur::new(&empty, 0, "hstore")).unwrap(),
            Hstore::new()
        );
    }

    #[test]
    fn hstore_binary_rejects_truncated_input() {
        let mut bytes = wire(&[("key", Some("value"))]);
        bytes.truncate(bytes.len() - 2);
        assert!(read_hstore(&mut Cur::new(&bytes, 0, "hstore")).is_err());
    }

    #[test]
    fn hstore_text_quotes_and_nulls() {
        let store = Hstore::new()
            .with("k\"q", "v\\b")
            .with_null("n")
            .with("sp ace", "a=>b");
        assert_eq!(
            hstore_text(&store),
            r#""k\"q"=>"v\\b","n"=>NULL,"sp ace"=>"a=>b""#
        );
        assert_eq!(hstore_text(&Hstore::new()), "");
    }
}

// ----- parsing text forms ---------------------------------------------------------

/// A text form that is not a value of the type: `"nonsense".parse::<Point>()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The type that was asked for (`point`, `inet`, ...).
    pub kind: &'static str,
    /// The text that was refused.
    pub input: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid input syntax for type {}: \"{}\"",
            self.kind, self.input
        )
    }
}

impl std::error::Error for ParseError {}

fn refused(kind: &'static str, input: &str) -> ParseError {
    ParseError {
        kind,
        input: input.to_owned(),
    }
}

/// `parse` that reads a blank string as no value, the way Rails reads `""` for a column.
///
/// ```
/// use loco_orm::pg::{parse_blank_as_none, Point};
/// assert_eq!(parse_blank_as_none::<Point>("  ").unwrap(), None);
/// assert_eq!(parse_blank_as_none::<Point>("1,2").unwrap(), Some(Point::new(1.0, 2.0)));
/// ```
pub fn parse_blank_as_none<T: std::str::FromStr<Err = ParseError>>(
    s: &str,
) -> std::result::Result<Option<T>, ParseError> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        s.parse().map(Some)
    }
}

/// Every number in a geometric literal, whichever brackets surround it (`(1,2)`, `[(1,2)]`,
/// `{1,2,3}`, `<(1,2),3>`, `1,2`).
fn numbers(kind: &'static str, s: &str) -> std::result::Result<Vec<f64>, ParseError> {
    let body = s.trim();
    if body.is_empty() {
        return Err(refused(kind, s));
    }
    body.split(|c: char| {
        matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',') || c.is_whitespace()
    })
    .filter(|t| !t.is_empty())
    .map(|t| {
        t.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| refused(kind, s))
    })
    .collect()
}

fn pairs(kind: &'static str, s: &str) -> std::result::Result<Vec<Point>, ParseError> {
    let n = numbers(kind, s)?;
    if n.is_empty() || n.len() % 2 != 0 {
        return Err(refused(kind, s));
    }
    Ok(n.chunks(2).map(|p| Point::new(p[0], p[1])).collect())
}

impl std::str::FromStr for Point {
    type Err = ParseError;
    /// `(1,2)`, `1,2` or `[1,2]`.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        match numbers("point", s)?.as_slice() {
            [x, y] => Ok(Self::new(*x, *y)),
            _ => Err(refused("point", s)),
        }
    }
}

impl Point {
    /// Rails' `OID::Point#cast` over a value of any shape: a string (`"(1, 2)"`, blank is `None`), an
    /// `[x, y]` array, or an `{x:, y:}` hash.
    pub fn cast(value: &serde_json::Value) -> std::result::Result<Option<Self>, ParseError> {
        use serde_json::Value;
        let number = |v: Option<&Value>| match v {
            Some(Value::String(t)) => t.trim().parse::<f64>().ok(),
            Some(other) => other.as_f64(),
            None => None,
        };
        let refuse = || refused("point", &value.to_string());
        match value {
            Value::Null => Ok(None),
            Value::String(text) => parse_blank_as_none(text),
            Value::Array(items) => match items.as_slice() {
                [x, y] => match (number(Some(x)), number(Some(y))) {
                    (Some(x), Some(y)) => Ok(Some(Self::new(x, y))),
                    _ => Err(refuse()),
                },
                _ => Err(refuse()),
            },
            Value::Object(map) => match (number(map.get("x")), number(map.get("y"))) {
                (Some(x), Some(y)) => Ok(Some(Self::new(x, y))),
                _ => Err(refuse()),
            },
            _ => Err(refuse()),
        }
    }
}

impl From<(f64, f64)> for Point {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

impl From<[f64; 2]> for Point {
    fn from([x, y]: [f64; 2]) -> Self {
        Self::new(x, y)
    }
}

impl Line {
    /// The line through two points, as PostgreSQL builds it (`[(0,0),(1,1)]` is `{1,-1,0}`).
    #[allow(clippy::float_cmp, reason = "exact coordinate comparison")]
    #[allow(
        clippy::suboptimal_flops,
        reason = "plain arithmetic matches the PostgreSQL text bit for bit"
    )]
    pub fn through(p: Point, q: Point) -> std::result::Result<Self, ParseError> {
        if p == q {
            return Err(refused("line", &format!("[{p},{q}]")));
        }
        Ok(if p.x == q.x {
            Self {
                a: -1.0,
                b: 0.0,
                c: p.x,
            }
        } else if p.y == q.y {
            Self {
                a: 0.0,
                b: -1.0,
                c: p.y,
            }
        } else {
            let m = (q.y - p.y) / (q.x - p.x);
            Self {
                a: m,
                b: -1.0,
                c: p.y - m * p.x,
            }
        })
    }
}

impl std::str::FromStr for Line {
    type Err = ParseError;
    /// `{a,b,c}`, or two points (`[(0,0),(1,1)]`, `(0,0),(1,1)`, `0,0,1,1`).
    #[allow(
        clippy::many_single_char_names,
        reason = "follow the algorithm's names"
    )]
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        let n = numbers("line", s)?;
        match (s.trim_start().starts_with('{'), n.as_slice()) {
            (true, [a, b, c]) if *a != 0.0 || *b != 0.0 => Ok(Self {
                a: *a,
                b: *b,
                c: *c,
            }),
            (false, [x1, y1, x2, y2]) => Self::through(Point::new(*x1, *y1), Point::new(*x2, *y2))
                .map_err(|_| refused("line", s)),
            _ => Err(refused("line", s)),
        }
    }
}

impl std::str::FromStr for LSeg {
    type Err = ParseError;
    /// `[(1,2),(3,4)]`, `((1,2),(3,4))`, `(1,2),(3,4)` or `1,2,3,4`.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        match pairs("lseg", s)?.as_slice() {
            [start, end] => Ok(Self {
                start: *start,
                end: *end,
            }),
            _ => Err(refused("lseg", s)),
        }
    }
}

impl Box2D {
    /// The box with two opposite corners, kept as PostgreSQL keeps it: upper right, lower left.
    #[must_use]
    pub const fn from_corners(p: Point, q: Point) -> Self {
        Self {
            upper_right: Point::new(p.x.max(q.x), p.y.max(q.y)),
            lower_left: Point::new(p.x.min(q.x), p.y.min(q.y)),
        }
    }
}

impl std::str::FromStr for Box2D {
    type Err = ParseError;
    /// Two opposite corners in any order: `(1,2),(3,4)`, `((1,2),(3,4))` or `1,2,3,4`.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        match pairs("box", s)?.as_slice() {
            [p, q] => Ok(Self::from_corners(*p, *q)),
            _ => Err(refused("box", s)),
        }
    }
}

impl std::str::FromStr for Path {
    type Err = ParseError;
    /// `[(1,2),(3,4)]` is open; `((1,2),(3,4))`, `(1,2),(3,4)` and `1,2,3,4` are closed.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        Ok(Self {
            closed: !s.trim_start().starts_with('['),
            points: pairs("path", s)?,
        })
    }
}

impl std::str::FromStr for Polygon {
    type Err = ParseError;
    /// `((1,2),(3,4),(5,6))`, `(1,2),(3,4),(5,6)` or `1,2,3,4,5,6`.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        Ok(Self {
            points: pairs("polygon", s)?,
        })
    }
}

impl std::str::FromStr for Circle {
    type Err = ParseError;
    /// `<(1,2),3>`, `((1,2),3)`, `(1,2),3` or `1,2,3`; the radius cannot be negative.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        match numbers("circle", s)?.as_slice() {
            [x, y, r] if *r >= 0.0 => Ok(Self {
                center: Point::new(*x, *y),
                radius: *r,
            }),
            _ => Err(refused("circle", s)),
        }
    }
}

fn parse_addr(kind: &'static str, s: &str) -> std::result::Result<(IpAddr, u8, bool), ParseError> {
    let (host, mask) = match s.trim().split_once('/') {
        Some((h, m)) => (h, Some(m)),
        None => (s.trim(), None),
    };
    let addr: IpAddr = host.parse().map_err(|_| refused(kind, s))?;
    let max = if addr.is_ipv4() { 32 } else { 128 };
    let prefix = match mask {
        Some(m) => m
            .parse::<u8>()
            .ok()
            .filter(|p| *p <= max)
            .ok_or_else(|| refused(kind, s))?,
        None => max,
    };
    Ok((addr, prefix, mask.is_some()))
}

/// `addr` with every bit past `prefix` cleared.
fn masked(addr: IpAddr, prefix: u8) -> IpAddr {
    match addr {
        IpAddr::V4(a) => {
            let bits = u32::from(a);
            let keep = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
            IpAddr::V4(Ipv4Addr::from(bits & keep))
        }
        IpAddr::V6(a) => {
            let bits = u128::from(a);
            let keep = u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0);
            IpAddr::V6(Ipv6Addr::from(bits & keep))
        }
    }
}

impl std::str::FromStr for Inet {
    type Err = ParseError;
    /// `192.168.0.1`, `192.168.0.1/24` or an IPv6 address, with or without `/n`.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        let (addr, prefix, _) = parse_addr("inet", s)?;
        Ok(Self { addr, prefix })
    }
}

impl From<IpAddr> for Inet {
    /// A host address (`/32` or `/128`).
    fn from(addr: IpAddr) -> Self {
        Self::host(addr)
    }
}

impl Cidr {
    /// The network of `addr` under `prefix`: host bits are cleared (`192.168.1.7/24` is
    /// `192.168.1.0/24`), the way Ruby's `IPAddr` masks a network.
    #[must_use]
    pub fn masked(addr: IpAddr, prefix: u8) -> Self {
        let prefix = prefix.min(if addr.is_ipv4() { 32 } else { 128 });
        Self {
            addr: masked(addr, prefix),
            prefix,
        }
    }
}

impl std::str::FromStr for Cidr {
    type Err = ParseError;
    /// `192.168.0.0/24`. PostgreSQL refuses host bits past the mask, so does this.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        let (addr, prefix, _) = parse_addr("cidr", s)?;
        if masked(addr, prefix) != addr {
            return Err(refused("cidr", s));
        }
        Ok(Self { addr, prefix })
    }
}

impl From<IpAddr> for Cidr {
    /// The host network (`/32` or `/128`).
    fn from(addr: IpAddr) -> Self {
        let Inet { addr, prefix } = Inet::host(addr);
        Self { addr, prefix }
    }
}

impl std::str::FromStr for MacAddr {
    type Err = ParseError;
    /// `08:00:2b:01:02:03`, `08-00-2b-01-02-03`, `0800.2b01.0203` or `08002b010203`, in either
    /// case, so `08:00:2B:01:02:03` is the same address.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        let hex: String = s
            .trim()
            .chars()
            .filter(|c| !matches!(c, ':' | '-' | '.'))
            .collect();
        if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(refused("macaddr", s));
        }
        let mut bytes = [0u8; 6];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
                .map_err(|_| refused("macaddr", s))?;
        }
        Ok(Self(bytes))
    }
}

impl std::str::FromStr for BitString {
    type Err = ParseError;
    /// `0101`, or hex as `0xF` / `xF` (four bits a digit). Anything else is refused here
    /// rather than by the server.
    fn from_str(s: &str) -> std::result::Result<Self, ParseError> {
        let t = s.trim();
        let hex = t
            .strip_prefix("0x")
            .or_else(|| t.strip_prefix("0X"))
            .or_else(|| t.strip_prefix('x'))
            .or_else(|| t.strip_prefix('X'));
        let bits = if let Some(hex) = hex {
            let mut out = Vec::with_capacity(hex.len() * 4);
            for c in hex.chars() {
                let d = c.to_digit(16).ok_or_else(|| refused("bit string", s))?;
                out.extend((0..4).rev().map(|k| (d >> k) & 1 == 1));
            }
            out
        } else {
            Self::parse(t).ok_or_else(|| refused("bit string", s))?.0
        };
        Ok(Self(bits))
    }
}
