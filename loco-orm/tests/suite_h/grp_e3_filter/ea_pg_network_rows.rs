//! The `ActiveRecord` `network_test` and `cidr_test` rows over `inet`, `cidr` and `macaddr` (unit EA,
//! D1956): column types, create/update round trips, an invalid address, the prefix as part of a
//! cidr's identity, MAC case, and the schema dump with defaults. PostgreSQL only; needs `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::DumpOptions;
use loco_orm::pg::{Cidr, Inet, MacAddr};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::PgKind;
use std::net::IpAddr;

#[model(table_name = "ea22_net")]
pub struct Net {
    pub id: Id<Net>,
    pub inet_address: Option<Inet>,
    pub cidr_address: Option<Cidr>,
    pub mac_address: Option<MacAddr>,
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
fn serialize_and_parse_rows() {
    // cidr_test: `test_type_casting_IPAddr_for_database`.
    assert_eq!(cidr("255.0.0.0/8").to_string(), "255.0.0.0/8");
    let host: IpAddr = "127.0.0.1".parse().unwrap();
    assert_eq!(Cidr::from(host).to_string(), "127.0.0.1/32");
    assert_eq!(Inet::from(host).to_string(), "127.0.0.1/32");
    // network_test: `test_invalid_network_address`: no value, a typed refusal.
    assert!("invalid addr".parse::<Inet>().is_err());
    assert!("invalid addr".parse::<Cidr>().is_err());
    // test_mac_address_change_case_does_not_mark_dirty: one address in either case.
    assert_eq!(mac("Ab:Cd:Ef:01:02:03"), mac("aB:cD:eF:01:02:03"));
    assert_eq!(mac("Ab:Cd:Ef:01:02:03").to_string(), "ab:cd:ef:01:02:03");
    // test_cidr_change_prefix / cidr_test `changed?`: the prefix is part of the value.
    assert_eq!(cidr("192.168.1.0/24"), cidr("192.168.1.0/24"));
    assert_ne!(cidr("192.168.1.0/24"), cidr("192.168.2.0/24"));
    assert_ne!(cidr("192.168.1.0/24"), cidr("192.168.1.0/25"));
    assert_ne!(cidr("0.0.0.0/32"), cidr("0.0.0.0/0"));
    assert_ne!(cidr("::/128"), cidr("::/0"));
}

#[tokio::test]
async fn network_columns_and_round_trip() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_network_rows: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS ea22_net")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ea22_net (id bigserial PRIMARY KEY, \
         inet_address inet DEFAULT '192.168.1.1', cidr_address cidr DEFAULT '192.168.1.0/24', \
         mac_address macaddr DEFAULT 'ff:ff:ff:ff:ff:ff')",
    )
    .run()
    .on(&db)
    .await
    .unwrap();

    // test_cidr_column / test_inet_column / test_macaddr_column.
    let cols = db.schema().columns("ea22_net").await.unwrap();
    for (name, kind, sql) in [
        ("cidr_address", PgKind::Cidr, "cidr"),
        ("inet_address", PgKind::Inet, "inet"),
        ("mac_address", PgKind::MacAddr, "macaddr"),
    ] {
        let c = cols.iter().find(|c| c.name == name).unwrap();
        assert_eq!(c.pg_kind(), Some(kind), "{name}");
        assert_eq!(c.sql_type, sql);
        assert!(!c.array);
    }

    // test_network_types.
    Net::new()
        .set(Net::cidr_address, cidr("192.168.0.0/24"))
        .set(Net::inet_address, inet("172.16.1.254/32"))
        .set(Net::mac_address, mac("01:23:45:67:89:0a"))
        .create()
        .on(&db)
        .await
        .unwrap();
    let row = Net::query().sole().on(&db).await.unwrap();
    assert_eq!(row.cidr_address, Some(cidr("192.168.0.0/24")));
    assert_eq!(row.inet_address, Some(inet("172.16.1.254")));
    assert_eq!(row.mac_address.unwrap().to_string(), "01:23:45:67:89:0a");
    let row = row
        .change()
        .set(Net::cidr_address, cidr("10.1.2.3/32"))
        .set(Net::inet_address, inet("10.0.0.0/8"))
        .set(Net::mac_address, mac("bc:de:f0:12:34:56"))
        .update()
        .on(&db)
        .await
        .unwrap();
    let row = Net::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.cidr_address, Some(cidr("10.1.2.3/32")));
    assert_eq!(row.inet_address, Some(inet("10.0.0.0/8")));
    assert_eq!(row.mac_address.unwrap().to_string(), "bc:de:f0:12:34:56");

    // test_cidr_change_prefix, test_mac_address_change_case_does_not_mark_dirty: dirty tracking.
    let row = Net::new()
        .set(Net::cidr_address, cidr("192.168.1.0/24"))
        .set(Net::mac_address, mac("Ab:Cd:Ef:01:02:03"))
        .create()
        .on(&db)
        .await
        .unwrap();
    let same = row
        .clone()
        .change()
        .set(Net::cidr_address, cidr("192.168.1.0/24"));
    assert!(!same.has_changes_to_save());
    assert!(row
        .clone()
        .change()
        .set(Net::cidr_address, cidr("192.168.2.0/24"))
        .has_changes_to_save());
    assert!(row
        .clone()
        .change()
        .set(Net::cidr_address, cidr("192.168.1.0/25"))
        .has_changes_to_save());
    assert!(!row
        .change()
        .set(Net::mac_address, mac("aB:cD:eF:01:02:03"))
        .has_changes_to_save());

    // test_schema_dump_with_shorthand: the three types, with their defaults.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea22_net"]))
        .await
        .unwrap()
        .render();
    for needle in [
        "inet(\"inet_address\")",
        "cidr(\"cidr_address\")",
        "macaddr(\"mac_address\")",
        "192.168.1.1",
        "192.168.1.0/24",
        "ff:ff:ff:ff:ff:ff",
    ] {
        assert!(dump.contains(needle), "missing {needle} in\n{dump}");
    }
}
