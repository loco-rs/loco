//! `inet`, `cidr` and `macaddr` columns (D933, bucket `pg-network`): Rails'
//! `PostgresqlNetworkTest` and `PostgresqlCidrTest`. The three are typed values (`Inet`, `Cidr`,
//! `MacAddr`) bound as text under a cast on PostgreSQL and stored as text on SQLite. Runs on
//! SQLite always, and on PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::DbColumnType;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Cidr, Inet, MacAddr};
use loco_orm::Dialect;

#[model(table = "pn_addresses")]
pub struct Address {
    pub id: Id<Address>,
    pub inet_address: Option<Inet>,
    pub cidr_address: Option<Cidr>,
    pub mac_address: Option<MacAddr>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("pn_addresses", |t| {
            t.id();
            t.inet("inet_address").null().default("192.168.1.1");
            t.cidr("cidr_address").null().default("192.168.1.0/24");
            t.macaddr("mac_address").null().default("ff:ff:ff:ff:ff:ff");
        });
    }
}

async fn dbs() -> Vec<Db> {
    let mut all = vec![Db::connect("sqlite::memory:").await.unwrap()];
    if let Ok(url) = std::env::var("ORM_PG_URL") {
        let db = Db::connect(&url).await.unwrap();
        raw::execute("DROP TABLE IF EXISTS pn_addresses")
            .run(&db)
            .await
            .unwrap();
        raw::execute("DELETE FROM schema_migrations WHERE version = '1'")
            .run(&db)
            .await
            .ok();
        all.push(db);
    } else {
        eprintln!("pg_network: ORM_PG_URL is not set; the Postgres run is skipped");
    }
    all
}

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn migrated() -> (tokio::sync::MutexGuard<'static, ()>, Vec<Db>) {
    let guard = LOCK.lock().await;
    let all = dbs().await;
    for db in &all {
        Migrator::new(db, Migrations::new().add(1, "create", Create))
            .up()
            .await
            .unwrap();
    }
    (guard, all)
}

/// `test_cidr_column`, `test_inet_column`, `test_macaddr_column`: the column's type and its
/// declared SQL type; none is an array.
#[tokio::test]
async fn the_columns_report_their_types() {
    let (_guard, all) = migrated().await;
    for db in all {
        let cols = db.schema().columns("pn_addresses").await.unwrap();
        let by = |n: &str| cols.iter().find(|c| c.name == n).unwrap();
        if db.dialect() == Dialect::Postgres {
            for (name, ty, sql) in [
                ("cidr_address", DbColumnType::Cidr, "cidr"),
                ("inet_address", DbColumnType::Inet, "inet"),
                ("mac_address", DbColumnType::MacAddr, "macaddr"),
            ] {
                let c = by(name);
                assert_eq!((c.ty, c.sql_type.as_str()), (ty, sql), "{name}");
                assert!(!c.array, "{name} is not an array");
            }
        } else {
            for name in ["cidr_address", "inet_address", "mac_address"] {
                assert_eq!(by(name).sql_type.to_lowercase(), "text", "{name}");
            }
        }
    }
}

/// `test_network_types`: the three round trip, and the defaults are the column defaults.
#[tokio::test]
async fn network_types_round_trip() {
    let (_guard, all) = migrated().await;
    for db in all {
        // The defaults, read back through the typed model.
        let defaults = Address::new().create(&db).await.unwrap();
        assert_eq!(defaults.inet_address.unwrap().as_str(), "192.168.1.1");
        assert_eq!(defaults.cidr_address.unwrap().as_str(), "192.168.1.0/24");
        assert_eq!(defaults.mac_address.unwrap().as_str(), "ff:ff:ff:ff:ff:ff");

        let row = Address::new()
            .cidr_address(Cidr::parse("192.168.0.0/24").unwrap())
            .inet_address(Inet::parse("172.16.1.254/32").unwrap())
            .mac_address(MacAddr::parse("01:23:45:67:89:0a").unwrap())
            .create(&db)
            .await
            .unwrap();
        let row = Address::find(row.id, &db).await.unwrap();
        assert_eq!(
            row.cidr_address.as_ref().unwrap().as_str(),
            "192.168.0.0/24"
        );
        // `inet` prints a host address bare.
        assert_eq!(row.inet_address.as_ref().unwrap().as_str(), "172.16.1.254");
        assert_eq!(
            row.mac_address.as_ref().unwrap().as_str(),
            "01:23:45:67:89:0a"
        );

        // A network address with a prefix keeps it; IPv6 round trips.
        let v6 = Address::new()
            .inet_address(Inet::parse("2001:db8::1/64").unwrap())
            .cidr_address(Cidr::parse("2001:db8::/32").unwrap())
            .create(&db)
            .await
            .unwrap();
        let v6 = Address::find(v6.id, &db).await.unwrap();
        assert_eq!(v6.inet_address.unwrap().as_str(), "2001:db8::1/64");
        assert_eq!(v6.cidr_address.unwrap().as_str(), "2001:db8::/32");

        // And the column is queryable by value.
        let found = Address::query()
            .filter(Address::cidr_address.eq(Cidr::parse("192.168.0.0/24").unwrap()))
            .count(&db)
            .await
            .unwrap();
        assert_eq!(found, 1);
    }
}

/// `test_invalid_network_address`: an address that does not parse reads as nil, and saves NULL.
#[tokio::test]
async fn an_invalid_network_address_is_nil() {
    assert!(Cidr::parse("invalid addr").is_none());
    assert!(Inet::parse("invalid addr").is_none());
    assert!(MacAddr::parse("invalid addr").is_none());
    assert!(Inet::parse("192.168.1.1/33").is_none());
    let (_guard, all) = migrated().await;
    for db in all {
        let row = Address::new()
            .cidr_address(Cidr::parse("invalid addr"))
            .inet_address(Inet::parse("invalid addr"))
            .mac_address(MacAddr::parse("invalid addr"))
            .create(&db)
            .await
            .unwrap();
        let row = Address::find(row.id, &db).await.unwrap();
        assert_eq!(
            (row.cidr_address, row.inet_address, row.mac_address),
            (None, None, None)
        );
    }
}

/// `test_cidr_change_prefix`: the same address with another prefix is a change.
#[tokio::test]
async fn a_cidr_prefix_change_is_a_change() {
    let (_guard, all) = migrated().await;
    for db in all {
        let row = Address::new()
            .cidr_address(Cidr::parse("192.168.0.0/24").unwrap())
            .create(&db)
            .await
            .unwrap();
        let same = row
            .clone()
            .change()
            .cidr_address(Cidr::parse("192.168.0.0/24").unwrap());
        assert!(!same.will_save_change_to(Address::cidr_address));
        let longer = row
            .clone()
            .change()
            .cidr_address(Cidr::parse("192.168.0.0/25").unwrap());
        assert!(longer.will_save_change_to(Address::cidr_address));
        let updated = longer.update(&db).await.unwrap();
        assert_eq!(updated.cidr_address.unwrap().as_str(), "192.168.0.0/25");
    }
}

/// `test_mac_address_change_case_does_not_mark_dirty`: `FF:FF:...` is `ff:ff:...`.
#[tokio::test]
async fn a_mac_address_case_change_is_not_dirty() {
    let (_guard, all) = migrated().await;
    for db in all {
        let row = Address::new()
            .mac_address(MacAddr::parse("ff:ff:ff:ff:ff:ff").unwrap())
            .create(&db)
            .await
            .unwrap();
        let upper = row
            .clone()
            .change()
            .mac_address(MacAddr::parse("FF:FF:FF:FF:FF:FF").unwrap());
        assert!(!upper.will_save_change_to(Address::mac_address));
        // Other separators name the same address.
        assert_eq!(
            MacAddr::parse("08-00-2B-01-02-03"),
            MacAddr::parse("08:00:2b:01:02:03")
        );
    }
}

/// `PostgresqlCidrTest#test_type_cast_cidr`, `test_type_cast_cidr_ipv6`: what is serialised for
/// an address, a prefix, and text that is not one.
#[test]
fn serialising_an_address() {
    assert_eq!(Cidr::parse("255.0.0.0/8").unwrap().as_str(), "255.0.0.0/8");
    // A bare host is a /32 network.
    assert_eq!(Cidr::parse("127.0.0.1").unwrap().as_str(), "127.0.0.1/32");
    assert_eq!(Cidr::parse("::1").unwrap().as_str(), "::1/128");
    // `cidr` has no host bits.
    assert_eq!(
        Cidr::parse("192.168.1.77/24").unwrap().as_str(),
        "192.168.1.0/24"
    );
    // Not an address: nothing to serialise.
    assert!(Cidr::parse("foo").is_none());
}

/// `PostgresqlCidrTest#test_changed`: `nil`, the same address and prefix, other prefixes.
#[test]
fn change_is_by_address_and_prefix() {
    let a = Cidr::parse("0.0.0.0/0");
    assert_eq!(a, Cidr::parse("0.0.0.0/0"));
    assert_ne!(a, Cidr::parse("0.0.0.0"));
    assert_ne!(Cidr::parse("::"), Cidr::parse("::/0"));
    assert_ne!(a, None);
}
