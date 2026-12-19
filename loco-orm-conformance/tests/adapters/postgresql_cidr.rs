//! `adapters/postgresql/cidr_test.rb` (D2913): `cidr` type casting and dirty tracking.
use std::net::IpAddr;

use loco_orm::migrate::prelude::*;
use loco_orm::pg::Cidr;
use loco_orm::prelude::*;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[model(table_name = "cidr_rows")]
pub struct CidrRow {
    pub id: Id<CidrRow>,
    pub cidr_address: Option<Cidr>,
}

fn cidr(s: &str) -> Cidr {
    s.parse().unwrap()
}

#[tokio::test]
async fn adapters__postgresql__cidr__test_type_casting_ipaddr_for_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `type.serialize(IPAddr.new("255.0.0.0/8"))`, then a host address
    check("L15", &cidr("255.0.0.0/8").to_string());
    check(
        "L16",
        &Cidr::from("127.0.0.1".parse::<IpAddr>().unwrap()).to_string(),
    );
}

/// `type.changed?(old, new, "")`: a row holding `old`, a changeset setting `new`.
async fn changed(m: &Mig, old: Option<&str>, new: Option<&str>) -> bool {
    let row = CidrRow::new()
        .set(CidrRow::cidr_address, old.map(cidr))
        .create()
        .on(m.db())
        .await
        .unwrap();
    row.change()
        .set(CidrRow::cidr_address, new.map(cidr))
        .has_changes_to_save()
}

#[tokio::test]
async fn adapters__postgresql__cidr__test_changed_with_nil_values() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("cidr_rows", |t| {
            t.id();
            t.cidr("cidr_address").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    check("L28", &changed(&m, None, None).await);
    // a string and an `IPAddr` of the same address are one value here
    for (key, old, new) in [
        ("L29", Some("192.168.0.0/24"), None),
        ("L30", None, Some("192.168.0.0/24")),
        ("L31", Some("192.168.0.0/24"), Some("192.168.0.0/25")),
        ("L32", Some("192.168.0.0/24"), None),
        ("L33", None, Some("192.168.0.0/24")),
        ("L34", Some("192.168.0.0/24"), Some("192.168.0.0/25")),
        ("L36", Some("0.0.0.0/32"), None),
        ("L37", None, Some("0.0.0.0/32")),
        ("L38", Some("::/128"), None),
        ("L39", None, Some("::/128")),
    ] {
        check(key, &changed(&m, old, new).await);
    }
}
