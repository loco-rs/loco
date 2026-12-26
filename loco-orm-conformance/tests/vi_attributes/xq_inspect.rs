//! `attributes_test.rb` `attributes_not_backed_by_database_columns_appear_in_inspect` (D3603):
//! a `#[transient]` attribute is listed after the columns (`non_existent_decimal: nil`).
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::vi::ViOverloaded;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_appear_in_inspect() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let record = ViOverloaded::new().unsaved(&tx).await.unwrap();
    check_match(
        "L364",
        &record.full_inspect(),
        "non_existent_decimal: nil>$",
    );
}
