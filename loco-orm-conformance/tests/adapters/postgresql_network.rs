//! `adapters/postgresql/network_test.rb` (D2911): `inet`, `cidr` and `macaddr` columns.
use loco_orm::migrate::prelude::*;
use loco_orm::pg::{Cidr, Inet, MacAddr};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::cast::Casted;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(table_name = "postgresql_network_addresses")]
pub struct PostgresqlNetworkAddress {
    pub id: Id<PostgresqlNetworkAddress>,
    #[column(default)]
    pub inet_address: Option<Inet>,
    #[column(default)]
    pub cidr_address: Option<Cidr>,
    #[column(default)]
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

/// An `IPAddr`: its address, whatever the mask.
fn ip(addr: std::net::IpAddr) -> Value {
    json!({"__ipaddr": addr.to_string()})
}

/// `setup`.
async fn with_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_network_addresses", |t| {
            t.id();
            t.inet("inet_address").default("192.168.1.1").null();
            t.cidr("cidr_address").default("192.168.1.0/24").null();
            t.macaddr("mac_address").default("ff:ff:ff:ff:ff:ff").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// The `column.type`, `sql_type`, `array?` and `binary?` assertions of a `*_column` test.
async fn column_rows(m: &Mig, column: &str, keys: [&str; 4]) {
    let c = m
        .db()
        .schema()
        .column("postgresql_network_addresses", column)
        .await
        .unwrap()
        .unwrap();
    check(keys[0], &json!({"__sym": c.sql_type}));
    check(keys[1], &c.sql_type);
    check(keys[2], &!c.array);
    check(
        keys[3],
        &!matches!(c.ty, loco_orm::reflect::DbColumnType::Blob),
    );
}

#[tokio::test]
async fn adapters__postgresql__network__test_cidr_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    column_rows(&m, "cidr_address", ["L25", "L26", "L27", "L30"]).await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_inet_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    column_rows(&m, "inet_address", ["L35", "L36", "L37", "L40"]).await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_macaddr_column() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    column_rows(&m, "mac_address", ["L45", "L46", "L47", "L50"]).await;
}

#[tokio::test]
async fn adapters__postgresql__network__test_network_types() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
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
        .on(m.db())
        .await
        .unwrap();
    let a = PostgresqlNetworkAddress::query()
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L59", &ip(a.cidr_address.unwrap().addr));
    check("L60", &ip(a.inet_address.unwrap().addr));
    check("L61", &a.mac_address.unwrap().to_string());
    let a = a
        .change()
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
        .on(m.db())
        .await
        .unwrap();
    let a = a.reload().on(m.db()).await;
    check_held("L68", &["assert"], a.is_ok());
    let a = a.unwrap();
    check("L69", &ip(a.cidr_address.unwrap().addr));
    check("L70", &ip(a.inet_address.unwrap().addr));
    check("L71", &a.mac_address.unwrap().to_string());
}

#[tokio::test]
async fn adapters__postgresql__network__test_invalid_network_address() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    // Rails casts "invalid addr" to nil and keeps the text before the cast: `Casted`, over the type's own parser.
    let cidr = Casted::from_user("invalid addr", |text| text.parse::<Cidr>().ok());
    let inet = Casted::from_user("invalid addr", |text| text.parse::<Inet>().ok());
    check("L77", &cidr.value().as_ref().map(ToString::to_string));
    check("L78", &inet.value().as_ref().map(ToString::to_string));
    check("L79", &cidr.before_type_cast());
    check("L80", &inet.before_type_cast());
    let saved = PostgresqlNetworkAddress::new()
        .set(PostgresqlNetworkAddress::cidr_address, cidr.value().clone())
        .set(PostgresqlNetworkAddress::inet_address, inet.value().clone())
        .create()
        .on(m.db())
        .await;
    check_held("L81", &["assert"], saved.is_ok());
    let back = saved.unwrap().reload().on(m.db()).await.unwrap();
    check("L84", &back.cidr_address.map(|c| c.to_string()));
    check("L85", &back.inet_address.map(|c| c.to_string()));
    // The columns' text as the database holds it, before any cast.
    let stored = raw::query::<(Option<String>, Option<String>)>(
        "SELECT cidr_address::text, inet_address::text FROM postgresql_network_addresses WHERE id = $1",
    )
    .bind(*back.id.get())
    .one()
    .on(m.db())
    .await
    .unwrap();
    check("L86", &stored.0);
    check("L87", &stored.1);
}

#[tokio::test]
async fn adapters__postgresql__network__test_cidr_change_prefix() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let model = PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::cidr_address,
            Some(cidr("192.168.1.0/24")),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    check(
        "L100",
        &!model
            .change()
            .set(
                PostgresqlNetworkAddress::cidr_address,
                Some(cidr("192.168.1.0/24")),
            )
            .has_changes_to_save(),
    );
    check(
        "L103",
        &model
            .change()
            .set(
                PostgresqlNetworkAddress::cidr_address,
                Some(cidr("192.168.2.0/24")),
            )
            .has_changes_to_save(),
    );
    check(
        "L106",
        &model
            .change()
            .set(
                PostgresqlNetworkAddress::cidr_address,
                Some(cidr("192.168.1.0/25")),
            )
            .has_changes_to_save(),
    );
}

#[tokio::test]
async fn adapters__postgresql__network__test_mac_address_change_case_does_not_mark_dirty() {
    if rails_skipped() {
        return;
    }
    let m = with_table().await;
    let model = PostgresqlNetworkAddress::new()
        .set(
            PostgresqlNetworkAddress::mac_address,
            Some(mac("Ab:Cd:Ef:01:02:03")),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let swapped = model.mac_address.unwrap().to_string().to_uppercase();
    check(
        "L112",
        &!model
            .change()
            .set(PostgresqlNetworkAddress::mac_address, Some(mac(&swapped)))
            .has_changes_to_save(),
    );
}
