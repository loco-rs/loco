//! PostgreSQL geometric and network values as Rails reads them (D792, D793): text forms parse,
//! arrays of points round-trip, defaults and the schema dump keep the type. SQLite refuses.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::net::IpAddr;

use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;

#[test]
fn geometric_text_forms() {
    // string assignment and alternative formats
    assert_eq!("(1,2)".parse::<Point>().unwrap(), Point::new(1.0, 2.0));
    assert_eq!("1.5, -2".parse::<Point>().unwrap(), Point::new(1.5, -2.0));
    assert_eq!(Point::from((3.0, 4.0)), Point::from([3.0, 4.0]));
    assert!("nope".parse::<Point>().is_err());
    assert!("(1,2,3)".parse::<Point>().is_err());
    // empty string is no value
    assert_eq!(parse_blank_as_none::<Point>("").unwrap(), None);
    assert!(parse_blank_as_none::<Point>("x").is_err());
    // line: {a,b,c} and two points agree
    let braces: Line = "{1,-1,0}".parse().unwrap();
    assert_eq!(braces, "[(0,0),(1,1)]".parse::<Line>().unwrap());
    assert_eq!(braces, "(0,0),(1,1)".parse::<Line>().unwrap());
    assert_eq!(
        "[(2,0),(2,5)]".parse::<Line>().unwrap(),
        Line {
            a: -1.0,
            b: 0.0,
            c: 2.0
        }
    );
    assert!("{0,0,1}".parse::<Line>().is_err());
    assert!("[(1,1),(1,1)]".parse::<Line>().is_err());
    // lseg, box (corners are normalised), path (open or closed), polygon, circle
    assert_eq!(
        "((1,2),(3,4))".parse::<LSeg>().unwrap(),
        LSeg {
            start: Point::new(1.0, 2.0),
            end: Point::new(3.0, 4.0)
        }
    );
    assert_eq!(
        "(1,4),(3,2)".parse::<Box2D>().unwrap(),
        Box2D {
            upper_right: Point::new(3.0, 4.0),
            lower_left: Point::new(1.0, 2.0)
        }
    );
    assert!(!"[(1,2),(3,4)]".parse::<Path>().unwrap().closed);
    assert!("((1,2),(3,4))".parse::<Path>().unwrap().closed);
    assert_eq!("1,2,3,4,5,6".parse::<Polygon>().unwrap().points.len(), 3);
    assert_eq!(
        "<(1,2),3>".parse::<Circle>().unwrap(),
        Circle {
            center: Point::new(1.0, 2.0),
            radius: 3.0
        }
    );
    assert!("<(1,2),-3>".parse::<Circle>().is_err());
}

#[test]
fn network_text_forms() {
    let ip: IpAddr = "192.168.1.7".parse().unwrap();
    assert_eq!(Inet::from(ip), "192.168.1.7".parse::<Inet>().unwrap());
    assert_eq!("10.0.0.1/8".parse::<Inet>().unwrap().prefix, 8);
    assert_eq!("::1".parse::<Inet>().unwrap().prefix, 128);
    assert!("10.0.0.256".parse::<Inet>().is_err());
    assert!("10.0.0.1/33".parse::<Inet>().is_err());
    assert!("not an address".parse::<Inet>().is_err());
    // cidr refuses host bits; `masked` clears them
    assert!("192.168.1.7/24".parse::<Cidr>().is_err());
    let net = "192.168.1.0/24".parse::<Cidr>().unwrap();
    assert_eq!(Cidr::masked(ip, 24), net);
    assert_eq!(Cidr::masked(ip, 0).to_string(), "0.0.0.0/0");
    assert_eq!(Cidr::from(ip).prefix, 32);
    // a prefix change is a different value
    assert_ne!(net, "192.168.1.0/25".parse::<Cidr>().unwrap());
    // macaddr: every spelling, either case, one value
    let mac = "08:00:2b:01:02:03".parse::<MacAddr>().unwrap();
    for same in [
        "08:00:2B:01:02:03",
        "08-00-2b-01-02-03",
        "0800.2b01.0203",
        "08002b010203",
    ] {
        assert_eq!(same.parse::<MacAddr>().unwrap(), mac, "{same}");
    }
    assert!("08:00:2b:01:02".parse::<MacAddr>().is_err());
    assert!("zz:00:2b:01:02:03".parse::<MacAddr>().is_err());
}

#[model(table_name = "sr_shapes")]
pub struct Shape {
    pub id: Id<Shape>,
    pub name: String,
    pub spot: Option<Point>,
    pub trail: Option<Vec<Point>>,
    pub hosts: Option<Vec<Inet>>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("sr_shapes", |t| {
            t.id();
            t.string("name");
            t.point("spot").default_sql("'(1,2)'").null();
            t.polygon("outline")
                .default_sql("'((0,0),(1,1),(2,0))'")
                .null();
            t.inet("host").default_sql("'10.0.0.1'").null();
            t.macaddr("nic").default_sql("'08:00:2b:01:02:03'").null();
            t.string("trail").null();
            t.string("hosts").null();
        });
    }
}

#[tokio::test]
async fn pg_shapes() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("sr_pg_shapes: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS sr_shapes")
        .run()
        .on(&db)
        .await?;
    raw::execute("DELETE FROM schema_migrations WHERE version = '20240301000001'")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(
        &db,
        Migrations::new().add(20_240_301_000_001, "create_shapes", Create),
    )
    .up()
    .await?;
    raw::execute("ALTER TABLE sr_shapes DROP COLUMN trail, DROP COLUMN hosts")
        .run()
        .on(&db)
        .await?;
    raw::execute("ALTER TABLE sr_shapes ADD COLUMN trail point[], ADD COLUMN hosts inet[]")
        .run()
        .on(&db)
        .await?;

    // defaults come from the database, the dump keeps the type and the default
    let row = Shape::new().set(Shape::name, "d").create().on(&db).await?;
    assert_eq!(
        Shape::find(row.id).on(&db).await?.spot,
        Some(Point::new(1.0, 2.0))
    );
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["sr_shapes"]))
        .await?
        .render();
    eprintln!("{dump}");
    assert!(dump.contains("t.point(\"spot\")"), "{dump}");
    assert!(dump.contains("t.polygon(\"outline\")"), "{dump}");
    assert!(dump.contains("t.inet(\"host\")"), "{dump}");
    assert!(dump.contains("t.macaddr(\"nic\")"), "{dump}");
    assert!(dump.contains("default_sql(\"'(1,2)'\")"), "{dump}");

    // arrays
    let trail = vec![Point::new(0.0, 0.0), Point::new(1.5, 2.5)];
    let hosts = vec!["10.0.0.1".parse::<Inet>().unwrap(), "::1".parse().unwrap()];
    let a = Shape::new()
        .set(Shape::name, "arrays")
        .set(Shape::trail, trail.clone())
        .set(Shape::hosts, hosts.clone())
        .create()
        .on(&db)
        .await?;
    let back = Shape::find(a.id).on(&db).await?;
    assert_eq!(back.trail, Some(trail));
    assert_eq!(back.hosts, Some(hosts));
    Ok(())
}

#[tokio::test]
async fn sqlite_refuses() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE sr_shapes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, spot TEXT, trail TEXT, hosts TEXT)")
        .run().on(&db)
        .await?;
    let err = Shape::new()
        .set(Shape::name, "x")
        .set(Shape::spot, Point::new(1.0, 1.0))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    Ok(())
}
