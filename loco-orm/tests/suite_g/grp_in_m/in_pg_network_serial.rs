//! D791: network values and dirty tracking (`network_test.rb`), serial reflection with long table
//! names (`serial_test.rb`).
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::pg::{Cidr, Inet, MacAddr};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "in_nets")]
pub struct Net {
    pub id: Id<Net>,
    pub cidr: Option<Cidr>,
    pub inet: Option<Inet>,
    pub mac: Option<MacAddr>,
}

#[tokio::test]
async fn postgres_network_dirty_tracking() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS in_nets")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE in_nets (id bigserial PRIMARY KEY, cidr cidr, inet inet, mac macaddr)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let rec = Net::new()
        .set(Net::cidr, Some("192.168.0.0/24".parse().unwrap()))
        .set(Net::inet, Some("10.1.2.3".parse().unwrap()))
        .set(Net::mac, Some("aa:bb:cc:dd:ee:ff".parse().unwrap()))
        .create()
        .on(&db)
        .await
        .unwrap();
    let rec = Net::find(rec.id).on(&db).await.unwrap();
    // Re-assigning the same mac written in another case or spelling is not a change.
    assert!(!rec
        .clone()
        .change()
        .set(Net::mac, Some("AA-BB-CC-DD-EE-FF".parse().unwrap()))
        .has_changes_to_save());
    // Changing only the prefix of a cidr is.
    assert!(rec
        .clone()
        .change()
        .set(Net::cidr, Some("192.168.0.0/25".parse().unwrap()))
        .has_changes_to_save());
    // An invalid address is refused when parsed.
    assert!("not an address".parse::<Inet>().is_err());
    assert!("192.168.0.1/33".parse::<Cidr>().is_err());
    raw::execute("DROP TABLE in_nets")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn postgres_serial_with_long_table_name() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    let long = format!("in_serial_{}", "x".repeat(50));
    raw::execute(&format!("DROP TABLE IF EXISTS {long}"))
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE {long} (seq bigserial PRIMARY KEY, other serial)"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    let t = db.schema().table(&long).await.unwrap().unwrap();
    assert!(t.columns.iter().all(|c| c.serial), "{:?}", t.columns);
    raw::execute(&format!("DROP TABLE {long}"))
        .run()
        .on(&db)
        .await
        .unwrap();
}
