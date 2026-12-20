//! PostgreSQL value types (D960): ranges, geometric types, `money`, network addresses and
//! infinite dates round-trip through a model; every one is `Unsupported` on SQLite.
//! Behaviour runs on Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::Bound;

use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d960_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub r4: Option<PgRange<i32>>,
    pub r8: Option<PgRange<i64>>,
    pub dr: Option<PgRange<Date>>,
    pub pt: Option<Point>,
    pub cost: Option<Money>,
    pub ip: Option<Inet>,
    pub net: Option<Cidr>,
    pub mac: Option<MacAddr>,
    pub seen: Option<Infinitable<Date>>,
}

const DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d960_things",
    "CREATE TABLE d960_things (id bigserial PRIMARY KEY, name text NOT NULL, r4 int4range, \
     r8 int8range, dr daterange, pt point, cost money, ip inet, net cidr, mac macaddr, \
     seen date)",
];

const fn d(y: i32, m: u32, day: u32) -> Date {
    Date::from_ymd_opt(y, m, day).unwrap()
}

static LOCK: scratch::Serial = scratch::Serial::new("d960_features_LOCK");

/// The tests share one table; the guard serialises them.
async fn db() -> Option<(Db, scratch::SerialGuard)> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d960_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    let guard = LOCK.lock().await;
    let db = Db::connect(&url).await.unwrap();
    for statement in DDL {
        raw::execute(statement).run().on(&db).await.unwrap();
    }
    Some((db, guard))
}

#[tokio::test]
async fn sqlite_refuses() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE d960_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, r4 TEXT, r8 TEXT, dr TEXT, pt TEXT, cost TEXT, ip TEXT, net TEXT, mac TEXT, seen TEXT)")
        .run().on(&db)
        .await?;
    let err = Thing::new()
        .set(Thing::name, "x")
        .set(Thing::r4, PgRange::from(1..5))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    let err = Thing::new()
        .set(Thing::name, "x")
        .set(Thing::pt, Point::new(1.0, 2.0))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    Ok(())
}

#[tokio::test]
async fn range_round_trip() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    let t = Thing::new()
        .set(Thing::name, "r")
        .set(Thing::r4, PgRange::from(1..5))
        .set(Thing::r8, PgRange::from(10..=20))
        .set(Thing::dr, PgRange::from(d(2024, 1, 1)..d(2024, 2, 1)))
        .create()
        .on(&db)
        .await?;
    let t = Thing::find(t.id).on(&db).await?;
    assert_eq!(t.r4, Some(PgRange::from(1..5)));
    // Discrete ranges are canonicalised to `[lower, upper)`.
    assert_eq!(t.r8, Some(PgRange::from(10..21)));
    assert_eq!(t.dr, Some(PgRange::from(d(2024, 1, 1)..d(2024, 2, 1))));
    Ok(())
}

#[tokio::test]
async fn range_edges() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    let empty = Thing::new()
        .set(Thing::name, "e")
        .set(Thing::r4, PgRange::empty())
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(empty.id).on(&db).await?.r4,
        Some(PgRange::Empty)
    );
    let unbounded = Thing::new()
        .set(Thing::name, "u")
        .set(Thing::r4, PgRange::from(..))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(unbounded.id).on(&db).await?.r4,
        Some(PgRange::new(Bound::Unbounded, Bound::Unbounded))
    );
    let open_up = Thing::new()
        .set(Thing::name, "o")
        .set(Thing::r4, PgRange::from(5..))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(open_up.id).on(&db).await?.r4,
        Some(PgRange::new(Bound::Included(5), Bound::Unbounded))
    );
    let null = Thing::new().set(Thing::name, "n").create().on(&db).await?;
    assert_eq!(Thing::find(null.id).on(&db).await?.r4, None);
    let big = Thing::new()
        .set(Thing::name, "big")
        .set(
            Thing::r8,
            PgRange::new(Bound::Included(i64::MIN + 1), Bound::Excluded(i64::MAX)),
        )
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(big.id).on(&db).await?.r8,
        Some(PgRange::new(
            Bound::Included(i64::MIN + 1),
            Bound::Excluded(i64::MAX)
        ))
    );
    Ok(())
}

#[tokio::test]
async fn geometric_round_trip() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    let t = Thing::new()
        .set(Thing::name, "p")
        .set(Thing::pt, Point::new(1.5, -2.25))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(t.id).on(&db).await?.pt,
        Some(Point::new(1.5, -2.25))
    );
    let zero = Thing::new()
        .set(Thing::name, "z")
        .set(Thing::pt, Point::new(0.0, 0.0))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(zero.id).on(&db).await?.pt,
        Some(Point::new(0.0, 0.0))
    );
    let big = Thing::new()
        .set(Thing::name, "b")
        .set(Thing::pt, Point::new(1e300, -1e-300))
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Thing::find(big.id).on(&db).await?.pt,
        Some(Point::new(1e300, -1e-300))
    );
    Ok(())
}

#[tokio::test]
async fn money_round_trip() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    for (name, amount) in [
        ("a", "12.34"),
        ("neg", "-0.05"),
        ("zero", "0.00"),
        ("big", "92233720368547758.07"),
    ] {
        let value = Money(amount.parse().unwrap());
        let t = Thing::new()
            .set(Thing::name, name)
            .set(Thing::cost, value)
            .create()
            .on(&db)
            .await?;
        assert_eq!(Thing::find(t.id).on(&db).await?.cost, Some(value), "{name}");
    }
    Ok(())
}

#[tokio::test]
async fn network_round_trip() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    let v4 = Inet::host(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)));
    let v6 = Inet {
        addr: IpAddr::V6(Ipv6Addr::LOCALHOST),
        prefix: 64,
    };
    let net = Cidr {
        addr: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)),
        prefix: 8,
    };
    let mac = MacAddr([0x08, 0x00, 0x2b, 0x01, 0x02, 0x03]);
    let a = Thing::new()
        .set(Thing::name, "a")
        .set(Thing::ip, v4)
        .set(Thing::net, net)
        .set(Thing::mac, mac)
        .create()
        .on(&db)
        .await?;
    let a = Thing::find(a.id).on(&db).await?;
    assert_eq!((a.ip, a.net, a.mac), (Some(v4), Some(net), Some(mac)));
    let b = Thing::new()
        .set(Thing::name, "b")
        .set(Thing::ip, v6)
        .create()
        .on(&db)
        .await?;
    let b = Thing::find(b.id).on(&db).await?;
    assert_eq!((b.ip, b.net, b.mac), (Some(v6), None, None));
    Ok(())
}

#[tokio::test]
async fn infinity_round_trip() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    for (name, value) in [
        ("pos", Infinitable::Infinity),
        ("neg", Infinitable::NegInfinity),
        ("fin", Infinitable::Finite(d(2024, 2, 29))),
        ("epoch", Infinitable::Finite(d(2000, 1, 1))),
        ("old", Infinitable::Finite(d(1900, 1, 1))),
    ] {
        let t = Thing::new()
            .set(Thing::name, name)
            .set(Thing::seen, value)
            .create()
            .on(&db)
            .await?;
        assert_eq!(Thing::find(t.id).on(&db).await?.seen, Some(value), "{name}");
    }
    Ok(())
}

#[model(table_name = "d960_shapes")]
pub struct Shape {
    pub id: Id<Shape>,
    pub name: String,
    pub tsr: Option<PgRange<NaiveDateTime>>,
    pub tzr: Option<PgRange<Timestamp>>,
    pub num: Option<PgRange<Decimal>>,
    pub line: Option<Line>,
    pub seg: Option<LSeg>,
    pub bx: Option<Box2D>,
    pub path: Option<Path>,
    pub poly: Option<Polygon>,
    pub circle: Option<Circle>,
    pub ts: Option<Infinitable<NaiveDateTime>>,
    pub tz: Option<Infinitable<Timestamp>>,
}

static SHAPES: scratch::Serial = scratch::Serial::new("d960_features_SHAPES");

async fn shapes() -> Option<(Db, scratch::SerialGuard)> {
    let Ok(url) = crate::common::pg_url() else {
        return None;
    };
    let guard = SHAPES.lock().await;
    let db = Db::connect(&url).await.unwrap();
    for statement in [
        "DROP TABLE IF EXISTS d960_shapes",
        "CREATE TABLE d960_shapes (id bigserial PRIMARY KEY, name text NOT NULL, tsr tsrange, \
         tzr tstzrange, num numrange, line line, seg lseg, bx box, path path, poly polygon, \
         circle circle, ts timestamp, tz timestamptz)",
    ] {
        raw::execute(statement).run().on(&db).await.unwrap();
    }
    Some((db, guard))
}

const fn at(y: i32, m: u32, day: u32, h: u32) -> NaiveDateTime {
    d(y, m, day).and_hms_opt(h, 30, 15).unwrap()
}

#[tokio::test]
async fn timestamp_and_numeric_ranges() -> Result<()> {
    let Some((db, _guard)) = shapes().await else {
        return Ok(());
    };
    let tsr = PgRange::new(
        Bound::Included(at(2024, 1, 1, 9)),
        Bound::Excluded(at(2024, 1, 1, 17)),
    );
    let tzr = PgRange::new(
        Bound::Excluded(at(2024, 1, 1, 9).and_utc()),
        Bound::Included(at(2024, 1, 2, 9).and_utc()),
    );
    let num = PgRange::new(
        Bound::Included("0.5".parse::<Decimal>().unwrap()),
        Bound::Excluded("1234567.125".parse().unwrap()),
    );
    let s = Shape::new()
        .set(Shape::name, "r")
        .set(Shape::tsr, tsr.clone())
        .set(Shape::tzr, tzr.clone())
        .set(Shape::num, num.clone())
        .create()
        .on(&db)
        .await?;
    let s = Shape::find(s.id).on(&db).await?;
    assert_eq!((s.tsr, s.tzr, s.num), (Some(tsr), Some(tzr), Some(num)));
    // Negative and many-digit numerics.
    let neg = PgRange::new(
        Bound::Excluded("-0.0001".parse::<Decimal>().unwrap()),
        Bound::Included("100000000.000000001".parse().unwrap()),
    );
    let s = Shape::new()
        .set(Shape::name, "n")
        .set(Shape::num, neg.clone())
        .create()
        .on(&db)
        .await?;
    assert_eq!(Shape::find(s.id).on(&db).await?.num, Some(neg));
    Ok(())
}

#[tokio::test]
async fn every_geometric_type() -> Result<()> {
    let Some((db, _guard)) = shapes().await else {
        return Ok(());
    };
    let p = |x, y| Point::new(x, y);
    let line = Line {
        a: 1.0,
        b: -1.0,
        c: 0.5,
    };
    let seg = LSeg {
        start: p(0.0, 0.0),
        end: p(3.0, 4.0),
    };
    let bx = Box2D {
        upper_right: p(4.0, 5.0),
        lower_left: p(1.0, 2.0),
    };
    let open = Path {
        closed: false,
        points: vec![p(0.0, 0.0), p(1.0, 1.0), p(2.0, 0.0)],
    };
    let closed = Path {
        closed: true,
        points: vec![p(0.0, 0.0), p(1.0, 1.0), p(2.0, 0.0)],
    };
    let poly = Polygon {
        points: vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)],
    };
    let circle = Circle {
        center: p(1.0, 1.0),
        radius: 2.5,
    };
    let a = Shape::new()
        .set(Shape::name, "a")
        .set(Shape::line, line)
        .set(Shape::seg, seg)
        .set(Shape::bx, bx)
        .set(Shape::path, open.clone())
        .set(Shape::poly, poly.clone())
        .set(Shape::circle, circle)
        .create()
        .on(&db)
        .await?;
    let a = Shape::find(a.id).on(&db).await?;
    assert_eq!(
        (a.line, a.seg, a.bx, a.path, a.poly, a.circle),
        (
            Some(line),
            Some(seg),
            Some(bx),
            Some(open),
            Some(poly),
            Some(circle)
        )
    );
    let b = Shape::new()
        .set(Shape::name, "b")
        .set(Shape::path, closed.clone())
        .create()
        .on(&db)
        .await?;
    assert_eq!(Shape::find(b.id).on(&db).await?.path, Some(closed));
    // A box given in any corner order is stored upper-right first.
    let flipped = Box2D {
        upper_right: p(1.0, 2.0),
        lower_left: p(4.0, 5.0),
    };
    let c = Shape::new()
        .set(Shape::name, "c")
        .set(Shape::bx, flipped)
        .create()
        .on(&db)
        .await?;
    assert_eq!(Shape::find(c.id).on(&db).await?.bx, Some(bx));
    // The empty polygon is not a valid value; one point is.
    let one = Polygon {
        points: vec![p(1.0, 1.0)],
    };
    let e = Shape::new()
        .set(Shape::name, "e")
        .set(Shape::poly, one.clone())
        .create()
        .on(&db)
        .await?;
    assert_eq!(Shape::find(e.id).on(&db).await?.poly, Some(one));
    Ok(())
}

#[tokio::test]
async fn timestamp_infinity() -> Result<()> {
    let Some((db, _guard)) = shapes().await else {
        return Ok(());
    };
    for (name, ts, tz) in [
        ("pos", Infinitable::Infinity, Infinitable::Infinity),
        ("neg", Infinitable::NegInfinity, Infinitable::NegInfinity),
        (
            "fin",
            Infinitable::Finite(at(2024, 2, 29, 12)),
            Infinitable::Finite(at(2024, 2, 29, 12).and_utc()),
        ),
        (
            "mixed",
            Infinitable::Finite(at(1999, 12, 31, 23)),
            Infinitable::Infinity,
        ),
    ] {
        let s = Shape::new()
            .set(Shape::name, name)
            .set(Shape::ts, ts)
            .set(Shape::tz, tz)
            .create()
            .on(&db)
            .await?;
        let s = Shape::find(s.id).on(&db).await?;
        assert_eq!((s.ts, s.tz), (Some(ts), Some(tz)), "{name}");
    }
    // Infinity orders after every date, and filters like one.
    let later = Shape::query()
        .filter(Shape::ts.gt(Infinitable::Finite(at(2024, 1, 1, 0))))
        .count()
        .on(&db)
        .await?;
    assert_eq!(later, 2);
    let none = Shape::query()
        .filter(Shape::ts.eq(Infinitable::Infinity))
        .count()
        .on(&db)
        .await?;
    assert_eq!(none, 1);
    Ok(())
}

#[tokio::test]
async fn range_operators() -> Result<()> {
    let Some((db, _guard)) = db().await else {
        return Ok(());
    };
    for (name, r) in [("a", 1..5), ("b", 3..8), ("c", 10..20)] {
        Thing::new()
            .set(Thing::name, name)
            .set(Thing::r4, PgRange::from(r))
            .create()
            .on(&db)
            .await?;
    }
    let names = |q: Query<Thing>| async {
        let mut rows: Vec<String> = q.all().on(&db).await?.into_iter().map(|t| t.name).collect();
        rows.sort();
        Ok::<_, Error>(rows)
    };
    assert_eq!(
        names(Thing::query().filter(Thing::r4.contains_value(4))).await?,
        ["a", "b"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.contains_value(5))).await?,
        ["b"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.overlaps(PgRange::from(4..11)))).await?,
        ["a", "b", "c"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.contains(PgRange::from(3..4)))).await?,
        ["a", "b"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.contained_by(PgRange::from(0..9)))).await?,
        ["a", "b"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.strictly_left_of(PgRange::from(9..30)))).await?,
        ["a", "b"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.strictly_right_of(PgRange::from(0..3)))).await?,
        ["b", "c"]
    );
    assert_eq!(
        names(Thing::query().filter(Thing::r4.adjacent_to(PgRange::from(5..6)))).await?,
        ["a"]
    );
    // NULL is in none of them.
    Thing::new()
        .set(Thing::name, "null")
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        names(Thing::query().filter(Thing::r4.overlaps(PgRange::from(..)))).await?,
        ["a", "b", "c"]
    );
    Ok(())
}

#[tokio::test]
async fn geometric_and_network_operators() -> Result<()> {
    let Some((db, _guard)) = shapes().await else {
        return Ok(());
    };
    let poly = Polygon {
        points: vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(4.0, 4.0),
            Point::new(0.0, 4.0),
        ],
    };
    let circle = Circle {
        center: Point::new(10.0, 10.0),
        radius: 1.0,
    };
    Shape::new()
        .set(Shape::name, "poly")
        .set(Shape::poly, poly)
        .set(Shape::circle, circle)
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Shape::query()
            .filter(Shape::poly.contains_point(Point::new(1.0, 1.0)))
            .count()
            .on(&db)
            .await?,
        1
    );
    assert_eq!(
        Shape::query()
            .filter(Shape::poly.contains_point(Point::new(5.0, 1.0)))
            .count()
            .on(&db)
            .await?,
        0
    );
    assert_eq!(
        Shape::query()
            .filter(Shape::circle.contains_point(Point::new(10.5, 10.0)))
            .count()
            .on(&db)
            .await?,
        1
    );
    let near = Shape::query()
        .filter(
            Shape::circle
                .distance(Circle {
                    center: Point::new(13.0, 10.0),
                    radius: 1.0,
                })
                .lt(1.5),
        )
        .count()
        .on(&db)
        .await?;
    assert_eq!(near, 1); // edge-to-edge gap is 3 - 1 - 1 = 1
    let far = Shape::query()
        .filter(
            Shape::circle
                .distance(Circle {
                    center: Point::new(13.0, 10.0),
                    radius: 1.0,
                })
                .lt(0.5),
        )
        .count()
        .on(&db)
        .await?;
    assert_eq!(far, 0);
    let (db, _guard) = db_things().await;
    let net = Cidr {
        addr: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0)),
        prefix: 8,
    };
    Thing::new()
        .set(Thing::name, "in")
        .set(
            Thing::ip,
            Inet::host(IpAddr::V4(Ipv4Addr::new(10, 1, 2, 3))),
        )
        .create()
        .on(&db)
        .await?;
    Thing::new()
        .set(Thing::name, "out")
        .set(
            Thing::ip,
            Inet::host(IpAddr::V4(Ipv4Addr::new(11, 1, 2, 3))),
        )
        .create()
        .on(&db)
        .await?;
    let hits: Vec<String> = Thing::query()
        .filter(Thing::ip.within(Inet {
            addr: net.addr,
            prefix: net.prefix,
        }))
        .all()
        .on(&db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(hits, ["in"]);
    Ok(())
}

async fn db_things() -> (Db, scratch::SerialGuard) {
    db().await.unwrap()
}

fn snap(
    name: &str,
    build: impl Fn(loco_orm::Dialect) -> Result<String>,
    sqlite: &str,
    postgres: &str,
) {
    use loco_orm::Dialect;
    let s = build(Dialect::Sqlite).unwrap_or_else(|e| format!("error: {e}"));
    let p = build(Dialect::Postgres).unwrap_or_else(|e| format!("error: {e}"));
    assert!(
        s.starts_with(sqlite) && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn operator_sql_snapshots() {
    snap(
        "range contains_value",
        |d| {
            Thing::query()
                .filter(Thing::r4.contains_value(4))
                .select(Thing::id)
                .to_sql(d)
        },
        "error:",
        r#"SELECT "d960_things"."id" FROM "d960_things" WHERE "d960_things"."r4" @> $1"#,
    );
    snap(
        "inet within",
        |d| {
            Thing::query()
                .filter(Thing::ip.within(Inet::host(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))))
                .select(Thing::id)
                .to_sql(d)
        },
        "error:",
        r#"SELECT "d960_things"."id" FROM "d960_things" WHERE "d960_things"."ip" <<= CAST($1 AS inet)"#,
    );
    snap(
        "money compare",
        |d| {
            Thing::query()
                .filter(Thing::cost.gt(Money("1.50".parse().unwrap())))
                .select(Thing::id)
                .to_sql(d)
        },
        "error:",
        r#"SELECT "d960_things"."id" FROM "d960_things" WHERE "d960_things"."cost" > CAST(CAST($1 AS numeric) AS money)"#,
    );
}

#[model(table_name = "d960_stores")]
pub struct Store {
    pub id: Id<Store>,
    pub name: String,
    pub attrs: Option<Hstore>,
}

/// hstore is an extension; a server without it (or one whose library cannot load) skips.
#[tokio::test]
async fn hstore_round_trip_and_operators() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    if raw::execute("CREATE EXTENSION IF NOT EXISTS hstore")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        eprintln!("d960: hstore extension unavailable on this server; skipped");
        return Ok(());
    }
    raw::execute("DROP TABLE IF EXISTS d960_stores")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d960_stores (id bigserial PRIMARY KEY, name text NOT NULL, attrs hstore)",
    )
    .run()
    .on(&db)
    .await?;
    let tricky = Hstore::new()
        .with("k\"q", "v\\b")
        .with_null("n")
        .with("é", "ü")
        .with("", "");
    let s = Store::new()
        .set(Store::name, "a")
        .set(Store::attrs, tricky.clone())
        .create()
        .on(&db)
        .await?;
    assert_eq!(Store::find(s.id).on(&db).await?.attrs, Some(tricky));
    Store::new()
        .set(Store::name, "b")
        .set(Store::attrs, Hstore::new().with("color", "red"))
        .create()
        .on(&db)
        .await?;
    Store::new()
        .set(Store::name, "none")
        .create()
        .on(&db)
        .await?;
    assert_eq!(
        Store::query()
            .filter(Store::attrs.has_key("color"))
            .count()
            .on(&db)
            .await?,
        1
    );
    assert_eq!(
        Store::query()
            .filter(Store::attrs.contains(Hstore::new().with("color", "red")))
            .count()
            .on(&db)
            .await?,
        1
    );
    assert_eq!(
        Store::query()
            .filter(Store::attrs.value("color").eq("red"))
            .count()
            .on(&db)
            .await?,
        1
    );
    // Leave the shared database as found: the schema-dump tests expect no extensions.
    raw::execute("DROP TABLE d960_stores").run().on(&db).await?;
    raw::execute("DROP EXTENSION IF EXISTS hstore")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
