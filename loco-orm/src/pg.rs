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
    Xml,
    /// A user-defined composite type, by name (`CREATE TYPE name AS (..)`).
    Composite(&'static str),
    Date,
    Timestamp,
    Timestamptz,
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
            Self::Xml => "xml",
            Self::Composite(name) => name,
            Self::Date => "date",
            Self::Timestamp => "timestamp",
            Self::Timestamptz => "timestamptz",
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
            Self::Xml => "xml columns",
            Self::Composite(_) => "composite columns",
            Self::Inet | Self::Cidr | Self::MacAddr => "network address columns",
            Self::Date | Self::Timestamp | Self::Timestamptz => "infinite dates",
        }
    }

    /// Whether a reflected `information_schema` type name is this kind's column.
    #[must_use]
    pub fn reflects(self, ty: &str) -> bool {
        let want = match self {
            Self::Date => "date",
            Self::Timestamp => "timestamp without time zone",
            Self::Timestamptz => "timestamp with time zone",
            Self::Money => "money",
            Self::Interval => "interval",
            Self::Inet => "inet",
            Self::Cidr => "cidr",
            Self::MacAddr => "macaddr",
            Self::Xml => "xml",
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

macro_rules! pg_type {
    ($t:ty, $kind:expr, $what:literal, |$text:ident| $fmt:expr, |$cur:ident| $parse:expr) => {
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
                let mut $cur = Cur::new(&bytes, index, $what);
                let value: Self = $parse?;
                $cur.done()?;
                Ok(Some(value))
            }
            fn from_bind(bind: &Bind) -> Option<Self> {
                typed(bind, $kind)
            }
        }
    };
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

// ----- xml --------------------------------------------------------------------------------

/// An `xml` value: the document text, as `xml_in` accepts and `xml_out` returns it. PostgreSQL
/// checks that it is well formed on write.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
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

pg_type!(Xml, PgKind::Xml, "xml", |v| v.0.clone(), |c| {
    let len = c.bytes.len();
    text_of(&mut c, len).map(Xml)
});

// ----- composite types -------------------------------------------------------------------

/// How a value is stored in a column of a user-defined composite type (`CREATE TYPE full_address
/// AS (city varchar(90), street varchar(90))`), Rails' `type_map.register_type "full_address"`.
pub trait CompositeType: Send + Sync + 'static {
    /// The type's name as the database knows it; the bind is sent under a cast to it.
    const NAME: &'static str;
    /// The Rust value the column holds.
    type Value: Clone + Send + Sync + 'static;
    /// The composite literal for a value, as the database parses it: `(Paris,"Rue Basse")`.
    fn dump(value: &Self::Value) -> String;
    /// The value for the fields of a row of this type, text fields as UTF-8 text.
    ///
    /// # Errors
    /// A message when the fields are not a value of this type.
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
        bind(PgKind::Composite(C::NAME), C::dump(&self.0), self.0.clone())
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
        typed::<C::Value>(b, PgKind::Composite(C::NAME)).map(Self)
    }
}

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
    [] Money; [] PgInterval; [] Inet; [] Cidr; [] MacAddr; [] Hstore; [] Xml;
    [T: RangeBound] PgRange<T>;
    [C: CompositeType] Composite<C>;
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
