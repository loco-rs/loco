//! `base_test.rb` (D2736): the model-level schema reads.
use loco_orm_conformance::models::CpkBook;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn base__test_sequence_name_for_cpk_model() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L1376",
        &cx.db()
            .schema()
            .sequence_name_of::<CpkBook>()
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn base__test_attribute_names_on_abstract_class() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L1647",
        &loco_orm::exec::Base("AbstractCompany")
            .attribute_names(cx.db())
            .await,
    );
}

#[tokio::test]
async fn base__test_columns_hash_raises_an_error_if_the_record_has_an_empty_table_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let result = loco_orm::exec::Base("FirstAbstractClass")
        .columns_hash(cx.db())
        .await;
    loco_orm_conformance::oracle::check_err("L1806", &result);
    check("L1809", &result.err().map(|e| e.to_string()));
}
