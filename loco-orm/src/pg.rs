//! PostgreSQL value types (D960): ranges, `hstore`, geometric types, `money`, network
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

use chrono::{Duration, NaiveDate, NaiveDateTime};

use crate::driver::Row;
use crate::error::{Error, Result};
use crate::types::{Bind, Date, Decimal, Held, LogicalType, SqlType, Timestamp};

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
    Hstore,
    Point,
    Line,
    LSeg,
    Box,
    Path,
    Polygon,
    Circle,
    Money,
    Interval,
    Inet,
    Cidr,
    MacAddr,
    Date,
    Timestamp,
    Timestamptz,
    /// A `bit(n)` or `bit varying(n)` value (D794). Both are sent as `varbit`, so a value whose
    /// length is not the column's `n` is refused by the server, as Rails' `StatementInvalid`.
    Bit,
    /// An array of the kind (`point[]`, `inet[]`); the geometric, network and interval kinds.
    Array(&'static PgKind),
}

impl PgKind {
    /// The cast a text bind of this kind is sent under.
    #[must_use]
    pub const fn cast(self) -> &'static str {
        match self {
            Self::Int4Range => "int4range",
            Self::Int8Range => "int8range",
            Self::NumRange => "numrange",
            Self::DateRange => "daterange",
            Self::TsRange => "tsrange",
            Self::TstzRange => "tstzrange",
            Self::Hstore => "hstore",
            Self::Bit => "varbit",
            Self::Point => "point",
            Self::Line => "line",
            Self::LSeg => "lseg",
            Self::Box => "box",
            Self::Path => "path",
            Self::Polygon => "polygon",
            Self::Circle => "circle",
            // Sent as `CAST(CAST($n AS numeric) AS money)`: `money` parses text by `lc_monetary`.
            Self::Money => "money",
            Self::Interval => "interval",
            Self::Inet => "inet",
            Self::Cidr => "cidr",
            Self::MacAddr => "macaddr",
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
                _ => "text[]",
            },
        }
    }
}

impl PgKind {
    /// The name `Error::Unsupported` reports for this kind on SQLite.
    #[must_use]
    pub const fn feature(self) -> &'static str {
        match self {
            Self::Int4Range
            | Self::Int8Range
            | Self::NumRange
            | Self::DateRange
            | Self::TsRange
            | Self::TstzRange => "range columns",
            Self::Hstore => "hstore columns",
            Self::Point
            | Self::Line
            | Self::LSeg
            | Self::Box
            | Self::Path
            | Self::Polygon
            | Self::Circle => "geometric columns",
            Self::Money => "money columns",
            Self::Interval => "interval columns",
            Self::Inet | Self::Cidr | Self::MacAddr => "network address columns",
            Self::Bit => "bit string columns",
            Self::Date | Self::Timestamp | Self::Timestamptz => "infinite dates",
            Self::Array(inner) => inner.feature(),
        }
    }

    /// Whether a reflected `information_schema` type name is this kind's column.
    #[must_use]
    pub fn reflects(self, ty: &str) -> bool {
        let want = match self {
            Self::Array(_) => "ARRAY",
            Self::Date => "date",
            Self::Timestamp => "timestamp without time zone",
            Self::Timestamptz => "timestamp with time zone",
            Self::Money => "money",
            Self::Interval => "interval",
            Self::Inet => "inet",
            Self::Cidr => "cidr",
            Self::MacAddr => "macaddr",
            Self::Bit => return ty == "bit" || ty == "bit varying",
            Self::Point => "point",
            Self::Line => "line",
            Self::LSeg => "lseg",
            Self::Box => "box",
            Self::Path => "path",
            Self::Polygon => "polygon",
            Self::Circle => "circle",
            // Ranges and hstore are extension or non-base types.
            _ => return ty == "user-defined" || ty == self.cast(),
        };
        ty == want
    }
}

fn bind(kind: PgKind, text: String, value: impl Send + Sync + 'static) -> Bind {
    Bind::Pg(kind, Held::new(text, value))
}

fn typed<T: 'static>(bind: &Bind, want: PgKind) -> Option<T>
where
    T: Clone,
{
    match bind {
        Bind::Pg(kind, held) if *kind == want => held.get::<T>().cloned(),
        _ => None,
    }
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
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn i32(&mut self) -> Result<i32> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn f64(&mut self) -> Result<f64> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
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
    ($t:ty, $kind:expr, $what:literal, |$text:ident| $fmt:expr, |$cur:ident| $parse:expr) => {
        impl PgElem for $t {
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
                let Some(bytes) = raw(row, index)? else {
                    return Ok(None);
                };
                Ok(Some(<$t as PgElem>::read(&bytes, index)?))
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
    let mut out = Vec::new();
    for _ in 0..len {
        let n = cur.i32()?;
        let n = usize::try_from(n).map_err(|_| bad(index, "array with a null element"))?;
        out.push(T::read(cur.take(n)?, index)?);
    }
    cur.done()?;
    Ok(out)
}

/// `{"a","b"}`: an array literal of the elements' text, quoted.
fn array_text(items: impl IntoIterator<Item = String>) -> String {
    let mut out = String::from("{");
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        for c in item.chars() {
            if c == '"' || c == '\\' {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
    }
    out.push('}');
    out
}

/// `Vec<T>` of a value type is an array column (`point[]`, `inet[]`).
macro_rules! pg_array {
    ($($t:ty, $kind:expr;)+) => {$(
        impl SqlType for Vec<$t> {
            const LOGICAL: LogicalType = LogicalType::Pg(PgKind::Array(&$kind));
            fn to_bind(&self) -> Bind {
                // `box[]` separates its elements with `;`, the others with `,`; quoting each
                // element and joining with `,` is read by both because the quotes delimit.
                let text = array_text(self.iter().map(|v| match v.to_bind() {
                    Bind::Pg(_, held) => held.message().to_owned(),
                    _ => String::new(),
                }));
                Bind::Pg(
                    PgKind::Array(&$kind),
                    Held::new(text, self.clone()),
                )
            }
            fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
                let Some(bytes) = raw(row, index)? else {
                    return Ok(None);
                };
                Ok(Some(read_array::<$t>(&bytes, index)?))
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                typed(bind, PgKind::Array(&$kind))
            }
        }
    )+};
}

// ----- geometric types -------------------------------------------------------------------

/// A `point`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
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

pg_type!(Point, PgKind::Point, "point", |v| v.to_string(), |c| {
    Point::read(&mut c)
});
pg_type!(
    Line,
    PgKind::Line,
    "line",
    |v| format!("{{{},{},{}}}", v.a, v.b, v.c),
    |c| Ok::<_, Error>(Line {
        a: c.f64()?,
        b: c.f64()?,
        c: c.f64()?
    })
);
pg_type!(
    LSeg,
    PgKind::LSeg,
    "lseg",
    |v| format!("[{},{}]", v.start, v.end),
    |c| Ok::<_, Error>(LSeg {
        start: Point::read(&mut c)?,
        end: Point::read(&mut c)?
    })
);
pg_type!(
    Box2D,
    PgKind::Box,
    "box",
    |v| format!("{},{}", v.upper_right, v.lower_left),
    |c| Ok::<_, Error>(Box2D {
        upper_right: Point::read(&mut c)?,
        lower_left: Point::read(&mut c)?
    })
);
pg_type!(
    Path,
    PgKind::Path,
    "path",
    |v| if v.closed {
        format!("({})", points(&v.points))
    } else {
        format!("[{}]", points(&v.points))
    },
    |c| {
        let closed = c.u8()? != 0;
        Ok::<_, Error>(Path {
            closed,
            points: read_points(&mut c)?,
        })
    }
);
pg_type!(
    Polygon,
    PgKind::Polygon,
    "polygon",
    |v| format!("({})", points(&v.points)),
    |c| Ok::<_, Error>(Polygon {
        points: read_points(&mut c)?
    })
);
pg_type!(
    Circle,
    PgKind::Circle,
    "circle",
    |v| format!("<{},{}>", v.center, v.radius),
    |c| Ok::<_, Error>(Circle {
        center: Point::read(&mut c)?,
        radius: c.f64()?
    })
);

// ----- money -----------------------------------------------------------------------------

/// A `money` amount. PostgreSQL stores whole cents; the fractional digits are the database's
/// `lc_monetary` (two for the usual locales).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Money(pub Decimal);

pg_type!(Money, PgKind::Money, "money", |v| v.0.to_string(), |c| {
    let b = c.take(8)?;
    let cents = i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    Ok::<_, Error>(Money(Decimal::new(cents, 2)))
});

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
    /// The sum of two intervals, part by part.
    #[must_use]
    pub const fn plus(self, other: Self) -> Self {
        Self::new(
            self.months + other.months,
            self.days + other.days,
            self.micros + other.micros,
        )
    }
    /// The microsecond part as a `chrono::Duration`.
    #[must_use]
    pub fn time(self) -> Duration {
        Duration::microseconds(self.micros)
    }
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
    |c| {
        let b = c.take(8)?;
        let micros = i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let days = c.i32()?;
        let months = c.i32()?;
        Ok::<_, Error>(PgInterval {
            months,
            days,
            micros,
        })
    }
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

pg_type!(Inet, PgKind::Inet, "inet", |v| v.to_string(), |c| read_net(
    &mut c
)
.map(|(addr, prefix)| Inet { addr, prefix }));
pg_type!(Cidr, PgKind::Cidr, "cidr", |v| v.to_string(), |c| read_net(
    &mut c
)
.map(|(addr, prefix)| Cidr { addr, prefix }));
pg_type!(
    MacAddr,
    PgKind::MacAddr,
    "macaddr",
    |v| v.to_string(),
    |c| {
        let b = c.take(6)?;
        Ok::<_, Error>(MacAddr([b[0], b[1], b[2], b[3], b[4], b[5]]))
    }
);

// ----- bit strings -----------------------------------------------------------------------

/// A `bit(n)` or `bit varying(n)` value: a string of `0` and `1` (D794). `t.bit(..)` and
/// `t.bit_varying(..)` declare the column and `.limit(n)` its length.
///
/// ```
/// # use loco_orm::pg::BitString;
/// let bits: BitString = "0xF".parse().unwrap();
/// assert_eq!(bits.to_string(), "1111");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BitString(String);

impl BitString {
    /// The bits, as `0` and `1` characters.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The number of bits.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no bits.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for BitString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pg_type!(BitString, PgKind::Bit, "bit string", |v| v.0.clone(), |c| {
    let nbits = c.i32()?;
    let nbits = usize::try_from(nbits).map_err(|_| bad(c.index, c.what))?;
    let bytes = c.take(nbits.div_ceil(8))?;
    let mut out = String::with_capacity(nbits);
    for i in 0..nbits {
        let set = bytes[i / 8] & (0x80 >> (i % 8)) != 0;
        out.push(if set { '1' } else { '0' });
    }
    Ok::<_, Error>(BitString(out))
});

// ----- hstore ----------------------------------------------------------------------------

/// An `hstore`: text keys, each with a text value or `NULL`. The `hstore` extension must be
/// enabled (`enable_extension`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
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

pg_type!(Hstore, PgKind::Hstore, "hstore", |v| hstore_text(v), |c| {
    read_hstore(&mut c)
});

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
}

impl<T> From<T> for Infinitable<T> {
    fn from(value: T) -> Self {
        Self::Finite(value)
    }
}

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(NaiveDate::MIN)
}

fn date_text(d: &Date) -> String {
    d.format("%Y-%m-%d").to_string()
}
fn naive_text(d: &NaiveDateTime) -> String {
    d.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}
fn tz_text(d: &Timestamp) -> String {
    d.format("%Y-%m-%d %H:%M:%S%.6f+00").to_string()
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
            |v| match v {
                Infinitable::NegInfinity => "-infinity".to_owned(),
                Infinitable::Infinity => "infinity".to_owned(),
                Infinitable::Finite(x) => $fmt(x),
            },
            |$c| $read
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

fn read_micros(c: &mut Cur<'_>) -> Result<i64> {
    let b = c.take(8)?;
    Ok(i64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

infinitable!(
    NaiveDateTime,
    PgKind::Timestamp,
    "timestamp",
    naive_text,
    |c| {
        match read_micros(&mut c)? {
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
        match read_micros(&mut c)? {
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
    /// The bound as PostgreSQL text.
    fn text(&self) -> String;
    /// A bound from its binary form.
    fn read(bytes: &[u8], index: usize) -> Result<Self>;
}

fn fixed<const N: usize>(bytes: &[u8], index: usize, what: &str) -> Result<[u8; N]> {
    bytes.try_into().map_err(|_| bad(index, what))
}

impl RangeBound for i32 {
    const RANGE: PgKind = PgKind::Int4Range;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        Ok(Self::from_be_bytes(fixed(bytes, index, "int4range")?))
    }
}
impl RangeBound for i64 {
    const RANGE: PgKind = PgKind::Int8Range;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        Ok(Self::from_be_bytes(fixed(bytes, index, "int8range")?))
    }
}
impl RangeBound for Date {
    const RANGE: PgKind = PgKind::DateRange;
    fn text(&self) -> String {
        date_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_date(i32::from_be_bytes(fixed(bytes, index, "daterange")?))
            .ok_or_else(|| bad(index, "daterange"))
    }
}
impl RangeBound for NaiveDateTime {
    const RANGE: PgKind = PgKind::TsRange;
    fn text(&self) -> String {
        naive_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_naive(i64::from_be_bytes(fixed(bytes, index, "tsrange")?))
            .ok_or_else(|| bad(index, "tsrange"))
    }
}
impl RangeBound for Timestamp {
    const RANGE: PgKind = PgKind::TstzRange;
    fn text(&self) -> String {
        tz_text(self)
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        pg_tz(i64::from_be_bytes(fixed(bytes, index, "tstzrange")?))
            .ok_or_else(|| bad(index, "tstzrange"))
    }
}
impl RangeBound for Decimal {
    const RANGE: PgKind = PgKind::NumRange;
    fn text(&self) -> String {
        self.to_string()
    }
    fn read(bytes: &[u8], index: usize) -> Result<Self> {
        numeric(bytes, index)
    }
}

/// A binary `numeric` as a [`Decimal`].
fn numeric(bytes: &[u8], index: usize) -> Result<Decimal> {
    let mut c = Cur::new(bytes, index, "numrange");
    let ndigits = usize::try_from(i16::from_be_bytes(fixed(c.take(2)?, index, "numrange")?))
        .map_err(|_| bad(index, "numrange"))?;
    let weight = i32::from(i16::from_be_bytes(fixed(c.take(2)?, index, "numrange")?));
    let sign = u16::from_be_bytes(fixed(c.take(2)?, index, "numrange")?);
    let dscale = usize::try_from(i16::from_be_bytes(fixed(c.take(2)?, index, "numrange")?))
        .map_err(|_| bad(index, "numrange"))?;
    if sign == 0xC000 {
        return Err(Error::decode(index, "a NaN numeric is not a Decimal"));
    }
    let mut digits = Vec::with_capacity(ndigits);
    for _ in 0..ndigits {
        digits.push(i16::from_be_bytes(fixed(c.take(2)?, index, "numrange")?));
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

fn bound_text(out: &mut String, text: &str) {
    quoted(out, text);
}

fn range_text<T: RangeBound>(range: &PgRange<T>) -> String {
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
        bound_text(&mut out, &v.text());
    }
    out.push(',');
    if let Bound::Included(v) | Bound::Excluded(v) = upper {
        bound_text(&mut out, &v.text());
    }
    out.push(if matches!(upper, Bound::Included(_)) {
        ']'
    } else {
        ')'
    });
    out
}

impl<T: RangeBound> SqlType for PgRange<T> {
    const LOGICAL: LogicalType = LogicalType::Pg(T::RANGE);
    fn to_bind(&self) -> Bind {
        bind(T::RANGE, range_text(self), self.clone())
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        let Some(bytes) = raw(row, index)? else {
            return Ok(None);
        };
        let mut c = Cur::new(&bytes, index, "range");
        let flags = c.u8()?;
        if flags & 0x01 != 0 {
            c.done()?;
            return Ok(Some(Self::Empty));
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
        Ok(Some(Self::Bounded { lower, upper }))
    }
    fn from_bind(b: &Bind) -> Option<Self> {
        typed(b, T::RANGE)
    }
}

// ----- what a column of these types takes ------------------------------------------------

pg_array! {
    Point, PgKind::Point; Line, PgKind::Line; LSeg, PgKind::LSeg; Box2D, PgKind::Box;
    Path, PgKind::Path; Polygon, PgKind::Polygon; Circle, PgKind::Circle;
    PgInterval, PgKind::Interval; Inet, PgKind::Inet; Cidr, PgKind::Cidr;
    MacAddr, PgKind::MacAddr;
}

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
    [] Money; [] PgInterval; [] Inet; [] Cidr; [] MacAddr; [] Hstore; [] BitString;
    [T: RangeBound] PgRange<T>;
    [T] Infinitable<T>;
}

// ----- operators -------------------------------------------------------------------------

use crate::ast::{BinOp, Node};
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

#[cfg(test)]
mod tests {
    use super::*;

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

// ----- parsing text forms (D792) ---------------------------------------------------------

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
///
/// # Errors
/// The text is not blank and not a value of `T`.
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
    ///
    /// # Errors
    /// The points are the same point.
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
    pub fn from_corners(p: Point, q: Point) -> Self {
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
            let mut out = String::with_capacity(hex.len() * 4);
            for c in hex.chars() {
                let d = c.to_digit(16).ok_or_else(|| refused("bit string", s))?;
                out.push_str(&format!("{d:04b}"));
            }
            out
        } else if t.chars().all(|c| matches!(c, '0' | '1')) {
            t.to_owned()
        } else {
            return Err(refused("bit string", s));
        };
        Ok(Self(bits))
    }
}
