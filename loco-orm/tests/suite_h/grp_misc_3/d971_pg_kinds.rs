//! D971: operators of the box, lseg, line and path types, NULL in every PostgreSQL-only column,
//! and `DbColumn::pg_kind` reflection (arrays included). Runs on Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::net::{IpAddr, Ipv4Addr};

use loco_orm::migrate::reflect::PgKind;
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d971_kinds")]
pub struct Kind {
    pub id: Id<Kind>,
    pub name: String,
    pub pt: Option<Point>,
    pub ln: Option<Line>,
    pub seg: Option<LSeg>,
    pub bx: Option<Box2D>,
    pub pa: Option<Path>,
    pub poly: Option<Polygon>,
    pub circ: Option<Circle>,
    pub cost: Option<Money>,
    pub ip: Option<Inet>,
    pub net: Option<Cidr>,
    pub mac: Option<MacAddr>,
    pub r4: Option<PgRange<i32>>,
    pub dr: Option<PgRange<Date>>,
}

static LOCK: scratch::Serial = scratch::Serial::new("d971_pg_kinds_LOCK");

async fn db() -> Option<(Db, scratch::SerialGuard)> {
    // The process schema, not `pg_test_url`: this test creates an extension (see `pg_test_url`).
    let url = crate::common::pg_url().ok()?;
    let guard = LOCK.lock().await;
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS d971_kinds",
        "CREATE TABLE d971_kinds (id bigserial PRIMARY KEY, name text NOT NULL, pt point, \
         ln line, seg lseg, bx box, pa path, poly polygon, circ circle, cost money, ip inet, \
         net cidr, mac macaddr, r4 int4range, dr daterange)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    Some((db, guard))
}

const fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

const fn bx(x1: f64, y1: f64, x2: f64, y2: f64) -> Box2D {
    Box2D {
        upper_right: p(x2, y2),
        lower_left: p(x1, y1),
    }
}

#[tokio::test]
async fn box_lseg_line_path_operators() -> Result<()> {
    let Some((db, _g)) = db().await else {
        return Ok(());
    };
    Kind::new()
        .set(Kind::name, "a")
        .set(Kind::bx, bx(0.0, 0.0, 4.0, 4.0))
        .set(
            Kind::seg,
            LSeg {
                start: p(0.0, 0.0),
                end: p(3.0, 4.0),
            },
        )
        .set(
            Kind::ln,
            Line {
                a: 1.0,
                b: -1.0,
                c: 0.0,
            },
        )
        .set(
            Kind::pa,
            Path {
                closed: false,
                points: vec![p(0.0, 0.0), p(1.0, 1.0)],
            },
        )
        .create()
        .on(&db)
        .await?;
    let n = |c: Cond<Kind>| {
        let db = &db;
        async move { Kind::query().filter(c).count().on(db).await }
    };
    // box: contains, contained_by, overlaps, contains_point, distance
    assert_eq!(n(Kind::bx.contains(bx(1.0, 1.0, 2.0, 2.0))).await?, 1);
    assert_eq!(n(Kind::bx.contains(bx(1.0, 1.0, 9.0, 9.0))).await?, 0);
    assert_eq!(n(Kind::bx.contained_by(bx(-1.0, -1.0, 5.0, 5.0))).await?, 1);
    assert_eq!(n(Kind::bx.contained_by(bx(1.0, 1.0, 2.0, 2.0))).await?, 0);
    assert_eq!(n(Kind::bx.overlaps(bx(3.0, 3.0, 6.0, 6.0))).await?, 1);
    assert_eq!(n(Kind::bx.overlaps(bx(5.0, 5.0, 6.0, 6.0))).await?, 0);
    assert_eq!(n(Kind::bx.contains_point(p(2.0, 2.0))).await?, 1);
    assert_eq!(n(Kind::bx.contains_point(p(9.0, 2.0))).await?, 0);
    // box to box is the distance between the centres: 5.5
    assert_eq!(
        n(Kind::bx.distance(bx(7.0, 0.0, 8.0, 4.0)).gt(5.4)).await?,
        1
    );
    assert_eq!(
        n(Kind::bx.distance(bx(7.0, 0.0, 8.0, 4.0)).gt(5.6)).await?,
        0
    );
    // lseg to lseg: 7 apart
    let far = LSeg {
        start: p(10.0, 0.0),
        end: p(10.0, 4.0),
    };
    assert_eq!(n(Kind::seg.distance(far).gt(6.9)).await?, 1);
    assert_eq!(n(Kind::seg.distance(far).lt(7.1)).await?, 1);
    assert_eq!(n(Kind::seg.distance(far).lt(6.9)).await?, 0);
    // parallel lines 5 / sqrt(2) apart
    let other = Line {
        a: 1.0,
        b: -1.0,
        c: 5.0,
    };
    assert_eq!(n(Kind::ln.distance(other).gt(3.5)).await?, 1);
    assert_eq!(n(Kind::ln.distance(other).gt(3.6)).await?, 0);
    // path to path
    let far_path = Path {
        closed: false,
        points: vec![p(5.0, 5.0), p(6.0, 6.0)],
    };
    assert_eq!(n(Kind::pa.distance(far_path.clone()).gt(5.6)).await?, 1);
    assert_eq!(n(Kind::pa.distance(far_path).gt(5.7)).await?, 0);
    Ok(())
}

#[tokio::test]
async fn null_in_every_type() -> Result<()> {
    let Some((db, _g)) = db().await else {
        return Ok(());
    };
    let none = Kind::new().set(Kind::name, "none").create().on(&db).await?;
    let none = Kind::find(none.id).on(&db).await?;
    assert!(
        none.pt.is_none()
            && none.ln.is_none()
            && none.seg.is_none()
            && none.bx.is_none()
            && none.pa.is_none()
            && none.poly.is_none()
            && none.circ.is_none()
            && none.cost.is_none()
            && none.ip.is_none()
            && none.net.is_none()
            && none.mac.is_none()
            && none.r4.is_none()
            && none.dr.is_none()
    );
    Kind::new()
        .set(Kind::name, "some")
        .set(Kind::pt, p(1.0, 2.0))
        .set(Kind::bx, bx(0.0, 0.0, 1.0, 1.0))
        .set(Kind::ip, Inet::host(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))))
        .set(Kind::r4, PgRange::from(1..5))
        .create()
        .on(&db)
        .await?;
    let nulls = |c: Cond<Kind>| {
        let db = &db;
        async move { Kind::query().filter(c).count().on(db).await }
    };
    assert_eq!(nulls(Kind::pt.is_null()).await?, 1);
    assert_eq!(nulls(Kind::ln.is_null()).await?, 2);
    assert_eq!(nulls(Kind::seg.is_null()).await?, 2);
    assert_eq!(nulls(Kind::bx.is_null()).await?, 1);
    assert_eq!(nulls(Kind::pa.is_null()).await?, 2);
    assert_eq!(nulls(Kind::poly.is_null()).await?, 2);
    assert_eq!(nulls(Kind::circ.is_null()).await?, 2);
    assert_eq!(nulls(Kind::cost.is_null()).await?, 2);
    assert_eq!(nulls(Kind::ip.is_null()).await?, 1);
    assert_eq!(nulls(Kind::net.is_null()).await?, 2);
    assert_eq!(nulls(Kind::mac.is_null()).await?, 2);
    assert_eq!(nulls(Kind::r4.is_null()).await?, 1);
    assert_eq!(nulls(Kind::dr.is_null()).await?, 2);
    // An operator never matches a NULL column.
    assert_eq!(nulls(Kind::bx.overlaps(bx(0.0, 0.0, 9.0, 9.0))).await?, 1);
    assert_eq!(nulls(Kind::r4.contains_value(2)).await?, 1);
    Ok(())
}

#[allow(
    clippy::format_push_string,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
#[tokio::test]
async fn reflection_reports_each_type_and_array() -> Result<()> {
    // The process schema, not `pg_test_url`: this test creates an extension (see `pg_test_url`).
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let _g = LOCK.lock().await;
    let db = Db::connect(&url).await?;
    raw::execute("CREATE EXTENSION IF NOT EXISTS citext")
        .run()
        .on(&db)
        .await
        .ok();
    raw::execute("CREATE EXTENSION IF NOT EXISTS hstore")
        .run()
        .on(&db)
        .await
        .ok();
    raw::execute("DROP TABLE IF EXISTS d971_reflect")
        .run()
        .on(&db)
        .await?;
    let kinds: [(&str, PgKind); 22] = [
        ("point", PgKind::Point),
        ("line", PgKind::Line),
        ("lseg", PgKind::LSeg),
        ("box", PgKind::Box),
        ("path", PgKind::Path),
        ("polygon", PgKind::Polygon),
        ("circle", PgKind::Circle),
        ("money", PgKind::Money),
        ("interval", PgKind::Interval),
        ("inet", PgKind::Inet),
        ("cidr", PgKind::Cidr),
        ("macaddr", PgKind::MacAddr),
        ("hstore", PgKind::Hstore),
        ("citext", PgKind::Citext),
        ("bit(3)", PgKind::Bit),
        ("bit varying(5)", PgKind::VarBit),
        ("int4range", PgKind::Int4Range),
        ("int8range", PgKind::Int8Range),
        ("numrange", PgKind::NumRange),
        ("tsrange", PgKind::TsRange),
        ("tstzrange", PgKind::TsTzRange),
        ("daterange", PgKind::DateRange),
    ];
    let mut ddl = String::from("CREATE TABLE d971_reflect (id bigserial PRIMARY KEY, plain text");
    for (i, (ty, _)) in kinds.iter().enumerate() {
        ddl.push_str(&format!(
            ", c{i} {ty}, a{i} {}[]",
            ty.split('(').next().unwrap()
        ));
    }
    ddl.push(')');
    if raw::execute(&ddl).run().on(&db).await.is_err() {
        eprintln!("d971: citext/hstore extension unavailable; skipped");
        return Ok(());
    }
    let cols = db.schema().columns("d971_reflect").await?;
    let by = |n: &str| cols.iter().find(|c| c.name == n).unwrap();
    assert_eq!(by("plain").pg_kind(), None);
    assert_eq!(by("id").pg_kind(), None);
    for (i, (_, kind)) in kinds.iter().enumerate() {
        let c = by(&format!("c{i}"));
        assert_eq!(
            (c.pg_kind(), c.array),
            (Some(*kind), false),
            "{}",
            c.sql_type
        );
        let a = by(&format!("a{i}"));
        assert_eq!(
            (a.pg_kind(), a.array),
            (Some(*kind), true),
            "{}",
            a.sql_type
        );
    }
    raw::execute("DROP TABLE d971_reflect")
        .run()
        .on(&db)
        .await?;
    Ok(())
}

/// D1600: a point column is searched by a viewport box with `lies_in` (`point <@ box`).
#[tokio::test]
async fn point_lies_in_box() -> Result<()> {
    let Some((db, _g)) = db().await else {
        return Ok(());
    };
    Kind::new()
        .set(Kind::name, "in")
        .set(Kind::pt, p(2.0, 2.0))
        .create()
        .on(&db)
        .await?;
    Kind::new()
        .set(Kind::name, "out")
        .set(Kind::pt, p(9.0, 9.0))
        .create()
        .on(&db)
        .await?;
    let n = |c: Cond<Kind>| {
        let db = &db;
        async move { Kind::query().filter(c).count().on(db).await }
    };
    assert_eq!(n(Kind::pt.lies_in(bx(0.0, 0.0, 4.0, 4.0))).await?, 1);
    assert_eq!(n(Kind::pt.lies_in(bx(5.0, 5.0, 6.0, 6.0))).await?, 0);
    Ok(())
}
