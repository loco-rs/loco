//! `persistence_test.rb`: `becomes` of an unsaved record carries its values and its changes (D2530).

use loco_orm::NewRow;
use loco_orm_conformance::ar::assoc::t2::{Client, Company};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn persistence__test_becomes_includes_changed_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `company = Company.new(name: "37signals"); client = company.becomes(Client)`.
    let company = Company::new().name("37signals").unsaved(&tx).await.unwrap();
    let client = company.becomes::<Client>();
    check("L516", &client.get(Client::name));
    let changed: Vec<&str> = client.changed().iter().map(|c| c.name()).collect();
    check("L517", &changed);
}
