//! Rails `adapters/postgresql/network_test.rb` and `cidr_test.rb` (bucket pg-network, D1166).
//! `Inet`, `Cidr` and `MacAddr` are typed values, so the Rails casting rows become: the column
//! reflects as that type, the value round-trips, an invalid address does not parse (it never
//! reaches the database), and a changeset that sets an equal value is not a change.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use std::net::IpAddr;

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::{Cidr, Inet, MacAddr};
use loco_orm::prelude::*;

use super::common;
use common::UpOnly;

#[model(table_name = "postgresql_network_addresses")]
pub struct PostgresqlNetworkAddress {
    pub id: Id<PostgresqlNetworkAddress>,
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

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("postgresql_network_addresses", |t| {
                    t.id();
                    t.inet("inet_address").null();
                    t.cidr("cidr_address").null();
                    t.macaddr("mac_address").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

async fn column_is(db: &Db, name: &str, sql_type: &str) {
    let cols = db
        .schema()
        .columns("postgresql_network_addresses")
        .await
        .unwrap();
    let c = cols.iter().find(|c| c.name == name).unwrap();
    assert_eq!(c.sql_type, sql_type);
    assert!(!c.array);
}

#[tokio::test]
async fn adapters__postgresql__network__test_cidr_column() {
    let Some(db) = setup("hp_net_cidr_col").await else {
        return;
    };
    column_is(&db, "cidr_address", "cidr").await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_inet_column() {
    let Some(db) = setup("hp_net_inet_col").await else {
        return;
    };
    column_is(&db, "inet_address", "inet").await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_macaddr_column() {
    let Some(db) = setup("hp_net_mac_col").await else {
        return;
    };
    column_is(&db, "mac_address", "macaddr").await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_network_types() {
    let Some(db) = setup("hp_net_types").await else {
        return;
    };
    PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.0.0/24")),
        )
        .set(
            PostgresqlNetworkAddress::inet_address,
            Some(inet("172.16.1.254/32")),
        )
        .set(
            PostgresqlNetworkAddress::mac_address,
            Some(mac("01:23:45:67:89:0a")),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let a = PostgresqlNetworkAddress::query()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a.cidr_address, Some(cidr("192.168.0.0/24")));
    assert_eq!(a.inet_address, Some(inet("172.16.1.254")));
    assert_eq!(a.mac_address.unwrap().to_string(), "01:23:45:67:89:0a");

    a.change()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("10.1.2.3/32")),
        )
        .set(
            PostgresqlNetworkAddress::inet_address,
            Some(inet("10.0.0.0/8")),
        )
        .set(
            PostgresqlNetworkAddress::mac_address,
            Some(mac("bc:de:f0:12:34:56")),
        )
        .update()
        .on(&db)
        .await
        .unwrap();
    let a = PostgresqlNetworkAddress::query()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a.cidr_address, Some(cidr("10.1.2.3/32")));
    assert_eq!(a.inet_address, Some(inet("10.0.0.0/8")));
    assert_eq!(a.mac_address.unwrap().to_string(), "bc:de:f0:12:34:56");
}

#[tokio::test]
async fn adapters__postgresql__network__test_invalid_network_address() {
    let Some(db) = setup("hp_net_invalid").await else {
        return;
    };
    // an invalid address is refused when parsed, so it never becomes a value to store
    assert!("invalid addr".parse::<Cidr>().is_err());
    assert!("invalid addr".parse::<Inet>().is_err());
    assert!(
        "192.168.0.1/24".parse::<Cidr>().is_err(),
        "host bits past the mask"
    );
    assert!("zz:zz".parse::<MacAddr>().is_err());
    // the row without them stores NULL and reads back NULL
    PostgresqlNetworkAddress::new()
        .create()
        .on(&db)
        .await
        .unwrap();
    let a = PostgresqlNetworkAddress::query()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(a.cidr_address, None);
    assert_eq!(a.inet_address, None);
}

#[tokio::test]
async fn adapters__postgresql__network__test_cidr_change_prefix() {
    let Some(db) = setup("hp_net_prefix").await else {
        return;
    };
    let m = PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.1.0/24")),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(!m
        .clone()
        .change()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.1.0/24"))
        )
        .has_changes_to_save());
    assert!(m
        .clone()
        .change()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.2.0/24"))
        )
        .has_changes_to_save());
    assert!(m
        .clone()
        .change()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.1.0/25"))
        )
        .has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__network__test_mac_address_change_case_does_not_mark_dirty() {
    let Some(db) = setup("hp_net_mac_case").await else {
        return;
    };
    let m = PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::mac_address,
            Some(mac("Ab:Cd:Ef:01:02:03")),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let swapped = m.mac_address.unwrap().to_string().to_uppercase();
    assert!(!m
        .clone()
        .change()
        .set(PostgresqlNetworkAddress::mac_address, Some(mac(&swapped)))
        .has_changes_to_save());
}

#[tokio::test]
async fn adapters__postgresql__cidr__test_type_casting_ipaddr_for_database() {
    let net = Cidr::from("255.0.0.0".parse::<IpAddr>().unwrap());
    assert_eq!(cidr("255.0.0.0/8").to_string(), "255.0.0.0/8");
    assert_eq!(net.to_string(), "255.0.0.0/32");
    assert_eq!(
        Cidr::from("127.0.0.1".parse::<IpAddr>().unwrap()).to_string(),
        "127.0.0.1/32"
    );
}

#[tokio::test]
async fn adapters__postgresql__cidr__test_changed_with_nil_values() {
    let Some(db) = setup("hp_net_nil").await else {
        return;
    };
    let none = PostgresqlNetworkAddress::new()
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(!none
        .clone()
        .change()
        .set(PostgresqlNetworkAddress::cidr_address, None)
        .has_changes_to_save());
    for v in ["192.168.0.0/24", "0.0.0.0/32", "::/128"] {
        assert!(
            none.clone()
                .change()
                .set(PostgresqlNetworkAddress::cidr_address, Some(cidr(v)))
                .has_changes_to_save(),
            "{v}"
        );
    }
    let some = PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.0.0/24")),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(some
        .clone()
        .change()
        .set(PostgresqlNetworkAddress::cidr_address, None)
        .has_changes_to_save());
    assert!(some
        .change()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.0.0/25"))
        )
        .has_changes_to_save());
}
