# PostgreSQL value types and operators

Ranges, hstore, geometric and network values, arrays, JSON documents, full-text search, money, intervals and the other PostgreSQL-only types, with the SQLite behaviour where there is one.

Section numbers run across the topic pages; [the index](index.md#numbered-sections) finds the page of a number.

**Contents**

- [30. Array columns (PostgreSQL)](#30-array-columns-postgresql)
- [35. JSON containment (PostgreSQL)](#35-json-containment-postgresql)
- [182. hstore arrays, citext and bit strings](#182-hstore-arrays-citext-and-bit-strings)
- [185. Geometric and network values, text forms and arrays](#185-geometric-and-network-values-text-forms-and-arrays)
- [186. Bit strings: text forms and the dump](#186-bit-strings-text-forms-and-the-dump)
- [199. Range functions and set operators](#199-range-functions-and-set-operators)
- [201. PostgreSQL value types](#201-postgresql-value-types)
- [205. Read a JSON key](#205-read-a-json-key)
- [206. PostgreSQL intervals](#206-postgresql-intervals)
- [207. Schema-qualified enum types](#207-schema-qualified-enum-types)
- [210. Infinity and BC dates](#210-infinity-and-bc-dates)
- [211. Money sums and defaults](#211-money-sums-and-defaults)
- [212. Serial and identity columns](#212-serial-and-identity-columns)
- [215. hstore keys and edits](#215-hstore-keys-and-edits)
- [217. PostgreSQL extensions](#217-postgresql-extensions)
- [218. PostgreSQL foreign tables](#218-postgresql-foreign-tables)
- [219. PostgreSQL enum type DDL](#219-postgresql-enum-type-ddl)
- [221. Geometric operators, NULLs and reflecting PostgreSQL types](#221-geometric-operators-nulls-and-reflecting-postgresql-types)
- [222. A JSON column that may hold invalid text, `LenientJson`](#222-a-json-column-that-may-hold-invalid-text-lenientjson)
- [224. `ltree` columns and collation in the schema dump](#224-ltree-columns-and-collation-in-the-schema-dump)
- [226. Typed JSON reads, trimming, pinned values, raw conditions](#226-typed-json-reads-trimming-pinned-values-raw-conditions)
- [227. Aliased correlated subqueries, hstore edits, portable raw text](#227-aliased-correlated-subqueries-hstore-edits-portable-raw-text)
- [228. Full-text documents and advisory locks](#228-full-text-documents-and-advisory-locks)
- [236. A JSON array column, `Vec<Json<T>>`](#236-a-json-array-column-vecjsont)
- [320. Listings: ranges, exclusion constraints, geometry and saved searches](#320-listings-ranges-exclusion-constraints-geometry-and-saved-searches)
- [321. Full-text extras: tsquery columns and operators](#321-full-text-extras-tsquery-columns-and-operators)
- [322. Network addresses: `inet`, `cidr`, `macaddr`](#322-network-addresses-inet-cidr-macaddr)
- [323. Interval arithmetic](#323-interval-arithmetic)
- [324. Money arithmetic](#324-money-arithmetic)
- [325. Bit-string operators](#325-bit-string-operators)
- [326. Geometry functions and relations](#326-geometry-functions-and-relations)
- [327. xml queries](#327-xml-queries)
- [328. Multiranges](#328-multiranges)
- [329. Range arrays and range value fidelity](#329-range-arrays-and-range-value-fidelity)
- [400. Typed full-text search](#400-typed-full-text-search)
- [402. Money: Decimal columns, rounding modes, FX tables](#402-money-decimal-columns-rounding-modes-fx-tables)
- [414. Typed operator traits in the prelude](#414-typed-operator-traits-in-the-prelude)
- [422. `hstore` columns: stores, arrays and store accessors](#422-hstore-columns-stores-arrays-and-store-accessors)
- [423. Geometric columns read as Rails reads them](#423-geometric-columns-read-as-rails-reads-them)
- [424. Hstore values cast, serialize and take a coder](#424-hstore-values-cast-serialize-and-take-a-coder)
- [425. Range columns read and write as Rails' do](#425-range-columns-read-and-write-as-rails-do)
- [428. Range text and time zones](#428-range-text-and-time-zones)
- [433. Timestamp, datetime and decimal arrays](#433-timestamp-datetime-and-decimal-arrays)
- [434. Arrays with NULL elements](#434-arrays-with-null-elements)
- [435. Two-dimensional arrays](#435-two-dimensional-arrays)
- [436. Native PostgreSQL enums](#436-native-postgresql-enums)
- [456. The other PostgreSQL operator traits](#456-the-other-postgresql-operator-traits)
- [501. Infinity strings](#501-infinity-strings)
- [502. Money casts, network dirty tracking](#502-money-casts-network-dirty-tracking)
- [503. PostgreSQL index operator classes](#503-postgresql-index-operator-classes)
- [512. Editing an array column](#512-editing-an-array-column)
- [515. `tsvector` and domain columns](#515-tsvector-and-domain-columns)

## 30. Array columns (PostgreSQL)

A field of type `Vec<T>` is a PostgreSQL array column. `T` is `bool`, `i16`, `i32`,
`i64`, `f32`, `f64`, `Decimal`, `String`, `Uuid`, `Date`, `Time`, `NaiveDateTime`, `Timestamp`,
`serde_json::Value`, `Json<T>` or `Vec<u8>` (`Vec<u8>` alone is not an array: it is bytes), and
`Option<Vec<T>>` is a nullable one. In a migration the column is
`t.array("tags", |e| { e.text(); })`; the element takes a length or a precision
(`e.string().limit(10)`, `e.timestamp().precision(3)`), and the column's other options follow the call. An existing column may hold another width, as with single
values: `Vec<f32>` reads `double precision[]`, `Vec<i32>` and `Vec<i64>` read narrower integer
arrays, and `Vec<Timestamp>` reads `timestamp[]`.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "q_tagged")]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub name: String,
    pub tags: Vec<String>,          // text[]
    pub scores: Vec<i32>,           // integer[]
    pub marks: Option<Vec<i64>>,    // bigint[], nullable
}
```

The `Array` trait gives an array expression four operators:

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "q_tagged")]
# pub struct Tagged {
#     pub id: Id<Tagged>,
#     pub name: String,
#     pub tags: Vec<String>,
#     pub scores: Vec<i32>,
#     pub marks: Option<Vec<i64>>,
# }
# async fn guide_arrays(db: &Db) -> Result<()> {
let mug = Tagged::new()
    .set(Tagged::name, "mug")
    .set(Tagged::tags, ["kitchen", "gift"])
    .set(Tagged::scores, [4, 5])
    .create().on(db)
    .await?;
// Every one of these tags.
let gifts = Tagged::filter(Tagged::tags.contains(["gift", "kitchen"]))
    .all().on(db)
    .await?;
// At least one of these tags.
let either = Tagged::filter(Tagged::tags.overlaps(["garden", "gift"]))
    .count().on(db)
    .await?;
// One value among the elements.
let fives = Tagged::filter(Tagged::scores.any(5)).count().on(db).await?;
// The whole array is one value: it is compared and replaced as such.
let mug = mug.change().set(Tagged::scores, vec![5, 5, 5]).update().on(db).await?;
let same = Tagged::filter(Tagged::scores.eq([5, 5, 5])).count().on(db).await?;
# assert_eq!((gifts.len(), either, fives, same), (1, 1, 1, 1));
# mug.destroy().on(db).await?;
# Ok(()) }
```

| Method | SQL | True when |
|---|---|---|
| `tags.contains(values)` | `tags @> $1` | the array holds every one of the values |
| `tags.overlaps(values)` | `tags && $1` | the array holds at least one of them |
| `tags.any(value)` | `$1 = ANY(tags)` | the value is an element |
| `tags.all(value)` | `$1 = ALL(tags)` | every element is the value (true for an empty array) |

`ArrayFuncs` has `array_append`, `array_prepend`, `array_remove`, `array_cat` and `cardinality`; the first four give an
array a setter takes, so `update_all` edits arrays in place.

An array value is a `Vec<T>`, a slice `&[T]` or an array `[T; N]`; for a text array
also the same of `&str`. The other side of `contains` and `overlaps` may be another
array column. `eq`, `ne`, `is_null` and the setters of `new()` and `change()` work as
for any column. On a `String` column `contains` is still the substring match of [querying, section 3](querying.md#3-conditions);
which one is meant follows from the column's type. The elements of a `Vec<T>` are never
NULL: an array holding one fails to load, unless the field is a `Vec<Option<T>>`
([section 434](#434-arrays-with-null-elements)).

The value travels as one bind in PostgreSQL's text form under a cast,
`CAST($1 AS text[])`. A `varchar[]` column is cast to `text[]` to be compared, and an index on it
is not used for that, so prefer `text[]`.

**SQLite has no arrays.** A model with an array column compiles for both dialects,
and on SQLite every use fails with `Error::Unsupported { feature: "array columns", .. }`
(or `"array operators"`): `db.check_schema::<Tagged>()` at startup, any statement
that binds an array or uses one of the operators — refused before it is
sent — and reading such a column back. A migration that creates one fails the same
way. An application that must run on both stores the list as `Json<Vec<T>>`
instead.

## 35. JSON containment (PostgreSQL)

A `Json<T>` column (`jsonb`) answers "does the stored document contain this fragment":
`contains(Json(doc))` is `@>`. Every key and value of the fragment must be in the
document, recursively, and an array contains the elements of an array.

```rust
# use loco_orm::prelude::*;
# use loco_orm::sql::*;
# fn main() {}
# use serde_json::json;
# #[model(table_name = "products")]
# pub struct Product { pub id: Id<Product>, pub name: String, pub metadata: Json<serde_json::Value> }
# async fn guide_json_contains(db: &Db) -> Result<()> {
// Products whose metadata says they are organic and carry the "fair" tag.
let fair = Product::filter(
    Product::metadata.contains(Json(json!({"organic": true, "tags": ["fair"]}))),
)
.select(Product::name)
.all().on(db)
.await?;
# let _ = fair;
# Ok(()) }
```

The fragment is bound as `jsonb`: `"products"."metadata" @> $1`. It is a `Json<T>` of the
column's own `T`; use `Json<serde_json::Value>` for a column you search by fragments. On
SQLite the use fails with `Error::Unsupported { feature: "jsonb containment", .. }`.

## 182. hstore arrays, citext and bit strings

Three more PostgreSQL types in `loco_orm::pg`, all `Error::Unsupported` on SQLite (value and migration column alike).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::*;
#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub payload: Option<HstoreArray>,   // hstore[]: Vec<Option<Hstore>>
    pub label: Option<Citext>,          // citext (needs `CREATE EXTENSION citext`)
    pub flags: Option<BitString>,       // bit(8) / bit varying(4)
}
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
s.enable_extension("citext");
s.create_table("things", |t| {
    t.id();
    t.hstore_array("payload").null();
    t.citext("label").null();
    t.bit("flags", 8).default_sql("B'00000011'");   // t.bit_varying("v", 4); t.bit_unsized("b")
});

Thing::new().set(Thing::label, Citext::new("Cased Text")).create().on(db).await?;
Thing::query().filter(Thing::label.eq(Citext::new("cased text"))).all().on(db).await?; // matches; no lower()
BitString::parse("0101");                                  // None unless every char is 0 or 1
# Ok(()) }
```

`Hstore` cycles every awkward string (quotes, commas, `=>`, backslashes, newlines, `NULL`, unicode)
unchanged, and an `hstore[]` keeps `NULL` elements and the empty array. A `Citext` reads back in the
case it was written; the database compares it case-insensitively, `eq_ignore_case` does the same in
Rust. A bit string binds as `varbit`, so the column decides the type, and PostgreSQL rejects a value
whose length a `bit(n)` column does not take (Rails: `PostgresqlBitStringTest`, `CitextTest`,
`HstoreTest`).

## 185. Geometric and network values, text forms and arrays

The `loco_orm::pg` value types (`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon`, `Circle`,
`Inet`, `Cidr`, `MacAddr`) parse and print PostgreSQL's text forms, so a value typed in a form or
copied out of `psql` is a Rust value:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> std::result::Result<(), Box<dyn std::error::Error>> {
# use loco_orm::pg::{Box2D, Cidr, Inet, Line, MacAddr, Point};
let p: Point = "(1.5, 2)".parse()?;
let b: Box2D = "(0,0),(2,2)".parse()?;      // corners are put in order, as PostgreSQL does
let l = Line::through(Point::new(0.0, 0.0), Point::new(1.0, 1.0))?;   // {1,-1,0}
let host: Inet = "10.0.0.1".parse()?;        // /32 (or /128) unless a prefix is written
let net: Cidr = "10.1.2.0/24".parse()?;      // bits right of the prefix must be zero
let net = Cidr::masked("10.1.2.9".parse()?, 24);   // or clear them
let nic: MacAddr = "08-00-2b-01-02-03".parse()?;   // ':' '-' '.' or none, any case
# Ok(()) }
```

A bad value is a `pg::ParseError` (`invalid input syntax for type point: "x"`). `parse_blank_as_none`
is for a form field: a blank string is `None`, anything else must parse.

These types, and `PgInterval`, also make array columns: `Vec<Point>`, `Vec<Inet>`, `Vec<Polygon>`...
(`point[]`, `inet[]`) bind and read like any array, as `Option<Vec<T>>` when null is allowed.
In a migration the column is `t.array("spots", |e| { e.point(); })`. `dump_schema` writes a `point`, `polygon`, `inet`, `macaddr`, range, `money`, `interval`
or `hstore` column as its migration method with its default (`t.point("spot").default_sql("'(1,2)'")`)
instead of an `ALTER TABLE`. Arrays of these types it writes as an `s.execute` after the table, or as
`t.composite(name, "point[]")` when an index or a check needs them. PostgreSQL only;
`Error::Unsupported` on SQLite. Rails: `t.point`, `t.inet`, `t.macaddr` and `array: true`.

## 186. Bit strings: text forms and the dump

On top of the `BitString` type and `t.bit` / `t.bit_varying` ([section 182](#182-hstore-arrays-citext-and-bit-strings)): `BitString` parses `"0101"`,
`"0xF"` and `"xF"` (hex, four bits a digit) with `str::parse`, a character that is not a bit is a
`ParseError`, and the schema dump keeps the length: `t.bit(name, n)` and `t.bit_varying(name, n)`.

## 199. Range functions and set operators

Range columns already take the containment operators (`contains`, `overlaps`, `adjacent_to`, ...). `RangeOps` and `RangePointOps` also have the functions and set operators PostgreSQL has over ranges, as typed methods:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table_name = "pg_spans")]
# pub struct Span { pub id: Id<Span>, pub r: Option<PgRange<i32>> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::{PgRange, RangeOps};

// Rows whose range is empty, or starts at 5, or never ends.
Span::query().filter(Span::r.is_empty());
Span::query().filter(Span::r.lower_bound().eq(5));
Span::query().filter(Span::r.upper_bound().is_null());

// Set operators return a range expression you can compare or merge further.
Span::query().filter(Span::r.union(PgRange::from(5..9)).eq(PgRange::from(1..9)));
Span::query().filter(Span::r.intersection(PgRange::from(3..7)).eq(PgRange::from(3..5)));
Span::query().filter(Span::r.merge(PgRange::from(30..40)).lower_bound().eq(1));
# Ok(()) }
```

`lower_bound` and `upper_bound` are nullable (unbounded and empty ranges give NULL). `union` and `difference` are PostgreSQL's `+` and `-`: it raises an error when the result would not be one contiguous range, so filter first. `merge` is `range_merge`, which always succeeds. All of it is PostgreSQL only; on SQLite the statement fails with `Unsupported`.
`sql::collate(expr, collation)` is `expr COLLATE ..` for one statement, in a filter, an order or a group. The column
form is the migration's `.collation(Collation)`. `Binary` is `BINARY` on SQLite and `"C"` on PostgreSQL, `Named` is the
quoted collation name on both. PostgreSQL has no `NOCASE`, so `Collation::NoCase` there is `Error::Unsupported`
(compare `lower(col)` instead), the same answer the column form gives.

Without a collation, PostgreSQL orders text by the locale of the database (`en_US.utf8` puts `apple` before `Banana`),
and SQLite by its bytes (`Banana` first). `Collation::Binary` gives the order of the bytes on both.

## 201. PostgreSQL value types

Columns of PostgreSQL's own types are ordinary typed fields; they live in `loco_orm::pg` and are
`Error::Unsupported` on SQLite.

```rust
# use loco_orm::prelude::*;
# use loco_orm::pg::*;
# use std::net::IpAddr;
# fn main() {}
#[model(table_name = "bookings")]
pub struct Booking {
    pub id: Id<Booking>,
    pub stay: Option<PgRange<Date>>,       // daterange
    pub price: Option<Money>,              // money
    pub from_ip: Option<Inet>,             // inet (Cidr, MacAddr likewise)
    pub spot: Option<Point>,               // point (Line, LSeg, Box2D, Path, Polygon, Circle)
    pub expires: Option<Infinitable<Date>>, // date that may be 'infinity'
    pub tags: Option<Hstore>,              // hstore (needs `CREATE EXTENSION hstore`)
}

# async fn run(db: Db, d1: Date, d2: Date, d: Date, addr: IpAddr) -> Result<()> {
Booking::new().set(Booking::stay, PgRange::from(d1..d2)).set(Booking::expires, Infinitable::Infinity).create().on(&db).await?;
Booking::query().filter(Booking::stay.contains_value(d)).all().on(&db).await?;   // stay @> $1
Booking::query().filter(Booking::from_ip.within(Inet { addr, prefix: 8 })).all().on(&db).await?; // <<=
Booking::query().filter(Booking::tags.has_key("color")).all().on(&db).await?;    // tags ? $1
# Ok(()) }
```

Ranges are `PgRange::new(Bound, Bound)`, `PgRange::empty()` or built `From` a std range; PostgreSQL
canonicalises discrete ranges to `[lower, upper)`, so `10..=20` reads back as `10..21`. Operators:
`RangeOps` (`contains`, `contained_by`, `overlaps`, `strictly_left_of`, `strictly_right_of`,
`adjacent_to`), `RangePointOps` (`contains_value`), `HstoreOps` (`contains`, `contained_by`, `has_key`, `value`),
`GeometricOps` (`distance`, `contains`, `contains_point`, `contained_by`, `overlaps`) and `NetOps`
(`within`, `holds`, `overlaps`). `Money` binds through `CAST(CAST($n AS numeric) AS money)`, so
the session's `lc_monetary` never changes the value.

Migration columns: `t.int4range("c")`, `int8range`, `numrange`, `daterange`, `tsrange`, `tstzrange`,
`hstore`, `point`, `line`, `lseg`, `box_`, `path`, `polygon`, `circle`, `money`, `inet`, `cidr`,
`macaddr`. Serial/identity keys (`t.id()`), `.collation(..)` and `.generated("expr")` behave the
same way on both dialects, except that `Collation::NoCase` has no PostgreSQL spelling (use
`Collation::Named("C")`). Rails: `t.int4range`, `t.hstore`, `t.point`, `t.money`, `t.inet`.

## 205. Read a JSON key

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Event>(&db).await?; run(&db).await }
# #[model(table_name = "json_events")]
# pub struct Event { pub id: Id<Event>, pub properties: Option<Json<serde_json::Value>> }
# async fn run(db: &Db) -> Result<()> {
// Event.where("properties->>'plan' = ?", "pro").count
use loco_orm::sql::json_text;

let pro: i64 = Event::filter(json_text(Event::properties, "plan").eq("pro")).count().on(db).await?;
let dotted: i64 = Event::filter(json_text(Event::properties, "a.b").eq("x")).count().on(db).await?;
# Ok(()) }
```

`json_text(doc, key)` is the string under one top-level key of a JSON column, the same as `doc.text_at(&[key])`
([section 226](#226-typed-json-reads-trimming-pinned-values-raw-conditions)): `jsonb_extract_path_text(doc, 'key')` on
PostgreSQL, `json_extract(doc, '$."key"')` on SQLite, each behind a test that the value is a JSON string. The key is a
literal, not a path, so `a.b` names one key. It is NULL when the key is absent, the document is NULL, or the value is not a
string: unlike `->>`, a number, a boolean or an object is NULL, not its text. A key that holds a double quote is
`Error::Configuration`.

## 206. PostgreSQL intervals

`PgInterval` is PostgreSQL's three-part `interval`: months, days and microseconds, kept apart
because a month or a day has no fixed length (`days(1)` is not `hours(24)`).

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgInterval;
#[model(table_name = "spans")]
pub struct Span {
    pub id: Id<Span>,
    pub len: Option<PgInterval>,           // interval
}
# async fn run(db: &Db) -> Result<()> {
Span::new().set(Span::len, PgInterval::new(14, 3, 5_500_000)).create().on(db).await?;
Span::query().filter(Span::len.gt(PgInterval::days(1))).all().on(db).await?;
# Ok(()) }
```

Builders: `years`, `months`, `days`, `hours`, `minutes`, `seconds`, `plus`, `From<chrono::Duration>`
(time only), and `from_seconds(70.0 * 31_556_952.0)`, which has the parts Rails gives a number of seconds (`P70Y`). Migration column `t.interval("c")`. PostgreSQL only; `Error::Unsupported` on SQLite.
Rails: `t.interval`.

A `String` field does not fit an `interval` column: PostgreSQL refuses a text there. Use `PgInterval`, or
`IntervalText` to keep the text.

### In JSON and in a seed file

The value types of `loco_orm::pg` have `Serialize` and `Deserialize`, so a model with one can derive them:

| Type | Form |
|---|---|
| `PgInterval` | an ISO 8601 duration, `"P1Y2M3DT5.5S"` (Rails' JSON has the whole seconds, `to_i`) |
| `PgRange`, `PgMultirange` | `"[1,5)"`, `"{[1,3),[5,7)}"` (Rails: `"1...5"`) |
| `Infinitable` | the form of the value, `"infinity"` or `"-infinity"` (Rails: `null`) |
| `PgNumeric`, `Money` | `"7.50"`; a `PgNumeric` also `"NaN"`, `"Infinity"`, `"-Infinity"` (Rails: `null`) |
| `Point` | `{"x": 1.0, "y": 2.5}` |
| `Oid`, `Hstore` | a number, a map |
| the others | PostgreSQL's text: `"10.0.0.0/8"`, `"<(1,2),3>"`, `"0101"` |

`Composite` and `CustomRange` have neither.

## 207. Schema-qualified enum types

Enum DDL takes `"schema.type"` names everywhere a type name goes, as Rails does:

```rust
# use loco_orm::migrate::prelude::*;
# fn run(s: &mut Schema) {
s.create_schema("app");
s.create_enum("app.mood", ["sad", "ok"]);
s.create_table("app.people", |t| { t.id(); t.enum_native("feel", "app.mood"); });
s.add_enum_value("app.mood", "happy");
s.rename_enum_value("app.mood", "ok", "fine");
s.rename_enum("app.mood", "feeling");      // stays in `app`
# }
```

`create_enum` / `drop_enum` / `add_enum_value` / `rename_enum` / `rename_enum_value` and the
`enum_native` column render `"app"."mood"`. SQLite has no types, so it emits nothing and keeps the
column's `CHECK`. `add_enum_value_with(name, value, |v| ..)` takes `before`, `after` and
`if_not_exists`. Rails: `create_enum "app.mood"`, `rename_enum`, `add_enum_value`.

## 210. Infinity and BC dates

`float8` columns hold `f64::INFINITY`, `f64::NEG_INFINITY` and NaN as plain `f64`, nullable or not. SQLite holds the infinities and refuses NaN (guide §600). Date and timestamp columns that may be `infinity` use `Infinitable<T>` (`Finite`, `Infinity`, `NegInfinity`); it works in `eq`, `between` and `update_all` like any other value:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Infinitable;
# #[model(table_name = "qc_things")]
# pub struct Thing { pub id: Id<Thing>, pub name: String, pub day: Option<Infinitable<Date>> }
# async fn run(db: &Db) -> Result<()> {
Thing::query().filter(Thing::day.between(Infinitable::NegInfinity, Infinitable::Infinity));
Thing::query().filter(Thing::name.eq("a")).change().set(Thing::day, Infinitable::Infinity).update_all().on(db).await?;
# Ok(()) }
```

Dates before the common era are written the way PostgreSQL wants them: chrono year 0 is 1 BC, year -1 is 2 BC, and the bound text carries ` BC`. PostgreSQL only.

## 211. Money sums and defaults

`Money` columns aggregate and default like any other typed column. `sum` over money is money (`Some(Money(0))` for no rows, as Rails), and a migration default is a typed `Money`, not a string.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Money;
# #[model(table_name = "prices")]
# pub struct Price { pub id: Id<Price>, pub cost: Option<Money> }
# async fn run(db: &Db) -> Result<()> {
# let t: &mut loco_orm::migrate::TableBuilder = any();
t.money("cost").default(Money("9.99".parse().unwrap())).null();
let total: Option<Money> = Price::query().sum(Price::cost).on(db).await?;
# Ok(()) }
```

PostgreSQL only.

## 212. Serial and identity columns

`t.id()` makes a `bigserial` key, as Rails does; `t.id().identity()` makes it `GENERATED BY DEFAULT AS IDENTITY`. Any other column can be an identity column too, and reflection says whether a column came from `serial` (a sequence default) or `IDENTITY`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# async fn run(db: &Db) -> Result<()> {
# let mut t: loco_orm::migrate::TableBuilder = any();
t.integer("seq").identity();                 // GENERATED BY DEFAULT AS IDENTITY
let col = db.schema().table("orders").await?.unwrap().columns[1].clone();
assert!(col.identity && !col.serial);        // `serial` is true only for serial/bigserial
# Ok(()) }
```

PostgreSQL only; SQLite errors on a non-key identity column.

## 215. hstore keys and edits

On top of `contains`, `contained_by`, `has_key` and `value`, an `hstore` column has `has_all_keys(&[..])`
(`?&`), `has_any_key(&[..])` (`?|`), `merge(other)` (`||`) and `without_key(k)` (`- k`). The last two give
an hstore expression, so `update_all` edits keys in place; both key tests are typed `Cond`s, an empty
list is true for `has_all_keys` and false for `has_any_key`. `Hstore` also has `contains_key`, `len`,
`is_empty`, `without`, `merge` and `FromIterator<(K, V)>`. SQLite refuses with `Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Hstore, HstoreEdit, HstoreOps};
# #[model(table_name = "qc_stores")]
# pub struct Store { pub id: Id<Store>, pub name: String, pub attrs: Option<Hstore> }
# async fn run(db: &Db) -> Result<()> {
Store::filter(Store::attrs.has_all_keys(&["a", "b"])).all().on(db).await?;
Store::filter(Store::name.eq("a")).change()
    .set(Store::attrs, Store::attrs.merge(Hstore::new().with("z", "9")))
    .update_all().on(db).await?;
# Ok(()) }
```

## 217. PostgreSQL extensions

In a migration, `s.enable_extension("hstore")` is `CREATE EXTENSION IF NOT EXISTS`, `s.disable_extension("hstore")` is `DROP EXTENSION IF EXISTS`, and `s.disable_extension_cascade("hstore")` adds `CASCADE` (Rails `force: :cascade`). Without the cascade, an extension that a column depends on cannot be dropped and the migration fails with PostgreSQL's message. A name with a schema, `s.enable_extension("other_schema.hstore")`, installs it into that schema.

```rust
# use loco_orm::prelude::*;
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let schema = db.schema();
let enabled: bool = schema.extension_enabled("hstore").await?;
let names: Vec<String> = schema.extensions().await?;    // on PostgreSQL: ["hstore", "other_schema.citext"]
# assert!(!enabled && names.is_empty());
# Ok(()) }
```

`extensions()` lists every installed extension but `plpgsql`; one outside the current schema is named `schema.name`, and `dump_schema` writes it that way. On SQLite the list is empty and `enable_extension` is `Error::Unsupported`. Rails: `enable_extension`, `disable_extension`, `extensions`, `extension_enabled?`.

## 218. PostgreSQL foreign tables

A foreign table (`CREATE FOREIGN TABLE`, for example over `postgres_fdw`) is a data source but not a table. `db.schema()` reports it that way, and a model over it reads and writes like any other. The wrapper, server, user mapping and the foreign table itself are DDL you run (`raw::execute`); there is no typed form for them.

```rust
# use loco_orm::prelude::*;
#[model(table_name = "foreign_professors", primary_key = none)]          // Rails: primary_key is nil
pub struct ForeignProfessor { pub id: i32, pub name: String }

#[model(table_name = "foreign_professors")]                      // Rails: self.primary_key = "id"
pub struct ForeignProfessorWithPk { #[primary_key] pub id: i32, pub name: String }

# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; run(&db).await }
# async fn run(db: &Db) -> Result<()> {
let schema = db.schema();
schema.table_exists("foreign_professors").await?;          // false
schema.data_source_exists("foreign_professors").await?;     // true
schema.foreign_tables().await?;                             // ["foreign_professors"]
schema.foreign_table_exists("foreign_professors").await?;   // true
# Ok(())
# }
```

`tables()` leaves foreign tables out; `data_sources()` lists tables, views, then foreign tables. A model with a declared key can `find`, `create` (with an explicit `id`, since the remote default is not reachable through the wrapper), `change().update` and `delete`. On SQLite `foreign_tables()` is empty and `foreign_table_exists` is `false`. Rails: `foreign_tables`, `foreign_table_exists?`, `data_source_exists?`.

## 219. PostgreSQL enum type DDL

`create_enum`, `drop_enum` and `rename_enum_value` are reversible migration steps, and the type name may carry a schema. `drop_enum_if_exists` does nothing when the type is gone; plain `drop_enum` of a missing type is an error. An empty value list is allowed. On SQLite no enum type exists, so these steps send nothing. The one exception is `rename_enum_value` of a type that a column uses: it is an error there, because the column's rows and its check would keep the old value.

```rust
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# async fn run(db: &Db) -> Result<()> {
# let mut s: loco_orm::migrate::Schema = any();
s.create_enum("color", ["blue", "green"]);
s.create_table("enums", |t| { t.id(); t.enum_native("best_color", "color").default("blue"); });
s.rename_enum_value("color", "blue", "red");          // reverts to "blue"
s.drop_enum_if_exists("color", ["blue", "green"]);    // reverts to create_enum
s.create_enum("other.mood", ["sad", "ok"]);           // schema-qualified; so is the column type
db.schema().enums().await?;                           // [("color", ["blue", "green"])]
db.schema().table_exists("other.moods").await?;       // schema-qualified table names work
# Ok(())
# }
```

`enums()` lists the current schema's types. Rails: `create_enum`, `drop_enum(.., if_exists:)`, `rename_enum_value`, `enum_types`, `table_exists?("schema.table")`.

## 221. Geometric operators, NULLs and reflecting PostgreSQL types

`distance`, `contains`, `contained_by` and `overlaps` work on `box`, `polygon` and `circle`; `distance` also on `point`,
`lseg`, `line` and `path`. A box-to-box distance is between the centres; a shape and a NULL column never match an operator.
`DbColumn::pg_kind()` reports which PostgreSQL-only type a reflected column is (`PgKind::Point`,
`Inet`, `Int4Range`, `Hstore`, ..), with `column.array` saying whether it is an array of it:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::migrate::reflect::PgKind;
# async fn run(db: &Db) -> Result<()> {
for column in db.schema().columns("places").await? {
    if column.pg_kind() == Some(PgKind::Point) && column.array { /* point[] */ }
}
# Ok(()) }
```

## 222. A JSON column that may hold invalid text, `LenientJson`

`Json<T>` fails the load when the stored text is not a `T`. `LenientJson<T>` reads the way Rails
does: the document is `value: None` and the stored text stays in `raw` (`payload` is `nil`,
`payload_before_type_cast` is the text). Writing a new document replaces the text. It matters on
SQLite, where a `json` column is text and anything can be stored; PostgreSQL's `json`/`jsonb`
reject invalid text on write, so there `value` is only `None` for a document that is not a `T`.

```rust
# fn main() {}
# use loco_orm::prelude::*;
# #[model(table_name = "g183_items")]
# pub struct Item { pub id: Id<Item>, pub payload: Option<LenientJson<serde_json::Value>> }
# async fn run(db: &Db, id: Id<Item>) -> Result<()> {
let item = Item::find(id).on(db).await?;
if let Some(p) = &item.payload {
    // p.raw == "---", p.value == None  when the column holds invalid JSON
# let _ = (&p.raw, &p.value);
}
item.change()
    .set(Item::payload, LenientJson::new(serde_json::json!("fixed")))
    .update().on(db)
    .await?;
# Ok(()) }
```

Each document that does not decode is reported, as Rails does with `ActiveSupport.error_reporter`: a warning in the log
on target `loco_orm::error`, and a call of each subscriber, `error_reporter::subscribe(|error, source| ..)`. Dropping what
`subscribe` answers ends the subscription.

## 224. `ltree` columns and collation in the schema dump

PostgreSQL's `ltree` label path is a typed value, `Ltree`, with a migration column `t.ltree("path")` and two operators on `LtreeOps`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::*;
# #[model(table_name = "qc_trees")]
# pub struct Tree { pub id: Id<Tree>, pub path: Option<Ltree> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::{Ltree, LtreeOps};

// s.enable_extension("ltree"); t.ltree("path").null();
let path = |t: &str| Ltree::parse(t).unwrap();
Tree::new().set(Tree::path, path("1.2.3.4")).create().on(db).await?;

Tree::query().filter(Tree::path.descendant_of(path("1.2"))); // path <@ '1.2'
Tree::query().filter(Tree::path.ancestor_of(path("1.2.3.4"))); // path @> '1.2.3.4'
# Ok(()) }
```

`Ltree::parse` accepts labels of `A-Z a-z 0-9 _` joined by dots (the empty path too) and returns `None` otherwise, so a bad path never reaches the database. Reading uses the binary form (a version byte, then the text). PostgreSQL only; on SQLite the statement fails with `Unsupported`.

`dump_schema` writes a column's own collation as `.collation(..)`.

## 226. Typed JSON reads, trimming, pinned values, raw conditions

A `Json<T>` expression has `JsonPath` reads on both dialects (`use loco_orm::expr::JsonPath`): `text_at(path)`,
`number_at(path)` and `bool_at(path)`, each NULL when the value is of another JSON type. `ltrim(expr)` and `rtrim(expr)` drop leading or trailing spaces; a `char(n)` column is
blank-padded, so `rtrim(city).eq("SPRINGFIELD")` ignores the padding. `Query::where_values_hash()`
returns the column values the conditions pin down (each top-level `AND`ed `column = value` or
`IS NULL`; `IN`, ranges and `OR` pin nothing). A `RawCond`, built by `condition`, is a raw SQL
fragment usable as a condition; each `?` outside a quoted string takes the next bound value.

## 227. Aliased correlated subqueries, hstore edits, portable raw text

`correlate_alias::<A, Outer>()` starts a correlated subquery over the table of alias `A` that can
also read the outer table `Outer`, for a subquery over the same table as the outer query: inner
columns are `A::col(Post::author_id)`, outer ones `Post::id`.

`HstoreEdit` is the hstore trait with `has_all_keys(&[..])`, `has_any_key(&[..])`, `merge` and `without_key` beside the
`HstoreOps` reads (PostgreSQL only; [section 215](#215-hstore-keys-and-edits)).

`portable_sql(text, dialect)` is the text a portable raw statement runs as: SQLite keeps it, PostgreSQL
numbers each `?` as `$1`, `$2`, and `??` is a literal `?`.

## 228. Full-text documents and advisory locks

`Tsvector` (`loco_orm::pg`) is a `tsvector` column value, held in PostgreSQL's text form. Declare the
column with `t.tsvector("text_vector")` and the field as `Option<Tsvector>`:

```rust
# use loco_orm::{pg::Tsvector, prelude::*};
# fn main() {}
# #[model(table_name = "tsv_texts")]
# pub struct Doc { pub id: Id<Doc>, pub text_vector: Option<Tsvector> }
# async fn run(db: Db) -> Result<()> {
Doc::new().set(Doc::text_vector, Tsvector::new("'text' 'vector'")).create().on(&db).await?;
// reads back as Tsvector("'text' 'vector'"); positions and weights (`'cat':3A,5`) are kept and
// the lexemes come back sorted, as the server stores them. SQLite: `Unsupported`.
# Ok(()) }
```

`conn.advisory_lock(key)` takes a session-level advisory lock without waiting and returns
whether this connection now holds it (Rails `get_advisory_lock`, `pg_try_advisory_lock`); `conn.advisory_lock_wait(key)`
waits while another session holds it (`pg_advisory_lock`; wrap it in `tokio::time::timeout` to bound the wait);
`conn.release_advisory_lock(key)` releases it and returns `false` when it was not held. All take a pinned
`Connection` (`db.acquire().await?`), because the lock belongs to one session, and are `Unsupported` on SQLite.
(`raw::try_advisory_lock` and `raw::advisory_unlock` do not exist; the typed expressions are `pg::try_advisory_lock`
and `pg::advisory_unlock`.)

## 236. A JSON array column, `Vec<Json<T>>`

Rails' `t.json :objects, array: true` is a `json[]` (or `jsonb[]`) column. Here it is `Vec<Json<T>>`
(`Option<..>` when it may be NULL), the same way `Vec<String>` is a `text[]`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use serde_json::json;
# #[model(table_name = "events")]
# pub struct Event {
#     pub id: Id<Event>,
#     pub objects: Option<Vec<Json<serde_json::Value>>>,
# }
# async fn run(db: &Db) -> Result<()> {
Event::new().set(Event::objects, Some(vec![Json(json!({"foo": "bar"}))])).create().on(db).await?;
# Ok(()) }
```

Both `json[]` and `jsonb[]` columns read and take it (PostgreSQL casts the bound `jsonb[]` on assignment).
SQLite has no arrays: reading or binding one is `Unsupported`.

## 320. Listings: ranges, exclusion constraints, geometry and saved searches

 A booking window is a
`PgRange<Timestamp>` (`tstzrange`); the "no two bookings of a listing overlap" rule is an exclusion constraint,
added after the table with `s.add_exclusion_constraint("availabilities", "listing_id WITH =, period WITH &&").using("gist")`
(needs `s.enable_extension("btree_gist")`; inside a table block `t.exclusion_constraint` works in `change_table`, not in
`create_table`). A clash is
`Error::ExclusionViolation` (label `exclusion_violation`); a range that only touches the next one is accepted.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table_name = "availabilities")]
# pub struct Availability { pub id: Id<Availability>, pub period: Option<PgRange<Timestamp>> }
# async fn run(db: &Db) -> Result<()> {
# let from: Timestamp = any();
# let to: Timestamp = any();
# let at: Timestamp = any();
# let a: Timestamp = any();
# let b: Timestamp = any();
Availability::filter(Availability::period.overlaps(PgRange::from(from..to)));   // &&
Availability::filter(Availability::period.contains_value(at));                  // @>  a point in time
Availability::filter(Availability::period.adjacent_to(PgRange::from(a..b)));    // -|-
# Ok(()) }
```

Geometry: a `point` column is searched by a viewport with `Listing::loc.lies_in(Box2D { upper_right, lower_left })`
(`point <@ box`), a `box` column with `area.contains_point(p)` and `area.overlaps(b)`, and nearest-first is
`order(loc.distance(Point::new(x, y)))` (`<->`). Prices are plain `i64` cents; price drops are
`lag(price_cents).over(Window::new().partition_by(listing_id).order(changed_at))`.

A saved search is a `Json<serde_json::Value>` column (jsonb on PostgreSQL). `criteria.text_at(&["city"])` and
`number_at(&["max_price"])` work on both dialects; `criteria.contains(Json(doc))` (`@>`) is PostgreSQL only and
`Error::Unsupported` on SQLite. The range, exclusion and geometry steps are PostgreSQL only: SQLite has no such types.

## 321. Full-text extras: tsquery columns and operators

The typed full-text API (`to_tsvector`, the `*_tsquery` builders, `@@`, `ts_rank`, `setweight`) is
described in [section 400](#400-typed-full-text-search). This section adds what it lacks: a `tsquery` column (`t.tsquery`) that reads back
in the server's text form (binary decode), `TsQueryOps` (`and` as `&&`, `or` as `||`, `negate` as
`!!`, `contains` as `@>`) and `TsvectorMore` (`strip`, `lexeme_count`). PostgreSQL only; SQLite
returns `Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{to_tsquery, TsQuery, Tsvector};
# #[model(table_name = "articles")]
# pub struct Article { pub id: Id<Article>, pub doc: Option<Tsvector>, pub saved: Option<TsQuery> }
# async fn run(db: &Db) -> Result<()> {
Article::query().filter(Article::doc.matches(Article::saved.and(to_tsquery("english", "cat"))));
# Ok(()) }
```

## 322. Network addresses: `inet`, `cidr`, `macaddr`

`Inet`, `Cidr` and `MacAddr` read, write and migrate as typed values (`t.inet`, `t.cidr`,
`t.macaddr`). The predicates and functions are PostgreSQL only; SQLite returns `Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Cidr, Inet, MacAddr};
# fn cidr(s: &str) -> Cidr { s.parse().unwrap() }
# #[model(table_name = "hosts")]
# pub struct Host { pub id: Id<Host>, pub ip: Option<Inet>, pub net: Option<Cidr>, pub mac: Option<MacAddr> }
# async fn run(db: &Db) -> Result<()> {
# let next: Inet = any();
# let vendor_prefix: MacAddr = any();
Host::query().filter(Host::ip.within(cidr("10.0.0.0/8")));        // <<=  (a cidr works on an inet column)
Host::query().filter(Host::net.strictly_within(cidr("10.0.0.0/8"))); // <<
Host::query().filter(Host::ip.family().eq(6i32));
Host::query().select((Host::ip.network(), Host::ip.broadcast(), Host::ip.set_masklen(24i32)));
Host::query().filter(Host::ip.plus(1i64).eq(next));               // address arithmetic
Host::query().filter(Host::mac.trunc().eq(vendor_prefix));        // macaddr
# Ok(()) }
```

Integer arguments are typed, so write `1i64` and `24i32`.

## 323. Interval arithmetic

`PgInterval` keeps months, days and microseconds apart. Arithmetic and functions are
PostgreSQL only; SQLite returns `Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Span>(&db).await?; run(&db).await }
# use loco_orm::pg::{IntervalOps, PgInterval, TimestampShift};
# #[model(table_name = "spans")]
# pub struct Span { pub id: Id<Span>, pub len: Option<PgInterval>, pub at: Option<Timestamp> }
# async fn run(db: &Db) -> Result<()> {
Span::query().select((Span::len.plus(PgInterval::days(2)), Span::len.times(2.0f64)));
Span::query().filter(Span::len.justify().gt(PgInterval::days(30)));
Span::query().select((Span::len.epoch_seconds(),));          // f64
Span::query().select((Span::at.shifted_by(PgInterval::months(1)),)); // timestamptz + interval
# Ok(()) }
```

## 324. Money arithmetic

`Money` columns get `MoneyOps` (PostgreSQL only; SQLite returns `Unsupported`). Comparison,
ordering and `SUM` work as for any column.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Price>(&db).await?; run(&db).await }
# use loco_orm::pg::Money;
# #[model(table_name = "prices")]
# pub struct Price { pub id: Id<Price>, pub cost: Option<Money> }
# async fn run(db: &Db) -> Result<()> {
Price::query().select((Price::cost.plus(Money("1.00".parse().unwrap())), Price::cost.times(1.5f64)));
Price::query().select((Price::cost.ratio(Money("2.50".parse().unwrap())),));   // money / money -> f64
Price::query().select((Price::cost.cash_words(),));                 // "Two dollars and ..."
# Ok(()) }
```

## 325. Bit-string operators

`BitString` columns (`bit(n)`, `bit varying(n)`) get `BitOps` (PostgreSQL only; SQLite returns
`Unsupported`). `bit_and`, `bit_or` and `bit_xor` need operands of equal length, as PostgreSQL does.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::BitString;
# #[model(table_name = "flags")]
# pub struct Flag { pub id: Id<Flag>, pub mask: Option<BitString> }
# async fn run(db: &Db) -> Result<()> {
# let zero: BitString = any();
Flag::query().filter(Flag::mask.bit_and(BitString::parse("0011").unwrap()).ne(zero));
Flag::query().filter(Flag::mask.get_bit(2i32).eq(1i32));
Flag::query().select((Flag::mask.shift_left(1i32), Flag::mask.bit_count(), Flag::mask.bit_length()));
# Ok(()) }
```

## 326. Geometry functions and relations

Shapes beyond `point`/`box` (`lseg`, `path`, `polygon`, `circle`, `line`) keep their typed values
and DDL; the functions exist only on the shapes PostgreSQL defines them for, so `radius()` on a
`polygon` does not compile. PostgreSQL only; SQLite returns `Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{Circle, LSeg, Line, Path};
# #[model(table_name = "shapes")]
# pub struct Shape {
#     pub id: Id<Shape>,
#     pub seg: Option<LSeg>,
#     pub trail: Option<Path>,
#     pub disc: Option<Circle>,
#     pub axis: Option<Line>,
# }
# async fn run(db: &Db) -> Result<()> {
# let other_seg: LSeg = any();
Shape::query().select((Shape::disc.area(), Shape::disc.center(), Shape::seg.shape_length()));
Shape::query().filter(Shape::trail.is_open()).filter(Shape::seg.intersects(other_seg));
Shape::query().filter(Shape::axis.parallel(Line { a: 1.0, b: 0.0, c: 0.0 }));
# Ok(()) }
```

## 327. xml queries

`Xml` columns get XPath predicates and extraction (PostgreSQL only; SQLite returns `Unsupported`).
`xml[]` reads and writes as `Vec<Xml>`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# #[tokio::main] async fn main() -> Result<()> { let db = loco_orm::guide::bookstore::worlds::memory_db().await; loco_orm::guide::bookstore::worlds::create_table::<Doc>(&db).await?; run(&db).await }
# use loco_orm::pg::Xml;
# #[model(table_name = "docs")]
# pub struct Doc { pub id: Id<Doc>, pub body: Option<Xml>, pub raw: Option<String> }
# async fn run(db: &Db) -> Result<()> {
Doc::query().filter(Doc::body.xpath_exists("/a/b"));
Doc::query().select((Doc::body.xpath("/a/b"),));        // Vec<Xml>, one per node
Doc::query().filter(Doc::raw.is_well_formed_xml());     // on a text column
# Ok(()) }
```

## 328. Multiranges

`PgMultirange<T>` models `int4multirange`, `int8multirange`, `nummultirange`, `datemultirange`,
`tsmultirange` and `tstzmultirange` columns (migration DSL `t.int4multirange("hours")` and so on).
The server normalises on write: members are sorted, overlapping and adjacent ones merge, empty ones
drop. sqlx cannot describe a multirange type, so loco-orm binds one as text under a cast and reads
one as an array of ranges; this is invisible in the typed API, but a hand-written `raw::query` that
selects a bare multirange column still fails, so use the typed form. PostgreSQL only; SQLite returns
`Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::{PgMultirange, PgRange};
# use std::ops::Not;
# #[model(table_name = "shifts")]
# pub struct Shift { pub id: Id<Shift>, pub name: String, pub hours: Option<PgMultirange<i32>> }
# async fn run(db: &Db) -> Result<()> {
# let other: PgMultirange<i32> = any();
# let a: PgMultirange<i32> = any();
# let b: PgMultirange<i32> = any();
let hours: PgMultirange<i32> = [1..3, 2..5, 10..12].into_iter().collect();   // reads back 1..5, 10..12
Shift::new().set(Shift::name, "a").set(Shift::hours, hours).create().on(db).await?;
Shift::query().filter(Shift::hours.contains_value(11));
Shift::query().filter(Shift::hours.overlaps(other)).filter(Shift::hours.is_empty().not());
Shift::query().select((Shift::hours.union(a), Shift::hours.intersection(b), Shift::hours.range_count()));
# Ok(()) }
```

## 329. Range arrays and range value fidelity

`Vec<PgRange<T>>` is a column type (`int4range[]` through `tstzrange[]`; in a migration
`t.array("spans", |e| { e.int4range(); })`). Equality, create and read work as for any
array; the bind is cast to the right array type. Discrete ranges (`int4range`, `int8range`,
`daterange`) read back normalised to `[lower, upper)`, so `(1,5]` reads as `[2,6)`. Timestamp bounds
keep microseconds, and a `tstzrange` bound is an instant, so an offset given at write time does not
change what reads back. `PgRange<T>` holds finite bounds; for `infinity`/`-infinity` bounds use
`PgRange<Infinitable<T>>` (`Date`, `NaiveDateTime`, `Timestamp`, `Decimal`), which round-trips them. Reading
an infinite bound into a finite `PgRange<T>` is a decode error, never a wrong value.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::PgRange;
# #[model(table_name = "range_spans")]
# pub struct Span {
#     pub id: Id<Span>,
#     pub r4: Option<PgRange<i32>>,
#     pub tz: Option<PgRange<Timestamp>>,
#     pub tzs: Option<Vec<PgRange<Timestamp>>>,
# }
# async fn run(db: &Db) -> Result<()> {
# let a: Timestamp = any();
# let b: Timestamp = any();
# let c: Timestamp = any();
# let d: Timestamp = any();
# let start: Timestamp = any();
# let end: Timestamp = any();
Span::new().set(Span::tzs, vec![PgRange::from(a..b), PgRange::from(c..d)]).create().on(db).await?;
Span::query().filter(Span::r4.in_list([PgRange::from(2..6), PgRange::from(5..)]));
Span::query().filter(Span::tz.eq(PgRange::from(start..end)));
# Ok(()) }
```

## 400. Typed full-text search

`loco_orm::pg` has the PostgreSQL full-text functions as typed expressions. The first argument of each is the
text-search configuration (a name such as `"english"`).

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "articles")]
# pub struct Article { pub id: Id<Article>, pub title: String, pub body: String, pub status: String }
# async fn run(db: Db) -> Result<()> {
use loco_orm::pg::{to_tsvector, websearch_to_tsquery, TsvectorOps, Weight};

let doc = to_tsvector("english", Article::title).set_weight(Weight::A)
    .concat_vector(to_tsvector("english", Article::body).set_weight(Weight::B));
let query = websearch_to_tsquery("english", "rust -java");
let hits: Vec<(Id<Article>, f64)> = Article::query()
    .filter(Article::status.eq("published") & doc.clone().matches(query.clone()))   // doc @@ query
    .select((Article::id, doc.clone().rank(query.clone())))                         // ts_rank
    .order(doc.rank(query).desc())
    .order(Article::id)
    .all().on(&db).await?;
# let _ = hits;
# Ok(()) }
```

Query builders: `to_tsquery`, `plainto_tsquery`, `phraseto_tsquery`, `websearch_to_tsquery`. On a document:
`matches`, `rank`, `rank_cd` (both `f64`), `set_weight`, `concat_vector`; `ts_headline(config, text, query, options)`
marks matches in a text. Every one is `Unsupported` on SQLite; use `ilike` there. A query is a `TsQuery`, which can also be a
column ([section 321](#321-full-text-extras-tsquery-columns-and-operators)).

## 402. Money: Decimal columns, rounding modes, FX tables

Amounts are `Decimal` columns (`decimal(18,4)`), rates `decimal(18,8)`. Arithmetic stays in SQL and
stays exact on PostgreSQL.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "qc_payments")]
# pub struct Payment { pub id: Id<Payment>, pub reference: String, pub currency: String, pub amount: Decimal }
# #[model(table_name = "qc_fx_rates")]
# pub struct FxRate { pub id: Id<FxRate>, pub currency: String, pub as_of: Date, pub usd_per_unit: Decimal }
# async fn run(db: &Db) -> Result<()> {
# let day: Date = any();
use loco_orm::expr::{round, round_mode, sum};
use loco_orm::sql::RoundMode;

// a join on the currency and one rate date, then Payment::amount * FxRate::usd_per_unit
let usd = Payment::amount * FxRate::usd_per_unit;
let rows: Vec<(String, Decimal, Decimal)> = Payment::query()
    .join_on::<FxRate, _, _>(FxRate::currency.eq(Payment::currency) & FxRate::as_of.eq(day))
    .select((Payment::reference, round(usd.clone(), 2),
             round_mode(usd, 2, RoundMode::HalfEven)))
    .all().on(db).await?;
# Ok(()) }
```

`round` is half away from zero (Rails' `:half_up`). `round_mode(expr, digits, mode)` adds
`HalfDown`, `HalfEven` (banker's), `TowardZero`, `Floor` and `Ceiling`, built in `render/` for both
dialects and checked against `rust_decimal`'s strategies on SQLite and PostgreSQL. On SQLite a
decimal is a double; the scaled value is taken to nine places, so `19.99` toward zero stays
`19.99` and `12.345` half-even is a tie, as on PostgreSQL.

**Rate at a date with gaps.** "The newest rate on or before the day" is `row_number()` over
`(partition by currency order by as_of desc)` in a derived table, filtered to `rn = 1`; a weekend
gets Friday's rate and a day before any rate gets nothing. A currency with no rate at all is a
`left_join_on` whose conversion is NULL (`Option<Decimal>`), never zero.

**Idempotent capture.** Look up the `idem_key` first (a failed INSERT burns a PostgreSQL sequence
value), insert on a miss, and answer a `unique_violation` with the winner's row. Rebuild
`payments.captured` from `sum(captures.amount)` in the same transaction; a CHECK
(`captured <= amount`) refuses an over-capture, the transaction rolls back whole, and the label is
`check_violation`. Drift between `sum(round(x))` and `round(sum(x))` is real money: decide which
one the ledger books, and round once.

## 414. Typed operator traits in the prelude

Every operator trait below is re-exported from `loco_orm::prelude::*`; import the prelude and call the method on a typed column. Each is a plain trait method, so a column of the wrong type does not compile.

- Geometry shapes: `BoxOps` (`height`), `CircleOps` (`diameter`), `CenterOps`, `AreaOps`, `LengthOps`, `PathOps` (`is_closed`), `VertexOps` (`npoints`), `LineRelations` (`perpendicular`), `ShapeRelations` (`same_as`, `translated_by`).
- Network: `NetFuncs` (`abbrev`, `diff`, `host_text`, `hostmask`, `masklen`, `netmask`, `strictly_holds`) and `MacOps`.
- Bit strings: `BitOps` (`concat_bits`, `set_bit`).
- Ranges: `RangeOps`, `RangePointOps` and `MultirangeOps` (`contains_range`, `overlaps_range`).
- Money: `MoneyOps` (`divided_by`).
- XML: `XmlOps` and `XmlText`.

```rust
use loco_orm::prelude::*;
# use loco_orm::pg::{BitString, Box2D};
# fn main() {}
# #[model(table_name = "shapes")]
# pub struct Shape { pub id: Id<Shape>, pub dims: Box2D }
# #[model(table_name = "flags")]
# pub struct Flags { pub id: Id<Flags>, pub mask: BitString }
# fn run() {

// the same shape for every trait: import the prelude, call on a typed column
let wide = Shape::dims.height().gt(10.0);
let bits = Flags::mask.set_bit(3, 1).concat_bits(Flags::mask);
# }
```

## 422. `hstore` columns: stores, arrays and store accessors

An `hstore` column is a typed `Hstore` (a map of text keys to optional text), an `hstore[]` column an
`HstoreArray`. A migration declares them with `t.hstore("tags")` / `t.hstore_array("payload")` after
`s.enable_extension("hstore")`. A column default is `.default_sql("''")` or a text store such as
`'"users"=>"read"'`. A store is compared by its entries, so the same keys in another order is not a change.

Rails' `store_accessor :settings, :language` over an `hstore` is a typed key projection, `Key::hstore`:

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::Key;
# use loco_orm::pg::Hstore;
# #[model(table_name = "hs_rows")]
# pub struct Row { pub id: Id<Row>, pub settings: Option<Hstore> }
# async fn run(db: &Db) -> Result<()> {
# let row: Row = any();
# let doc: Hstore = any();
const LANGUAGE: Key<Row, Hstore, Option<String>> =
    Key::hstore(Row::settings, |h| h.get("language").map(str::to_owned));
let change = row.change().set(Row::settings, doc);
change.will_save_change_to_key(LANGUAGE);        // Rails will_save_change_to_language?
change.attribute_change_key(LANGUAGE);           // Rails language_change
# Ok(()) }
```

## 423. Geometric columns read as Rails reads them

`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon` and `Circle` parse every text form Rails accepts
(`"(1, 2)"`, `"2.0, 3, 5.5, 7.0"`, `"<(5.3, 10.4), 2>"`, `"{2, 3, 5.5}"`) with `str::parse`, and
`Point::from([x, y])` is the array form. A blank string is no value (`parse_blank_as_none`). PostgreSQL
stores its own canonical text: a box is reordered to its upper-right corner first, a line given by two
points becomes `{a,b,c}`. A column default is `.default_sql("'(12.2,13.3)'")` and the schema dump keeps
the type and the default.

## 424. Hstore values cast, serialize and take a coder

`Hstore::from_iter` stringifies keys and values (`[("bool", true)]`, `[("number", 5)]` read back `"true"`,
`"5"`), as Rails casts a hash on assignment. `Hstore` is `Serialize`/`Deserialize`, so a record snapshot
round-trips through serde and the `Key::hstore` accessors keep working on the restored store. For a
typed value over an hstore column, implement `HstoreCodec` (`dump`/`load`) and declare the column as
`CodedHstore<MyCoder>`; the value is `.0` and the column is `Clone`. A point column also takes a
`Point { x, y }` literal or `Point::from((x, y))`.

## 425. Range columns read and write as Rails' do

`Option<PgRange<T>>` over `int4range`/`int8range`/`numrange`/`daterange`/`tsrange`/`tstzrange` (`i32`, `i64`,
`Decimal`, `NaiveDate`, `NaiveDateTime`, `DateTime<Utc>`) round-trips closed, half-open, endless, beginless and
empty ranges, with microseconds and BC years. PostgreSQL canonicalises discrete ranges: `1..=10` reads back as
`1..11`. An empty range is `Some(PgRange::empty())` (Rails reads `nil`), and `3..3` is written as it. Filter with
`Model::col.eq(range)` and `in_list([range])`, and assign with `change().set(Model::col, range).update_all()`.

## 428. Range text and time zones

`PgRange<T>` parses and prints PostgreSQL range text: `"[1,10)".parse::<PgRange<i32>>()`. `empty` is the empty range. An empty string, malformed text and an excluded lower bound are a typed `ParseError`; `parse_blank_as_none` reads an empty string as `None` for a nullable column, as Rails does; quoted bounds follow PostgreSQL. `PgRange<DateTime<FixedOffset>>` is a `tstzrange` and reads back at offset zero (the instant is kept). A typed range default dumps as `default_sql("'[1,10)'")` and round-trips.

## 433. Timestamp, datetime and decimal arrays

PostgreSQL array columns accept `Vec<NaiveDateTime>` (`timestamp[]`), `Vec<Timestamp>`
(`timestamptz[]`) and `Vec<Decimal>` (`numeric[]`), alongside the existing element types. They
bind, read back, render as array literals and load from YAML fixtures. SQLite has no arrays and
answers `Error::Unsupported`.

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# #[model(table_name = "prices")]
# pub struct Price {
#     pub id: Id<Price>,
#     pub at: Vec<NaiveDateTime>,
#     pub amounts: Vec<Decimal>,
# }
# async fn run(db: &Db, noon: NaiveDateTime, amount: Decimal) -> Result<()> {
Price::new().set(Price::at, vec![noon]).set(Price::amounts, vec![amount]).create().on(db).await?;
# Ok(()) }
```

## 434. Arrays with NULL elements

`Vec<Option<T>>` is a PostgreSQL array whose elements may be NULL, for every element type of
[section 30](#30-array-columns-postgresql).
It binds, reads back, renders as `{1,NULL,3}` and takes the same values as `Vec<T>`.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "holes")]
pub struct Hole {
    pub id: Id<Hole>,
    pub ints: Vec<Option<i32>>,
}
# async fn run(db: Db) -> Result<()> {
Hole::new().set(Hole::ints, vec![Some(1), None, Some(3)]).create().on(&db).await?;
# Ok(()) }
```

## 435. Two-dimensional arrays

`Vec<Vec<T>>` is a PostgreSQL `integer[][]` (or `text[][]`, `boolean[][]`, ...) for the element types
that PostgreSQL's binary format decodes directly: `i16`, `i32`, `i64`, `f32`, `f64`, `bool`, `String`,
`Uuid`. `Vec<Vec<Vec<T>>>` is the three-dimensional one. Rows must have equal length, as PostgreSQL requires; an empty vector is an empty array.
NULL elements in a grid are not supported. SQLite answers `Error::Unsupported`.

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[model(table_name = "grids")]
pub struct Grid {
    pub id: Id<Grid>,
    pub cells: Vec<Vec<i32>>,
}
# async fn run(db: Db) -> Result<()> {
Grid::new().set(Grid::cells, vec![vec![1, 2], vec![3, 4]]).create().on(&db).await?;
# Ok(()) }
```

## 436. Native PostgreSQL enums

`#[db_enum(native = "mood")]` maps the enum onto a PostgreSQL `CREATE TYPE mood AS ENUM (...)`
column. Writes cast to the type (`CAST($1 AS "mood")`), so INSERT, UPDATE and `eq`/`in_list` filters work;
reads decode the label. On SQLite the same model stores text. `Vec<Mood>` and `Vec<Option<Mood>>`
are `mood[]` columns. The model does not create the type: do that in a migration with `s.create_enum`
([section 219](#219-postgresql-enum-type-ddl)).

```rust
# use loco_orm::prelude::*;
# fn main() {}
#[db_enum(native = "mood")]
pub enum Mood { Happy, Sad }

#[model(table_name = "people")]
pub struct Person { pub id: Id<Person>, pub mood: Mood, pub past: Vec<Mood> }
# async fn run(db: Db) -> Result<()> {
Person::filter(Person::mood.eq(Mood::Sad)).all().on(&db).await?;
# Ok(()) }
```

## 456. The other PostgreSQL operator traits

Besides `RangeOps`, `GeometricOps` and `NetOps` ([section 201](#201-postgresql-value-types)), the prelude carries typed operator traits for the rest
of PostgreSQL's geometric, network, bit-string, multirange, XML and money functions. They are PostgreSQL
only: `to_sql(Dialect::Postgres)` shows the SQL without a connection, and running one on SQLite is
`Error::Unsupported`.

| Trait | Methods | Column types |
|---|---|---|
| `AreaOps`, `LengthOps` | `area`, `shape_length` | `box`/`path`/`circle`; `lseg`/`path` |
| `CenterOps`, `CircleOps`, `BoxOps` | `center`; `radius`, `diameter`; `width`, `height` | `circle`/`box`/`lseg`/`polygon`; `circle`; `box` |
| `PathOps`, `VertexOps` | `is_closed`, `is_open`; `npoints` | `path`; `path`/`polygon` |
| `ShapeRelations`, `LineRelations` | `intersects`, `strictly_left_of`, `strictly_right_of`, `same_as`, `translated_by`; `parallel`, `perpendicular` | any geometric type; `lseg`/`line` |
| `NetFuncs`, `MacOps` | `strictly_within`, `strictly_holds`, `family`, `masklen`, `host_text`, `abbrev`, `network`, `netmask`, `hostmask`, `plus`, `minus`, `diff`; `trunc`, `bit_and`, `bit_or`, `bit_not` | `inet`/`cidr`; `macaddr` |
| `BitOps` | `bit_and`, `bit_or`, `shift_right`, `concat_bits`, `bit_length`, `bit_count`, `get_bit`, `set_bit`, .. | `bit`/`bit varying` |
| `MultirangeOps` | `contains`, `contains_range`, `contains_value`, `contained_by`, `overlaps`, `overlaps_range`, .. | `PgMultirange<T>` |
| `XmlOps`, `XmlText` | `xpath_exists`, `xpath`; `is_well_formed_xml` | `xml`; `text` |
| `MoneyOps` | `plus`, `minus`, `times`, `divided_by`, `ratio`, `cash_words` | `money` |

Each method returns a typed expression (`Expr`) or a condition (`Cond`), so the result goes into `filter`,
`select` or `order` like any column. `translated_by` takes a `Point`; `ratio` is `money / money` as a
double, `divided_by` is `money / f64` as `money`.

`RangePointOps`, on every `PgRange<T>` column, is the half of the range operators that names the
range's *element*. `contains_value(v)` is `range @> v` (the value lies in the range), and `lower_bound()` /
`upper_bound()` are `lower(range)` / `upper(range)`, typed as the element and nullable (an unbounded or empty
range has no bound). `RangeOps` ([section 201](#201-postgresql-value-types)) compares a range with a range.

```rust
# use loco_orm::{prelude::*, Dialect};
# use loco_orm::pg::*;
# #[model(table_name = "spans")]
# pub struct Span { pub id: Id<Span>, pub r: Option<PgRange<i32>> }
# fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
let q = Span::query().filter(Span::r.contains_value(5));
let sql = q.select(Span::id).to_sql(Dialect::Postgres)?;
assert!(sql.contains("@>"), "{sql}");

let q = Span::query().order(Span::r.lower_bound().asc());
let sql = q.select(Span::id).to_sql(Dialect::Postgres)?;
assert!(sql.contains("lower("), "{sql}");
# Ok(())
# }
```

```rust
# use loco_orm::{prelude::*, Dialect};
# use loco_orm::pg::*;
# #[model(table_name = "shapes")]
# pub struct Shape {
#     pub id: Id<Shape>,
#     pub circle: Option<Circle>,
#     pub frame: Option<Box2D>,
#     pub route: Option<Path>,
#     pub edge: Option<LSeg>,
#     pub axis: Option<Line>,
#     pub ip: Option<Inet>,
#     pub mac: Option<MacAddr>,
#     pub flags: Option<BitString>,
#     pub doc: Option<Xml>,
#     pub note: Option<String>,
#     pub hours: Option<PgMultirange<i32>>,
#     pub price: Option<Money>,
# }
# fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
// Geometry: sizes, centres, paths and relations.
let q = Shape::query().select((
    Shape::frame.area(), Shape::route.shape_length(), Shape::circle.diameter(),
    Shape::frame.height(), Shape::frame.center(), Shape::route.npoints(),
)).filter(Shape::route.is_closed());
let text = q.to_sql(Dialect::Postgres)?;
assert!(text.contains("area(") && text.contains("height(") && text.contains("isclosed("));

let origin_shift = "(1,1)".parse::<Point>()?;
let q = Shape::query().filter(
    Shape::frame.translated_by(origin_shift).same_as("(0,0),(1,1)".parse::<Box2D>()?),
);
assert!(q.to_sql(Dialect::Postgres)?.contains("~="));

let q = Shape::query().filter(Shape::edge.perpendicular("[(0,0),(1,0)]".parse::<LSeg>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains("?-|"));

// Network: text forms, strictly-inside tests and address arithmetic.
let q = Shape::query().select((
    Shape::ip.masklen(), Shape::ip.host_text(), Shape::ip.abbrev(),
    Shape::ip.netmask(), Shape::ip.hostmask(),
)).filter(Shape::ip.strictly_holds("10.0.0.1".parse::<Inet>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains("masklen("));
let q = Shape::query().select(Shape::ip.diff("10.0.0.1".parse::<Inet>()?));
assert!(q.to_sql(Dialect::Postgres)?.contains(" - "));

// Bit strings: `||` and `set_bit`.
let q = Shape::query().select((
    Shape::flags.concat_bits("101".parse::<BitString>()?), Shape::flags.set_bit(0, 1),
));
assert!(q.to_sql(Dialect::Postgres)?.contains("set_bit("));

// Multiranges: a range member rather than a whole multirange.
let q = Shape::query()
    .filter(Shape::hours.contains_range(PgRange::from(1..3)))
    .filter(Shape::hours.overlaps_range(PgRange::from(2..9)));
let text = q.to_sql(Dialect::Postgres)?;
assert!(text.contains("@>") && text.contains("&&"));

// XML, MAC addresses and money.
let q = Shape::query()
    .filter(Shape::doc.xpath_exists("/a/b"))
    .filter(Shape::note.is_well_formed_xml());
assert!(q.to_sql(Dialect::Postgres)?.contains("xpath_exists("));
let q = Shape::query().select((Shape::mac.trunc(), Shape::price.divided_by(4.0)));
assert!(q.to_sql(Dialect::Postgres)?.contains("trunc("));
# Ok(()) }
```

## 501. Infinity strings

`Infinitable<T>` implements `FromStr`: `"infinity"` and `"-infinity"` become the infinities, as in Rails' string cast on a
date or datetime column (here in any case, there in lower case only), and anything else parses as `T`. Floats take
`"Infinity"`, `"-Infinity"` and `"NaN"` through `str::parse::<f64>()`. `timestamp` and `timestamptz` columns
(`Infinitable<NaiveDateTime>`, `Infinitable<Timestamp>`) round trip, filter and `update_all` like dates.

A time-zone-aware column that may be infinite is a `zone::InfinitableZoned`, an `Infinitable<TimeWithZone>`:
`InfinitableZoned::cast("infinity")` is the infinity, any other text is read in the current zone. `Zoned`,
`DateAttr` and `DateTimeAttr` have no infinity: casting `"infinity"`, `"-infinity"` or an infinite float to one of
them is `Error::ValueOutOfRange`, not NULL. `InfinitableZoned::cast` takes the words in lower case only, as Rails does.

## 502. Money casts, network dirty tracking

`Money::cast("$12.345.678,12")` is Rails' money string cast: either decimal mark, `$`, a leading `-` or
parentheses for a negative amount. In any other text it is the number the text starts with (`"12abc"` is 12), or zero. It runs in linear time, so a hostile
`"$,,,,,.11!"` costs nothing. `Cidr`/`Inet`/`MacAddr` parse once, so re-assigning the same address in another
spelling or case is not a change, while a changed prefix is.

## 503. PostgreSQL index operator classes

```rust
# use loco_orm::migrate::prelude::*;
# fn run(s: &mut Schema) {
s.add_index("things", ["name"]).opclass("name", "text_pattern_ops");
// CREATE INDEX ... ON "things" ("name" text_pattern_ops)
# }
```

`opclass(column, class)` is Rails' `opclass: { name: :text_pattern_ops }`. Reflection (`schema().indexes`)
reads the class back from `pg_opclass` and reports only non-default ones, and `dump_schema` writes
`.opclass("name", "text_pattern_ops")`. SQLite has no operator classes, so the option is ignored there.
The class is a name (`schema.name` too) with optional parameters, `gist_trgm_ops(siglen=32)`; anything else is
`Error::Configuration`.

## 517. Building a small tracker: the pieces a Rails developer reaches for first

The pieces a project tracker with issues, labels and comments needs, and where each is described.

| Rails | Loco | Where |
|---|---|---|
| `belongs_to :project, counter_cache: true` | `#[belongs_to(project: Project, counter_cache = issues_count)]` on the child, bare `#[has_many(issues: Issue, counter_cache)]` on the parent | [associations, section 8.2](associations.md#82-counter-caches-touch-dependent--and-transactions) |
| `enum :state, {..}` | `#[db_enum(text)]` (stored as `snake_case`: `InProgress` is `"in_progress"`), a `CHECK` from `t.enum_text(..)` | [models-and-types, section 17](models-and-types.md#17-enums) |
| `belongs_to :assignee, optional: true` | `#[belongs_to(assignee: User, optional)]`, key `Option<Id<User>>`; `.set(Issue::assignee_id, None::<Id<User>>)` unassigns | [associations, section 2.1](associations.md#21-belongs_to) |
| `has_and_belongs_to_many :labels` | `#[has_and_belongs_to_many(labels: Label, join_table = "issues_labels")]` on both sides, `s.create_join_table` in the migration | [associations, section 2.6](associations.md#26-has_and_belongs_to_many) |
| `default_scope { where(deleted_at: nil) }` | `#[soft_delete] deleted_at: Option<Timestamp>`; `with_deleted()`, `only_deleted()`, `restore` | [writes, section 115](writes.md#115-soft-delete) |
| `where("lower(title) like ?", ..)` | `Issue::title.ilike("%login%")`, `lower(col).contains(..)` | [querying, section 3.1](querying.md#31-comparisons) |
| `.page(2).per(20)` (kaminari) | `.order(..).paginate(2, 20).on(db)`: a `Page` with `items`, `page`, `total_pages`, `total_items` | [basics, section 17](basics.md#17-pagination) |
| `update_all("n = n + 1")` | `.change().set(Issue::n, Issue::n + 1).update_all().on(db)`; `.touch()` also stamps `updated_at` | [basics, section 5.3](basics.md#53-update) |
| `Project.reset_counters(id, :issues)` | `Project::counters([id]).reset(Project::issues).update().on(db)` | [associations, section 8.2](associations.md#82-counter-caches-touch-dependent--and-transactions) |
| `rename_column`, `change_column` | `s.rename_column(..)`, `s.change_table(.., \|t\| t.change(..).from(..))`, `t.change_default(col, from, to)` | [migrations, section 3.7](migrations.md#37-changing-tables) |

State transitions are plain methods on the model (fat model, thin controller). The table of allowed moves
is a `match`; an illegal move is a `ValidationErrors` with a base error, so callers handle it exactly
like a failed `create`. A helper that writes one model takes `&impl Writes<Model>` and runs on the pool
or in a transaction alike; `db.now()` is the clock `created_at` uses.

```rust
# fn main() {}
use loco_orm::prelude::*;
use loco_orm::error::ValidationErrors;

#[db_enum(text)]
pub enum Stage { Open, InProgress, Closed }

#[model(table_name = "t517_tickets")]
pub struct Ticket {
    pub id: Id<Ticket>,
    pub stage: Stage,
    pub closed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Ticket {
    /// open -> in_progress -> closed, and closed -> open; `closed_at` follows the stage.
    pub async fn advance(&self, to: Stage, db: &impl Writes<Ticket>) -> Result<Ticket> {
        let allowed = matches!(
            (self.stage, to),
            (Stage::Open, Stage::InProgress) | (Stage::InProgress, Stage::Closed) | (Stage::Closed, Stage::Open)
        );
        if !allowed {
            let mut errors = ValidationErrors::new();
            errors.add_base("ticket", "cannot change stage like that");
            return Err(Error::Validation(errors));
        }
        let closed_at = (to == Stage::Closed).then(|| db.now());
        self.change().set(Ticket::stage, to).set(Ticket::closed_at, closed_at).update().on(db).await
    }
}
```

Worth knowing: a field called `key` collides with a
model verb (`#[column(name = "key")]` on a field named otherwise); a soft `destroy` keeps habtm join rows so
`restore` returns the labels; a bulk soft `delete_all` moves no counter cache ([writes, section 115](writes.md#115-soft-delete)); `#[model(..)]`
errors list `timestamps`, `record_timestamps`, `validate` and `implicit_order_column`.

## 512. Editing an array column

Rails' `x.tags << "three"; x.save!` changes the array in place. A record here never changes, so copy the array, edit
the copy and set it on a changeset; the changeset compares it with the stored row and updates only if it differs.

```rust
# use loco_orm::prelude::*;
# fn main() {}
# #[model(table_name = "st_posts")]
# pub struct Post { pub id: Id<Post>, pub tags: Vec<String> }
# async fn run(db: Db, x: Post) -> Result<()> {
let mut tags = x.tags.clone();
tags.push("three".to_string());
let change = x.change().set(Post::tags, tags);
assert!(change.has_changes_to_save());
let x = change.update().on(&db).await?;
# Ok(()) }
```

## 515. `tsvector` and domain columns

```rust
# use std::{collections::BTreeMap, time::Duration};
# use loco_orm::{prelude::*, guide::bookstore::*};
# use loco_orm::guide::bookstore::worlds::*;
# use loco_orm::{Graph, Clause, Destroy, ConnectOptions, CacheStats, RelationInfo, Window, BatchOrder, loaded_batches, explain_collected, ExplainRegistry, DeprecatedAssociations, DeprecationMode, TransactionEvent, NestedMany, Signing, MessageVerifiers, Composed, Callbacks, Chain, Op, excluded, Preloader, Readonly, Draft, Isolation, Retry, TxOptions, Synchronous, raw};
# fn main() {}
# use loco_orm::pg::Tsvector;
# #[model(table_name = "tsv_docs")]
# pub struct Doc { pub id: Id<Doc>, pub body_tsv: Option<Tsvector> }
# async fn run(db: &Db) -> Result<()> {
use loco_orm::pg::Tsvector;

// A `tsvector` column is a typed field; migration spelling is `t.tsvector("body_tsv")`.
Doc::new().set(Doc::body_tsv, Tsvector::new("'a':1A,3 'b':2")).create().on(db).await?;
# Ok(()) }
```

A column of a `CREATE DOMAIN` type reads and writes as its base type (a `text` domain is a `String`).
