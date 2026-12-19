//! Network addresses (D1604): `inet`, `cidr`, `macaddr` read and write, `<<` `>>` `<<=` `>>=`,
//! `family` `masklen` `host` `network` `broadcast` `netmask` `set_masklen`, address arithmetic,
//! `trunc` and bit operators on `macaddr`. PostgreSQL only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{Cidr, Inet, MacAddr, MacOps, NetFuncs, NetOps};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1604_hosts")]
pub struct Host {
    pub id: Id<Host>,
    pub name: String,
    pub ip: Option<Inet>,
    pub net: Option<Cidr>,
    pub mac: Option<MacAddr>,
}

fn inet(s: &str) -> Inet {
    s.parse().unwrap()
}
fn cidr(s: &str) -> Cidr {
    s.parse().unwrap()
}
fn mac(s: &str) -> MacAddr {
    s.parse().unwrap()
}

#[test]
fn sql_snapshots() {
    let sql = |q: Query<Host>, d| q.select(Host::id).to_sql(d);
    let cases: [(&str, Query<Host>, &str); 5] = [
        (
            "strictly within",
            Host::query().filter(Host::ip.strictly_within(cidr("10.0.0.0/8"))),
            r#""d1604_hosts"."ip" << "#,
        ),
        (
            "masklen",
            Host::query().filter(Host::net.masklen().eq(24i32)),
            r#"masklen("d1604_hosts"."net") = "#,
        ),
        (
            "family",
            Host::query().filter(Host::ip.family().eq(6i32)),
            r#"family("d1604_hosts"."ip") = "#,
        ),
        (
            "plus",
            Host::query().filter(Host::ip.plus(5i64).eq(inet("10.0.0.6"))),
            r#""d1604_hosts"."ip" + "#,
        ),
        (
            "mac trunc",
            Host::query().filter(Host::mac.trunc().eq(mac("08:00:2b:00:00:00"))),
            r#"trunc("d1604_hosts"."mac") = "#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = sql(q.clone(), Dialect::Postgres).unwrap();
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            sql(q, Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
}

async fn names(q: Query<Host>, db: &Db) -> Result<Vec<String>> {
    Ok(q.all().on(db).await?.into_iter().map(|h| h.name).collect())
}

type NetRow = (
    Option<String>,
    Option<Cidr>,
    Option<Inet>,
    Option<Inet>,
    Option<Inet>,
);

#[tokio::test]
async fn network_addresses() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1604_network: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1604_hosts")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1604_hosts (id bigserial PRIMARY KEY, name text NOT NULL, \
         ip inet, net cidr, mac macaddr)",
    )
    .run()
    .on(&db)
    .await?;
    for (name, ip, net, m) in [
        ("a", "10.0.0.5", "10.0.0.0/24", "08:00:2b:01:02:03"),
        ("b", "10.1.2.3/16", "10.1.0.0/16", "08:00:2b:ff:ee:dd"),
        ("c", "192.168.1.9", "192.168.0.0/16", "aa:bb:cc:01:02:03"),
        ("d", "2001:db8::1", "2001:db8::/32", "aa:bb:cc:04:05:06"),
    ] {
        Host::new()
            .set(Host::name, name)
            .set(Host::ip, inet(ip))
            .set(Host::net, cidr(net))
            .set(Host::mac, mac(m))
            .create()
            .on(&db)
            .await?;
    }
    Host::new().set(Host::name, "none").create().on(&db).await?;

    // Round trip.
    let a = Host::query()
        .filter(Host::name.eq("b"))
        .sole()
        .on(&db)
        .await?;
    assert_eq!(a.ip, Some(inet("10.1.2.3/16")));
    assert_eq!(a.net, Some(cidr("10.1.0.0/16")));
    assert_eq!(a.mac, Some(mac("08:00:2b:ff:ee:dd")));

    // Containment, in both directions, strict and not.
    let ten = cidr("10.0.0.0/8");
    let inside = names(
        Host::query().filter(Host::ip.within(ten)).order(Host::name),
        &db,
    )
    .await?;
    assert_eq!(inside, ["a", "b"]);
    let strict = names(
        Host::query()
            .filter(Host::net.strictly_within(cidr("10.0.0.0/8")))
            .order(Host::name),
        &db,
    )
    .await?;
    assert_eq!(strict, ["a", "b"]);
    let same = names(
        Host::query().filter(Host::net.strictly_within(cidr("10.0.0.0/24"))),
        &db,
    )
    .await?;
    assert!(same.is_empty(), "equal network is not strictly within");
    let holds = names(
        Host::query().filter(Host::net.strictly_holds(inet("192.168.1.9"))),
        &db,
    )
    .await?;
    assert_eq!(holds, ["c"]);

    // Functions.
    let v6 = names(Host::query().filter(Host::ip.family().eq(6i32)), &db).await?;
    assert_eq!(v6, ["d"]);
    let slash16 = names(
        Host::query()
            .filter(Host::net.masklen().eq(16i32))
            .order(Host::name),
        &db,
    )
    .await?;
    assert_eq!(slash16, ["b", "c"]);
    let row: NetRow = Host::query()
        .filter(Host::name.eq("b"))
        .select((
            Host::ip.host_text(),
            Host::ip.network(),
            Host::ip.broadcast(),
            Host::ip.netmask(),
            Host::ip.set_masklen(24i32),
        ))
        .one()
        .on(&db)
        .await?;
    assert_eq!(row.0.as_deref(), Some("10.1.2.3"));
    assert_eq!(row.1, Some(cidr("10.1.0.0/16")));
    assert_eq!(row.2, Some(inet("10.1.255.255/16")));
    assert_eq!(row.3, Some(inet("255.255.0.0")));
    assert_eq!(row.4, Some(inet("10.1.2.3/24")));
    let abbrev: (Option<String>,) = Host::query()
        .filter(Host::name.eq("a"))
        .select((Host::net.abbrev(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(abbrev.0.as_deref(), Some("10.0.0/24"));

    // Arithmetic.
    let next = names(
        Host::query().filter(Host::ip.plus(1i64).eq(inet("10.0.0.6"))),
        &db,
    )
    .await?;
    assert_eq!(next, ["a"]);
    let back = names(
        Host::query().filter(Host::ip.minus(5i64).eq(inet("10.0.0.0"))),
        &db,
    )
    .await?;
    assert_eq!(back, ["a"]);
    let gap: (Option<i64>,) = Host::query()
        .filter(Host::name.eq("a"))
        .select((Host::ip.diff(inet("10.0.0.1")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(gap.0, Some(4));
    let masked: (Option<Inet>,) = Host::query()
        .filter(Host::name.eq("a"))
        .select((Host::ip.bit_and(inet("255.255.255.0")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(masked.0, Some(inet("10.0.0.0")));

    // macaddr.
    let vendor = names(
        Host::query()
            .filter(Host::mac.trunc().eq(mac("08:00:2b:00:00:00")))
            .order(Host::name),
        &db,
    )
    .await?;
    assert_eq!(vendor, ["a", "b"]);
    let inv: (Option<MacAddr>,) = Host::query()
        .filter(Host::name.eq("a"))
        .select((Host::mac.bit_and(mac("ff:ff:ff:00:00:00")),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(inv.0, Some(mac("08:00:2b:00:00:00")));
    let flipped: (Option<MacAddr>,) = Host::query()
        .filter(Host::name.eq("a"))
        .select((Host::mac.bit_not(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(flipped.0, Some(mac("f7:ff:d4:fe:fd:fc")));
    let ordered = names(
        Host::query()
            .filter(Host::mac.gt(mac("09:00:00:00:00:00")))
            .order(Host::mac),
        &db,
    )
    .await?;
    assert_eq!(ordered, ["c", "d"]);
    Ok(())
}
