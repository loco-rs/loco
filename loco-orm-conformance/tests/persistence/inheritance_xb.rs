//! `inheritance_test.rb`, the class-reflection rows that show STI behaviour (unit XB, D2141):
//! `sti_name` (what a subtype stores in its inheritance column), `base_class`, `base_class?` and
//! `descends_from_active_record?` as `Model::sti_name`, `base_class_name`, `base_class` and
//! `descends_from_base`. The rows about Ruby's class tree (`compute_type`, abstract parents,
//! autoloading, an anonymous subclass) stay `na(R17)`.
#![allow(non_snake_case)]

use loco_orm::model::Model;
use loco_orm_conformance::ar::assoc::t2::{Company, Firm, NamespacedCompany};
use loco_orm_conformance::ar::assoc::t3::{Post, SpecialPost, StiPost};
use loco_orm_conformance::prelude::*;
use serde_json::json;

// `store_full_sti_class = false`: the stored name is the demodulized `Company`.
#[db_enum]
pub enum Demod {
    #[stored("Company")]
    Company,
}

#[model(table_name = "companies", sti(column = type_))]
pub struct DemodBase {
    pub id: Id<DemodBase>,
    #[column(name = "type")]
    pub type_: Option<Demod>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(DemodBase);

#[model(table_name = "companies", sti(column = type_, kinds = [Demod::Company], within = [DemodBase]))]
pub struct DemodCompany {
    pub id: Id<DemodCompany>,
    #[column(name = "type")]
    pub type_: Demod,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(DemodCompany);

/// `{"__class": name}`: how the traces show a class.
fn class(name: &str) -> serde_json::Value {
    json!({ "__class": name })
}

#[tokio::test]
async fn inheritance__test_class_with_store_full_sti_class_returns_full_name() {
    let _cx = Cx::new(&[]).await;
    check("L42", &NamespacedCompany::sti_name());
}

#[tokio::test]
async fn inheritance__test_class_without_store_full_sti_class_returns_demodulized_name() {
    let _cx = Cx::new(&[]).await;
    check("L56", &DemodCompany::sti_name());
}

async fn stored_type(tx: &Transaction<'_>, id: i64) -> Option<String> {
    let marker = if matches!(
        loco_orm_conformance::oracle::Dialect::current(),
        loco_orm_conformance::oracle::Dialect::Postgres
    ) {
        "$1"
    } else {
        "?1"
    };
    loco_orm::raw::query::<(Option<String>,)>(&format!(
        "SELECT type FROM companies WHERE id = {marker}"
    ))
    .bind(id)
    .first()
    .on(tx)
    .await
    .unwrap()
    .and_then(|r| r.0)
}

#[tokio::test]
async fn inheritance__test_should_store_demodulized_class_name_with_store_full_sti_class_option_disabled(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let item = DemodCompany::new()
        .set(DemodCompany::name, "x")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L105", &stored_type(&tx, *item.id.get()).await);
}

#[tokio::test]
async fn inheritance__test_should_store_full_class_name_with_store_full_sti_class_option_enabled() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let item = NamespacedCompany::new()
        .set(NamespacedCompany::name, "x")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L112", &stored_type(&tx, *item.id.get()).await);
}

#[tokio::test]
async fn inheritance__test_descends_from_active_record() {
    let _cx = Cx::new(&[]).await;
    // A base model descends; a subtype of a single-table family does not.
    check("L140", &Post::descends_from_base());
    check("L143", &!StiPost::descends_from_base());
}

#[tokio::test]
async fn inheritance__test_company_descends_from_active_record() {
    let _cx = Cx::new(&[]).await;
    check("L157", &Company::descends_from_base());
    // `Class.new(Company)`: a subclass of a base model.
    check("L158", &Firm::descends_from_base());
}

#[tokio::test]
async fn inheritance__test_inheritance_base_class() {
    let _cx = Cx::new(&[]).await;
    check("L168", &class(Post::base_class_name()));
    check("L169", &Post::base_class());
    check("L170", &class(SpecialPost::base_class_name()));
    check("L171", &!SpecialPost::base_class());
    check("L172", &class(StiPost::base_class_name()));
    check("L173", &!StiPost::base_class());
}

#[tokio::test]
async fn inheritance__test_new_with_complex_inheritance() {
    use loco_orm_conformance::ar::assoc::t2::{Client, WhichCompany};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Client.new(type: "VerySpecialClient")`: a descendant's kind is allowed on `Client`.
    let built = Client::new()
        .set(Client::type_, WhichCompany::VerySpecialClient)
        .set(Client::name, "x")
        .create()
        .on(&tx)
        .await;
    loco_orm_conformance::oracle::check_held("L367", &["assert_nothing_raised"], built.is_ok());
}
