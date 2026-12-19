//! `validations_test.rb`, the acceptance rows that were `na(R17)` (unit XB, D2143): a validation is
//! declared on the model's type, so it needs no table, no column cache and no connection.
#![allow(non_snake_case)]

use loco_orm::query_assertions::check_queries_count;
use loco_orm_conformance::ar::rr::RrAcceptedTopic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[model(table_name = "no_such_table")]
pub struct Incorporeal {
    pub id: Id<Incorporeal>,
    #[validate(acceptance)]
    pub incorporeal_column: Option<bool>,
}

#[tokio::test]
async fn validations__test_validates_acceptance_of_with_non_existent_table() {
    let _cx = Cx::new(&[]).await;
    // `IncorporealModel.validates_acceptance_of(:incorporeal_column)` with no table: the rule is the
    // type's, declared at compile time; running it on a built value touches no table.
    let refused = Incorporeal::new()
        .set(Incorporeal::incorporeal_column, Some(false))
        .validate();
    check_held("L135", &["assert_nothing_raised"], refused.is_err());
}

#[tokio::test]
async fn validations__test_validates_acceptance_of_with_undefined_attribute_methods() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `klass.undefine_attribute_methods` has nothing to undefine: the accessors are the struct's.
    let topic = RrAcceptedTopic::new()
        .set(RrAcceptedTopic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L152", &topic.approved);
}

#[tokio::test]
async fn validations__test_acceptance_validator_doesnt_require_db_connection() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    let (valid, sent) = check_queries_count(Some(0), false, async {
        RrAcceptedTopic::new()
            .set(RrAcceptedTopic::approved, true)
            .validate()
            .is_ok()
    })
    .on(db)
    .await;
    check_held("L225", &["assert_no_queries"], valid && sent.is_ok());
}

#[tokio::test]
async fn attribute_methods__test_define_attribute_methods_doesn_t_connect_to_the_database_when_schema_cache_is_present(
) {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    // `define_attribute_methods` over a cached schema sends nothing, schema reads included: the
    // attributes are the struct's own, `has_attribute` reads a constant.
    let (known, sent) = check_queries_count(Some(0), true, async {
        RrAcceptedTopic::has_attribute("approved")
    })
    .on(db)
    .await;
    check_held("L1192", &["assert_no_queries"], known && sent.is_ok());
}
