//! `inheritance_test.rb`, the class-reflection rows that show STI behaviour (unit XB, D2141):
//! `sti_name` (what a subtype stores in its inheritance column), `base_class`, `base_class?` and
//! `descends_from_active_record?` as `Model::sti_name`, `base_class_name`, `is_base_class` and
//! `descends_from_base`. The rows about Ruby's class tree (`compute_type`, abstract parents,
//! autoloading, an anonymous subclass) stay `na(R17)`.
#![allow(non_snake_case)]

use loco_orm::model::Model;
use loco_orm_conformance::ar::assoc::t2::{Company, Firm, NamespacedCompany};
use loco_orm_conformance::ar::assoc::t3::{Author, Post, SpecialPost, StiPost};
use loco_orm_conformance::oracle::{check_err, check_held};
use loco_orm_conformance::prelude::*;
use serde_json::json;

// `store_full_sti_class = false`: the stored name is the demodulized `Company`.
#[db_enum]
pub enum Demod {
    #[stored("Company")]
    Company,
}

#[model(table = "companies", sti(column = type_))]
pub struct DemodBase {
    pub id: Id<DemodBase>,
    #[column(name = "type")]
    pub type_: Option<Demod>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(DemodBase);

#[model(table = "companies", sti(column = type_, kinds = [Demod::Company], within = [DemodBase]))]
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
    .first(tx)
    .await
    .unwrap()
    .and_then(|r| r.0)
}

#[tokio::test]
async fn inheritance__test_should_store_demodulized_class_name_with_store_full_sti_class_option_disabled(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let item = DemodCompany::new().name("x").create(&tx).await.unwrap();
    check("L105", &stored_type(&tx, *item.id.get()).await);
}

#[tokio::test]
async fn inheritance__test_should_store_full_class_name_with_store_full_sti_class_option_enabled() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let item = NamespacedCompany::new()
        .name("x")
        .create(&tx)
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
    check("L169", &Post::is_base_class());
    check("L170", &class(SpecialPost::base_class_name()));
    check("L171", &!SpecialPost::is_base_class());
    check("L172", &class(StiPost::base_class_name()));
    check("L173", &!StiPost::is_base_class());
}

#[tokio::test]
async fn inheritance__test_new_with_complex_inheritance() {
    use loco_orm_conformance::ar::assoc::t2::{Client, WhichCompany};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Client.new(type: "VerySpecialClient")`: a descendant's kind is allowed on `Client`.
    let built = Client::new()
        .type_(WhichCompany::VerySpecialClient)
        .name("x")
        .create(&tx)
        .await;
    loco_orm_conformance::oracle::check_held("L367", &["assert_nothing_raised"], built.is_ok());
}

// ---- abstract models and `compute_type` (D2162) ----

#[model(table = "people", abstract_class)]
pub struct LoosePerson {
    pub id: Id<LoosePerson>,
}

#[model(table = "people", extends = LoosePerson)]
pub struct LooseDescendant {
    pub id: Id<LooseDescendant>,
}

#[model(table = "people")]
pub struct TightPerson {
    pub id: Id<TightPerson>,
}

#[model(table = "people", extends = TightPerson)]
pub struct TightDescendant {
    pub id: Id<TightDescendant>,
}

#[tokio::test]
async fn inheritance__test_abstract_class() {
    let _cx = Cx::new(&[]).await;
    check_held("L162", &["refute_predicate"], !Post::is_abstract_class());
    check_held(
        "L163",
        &["assert_predicate"],
        LoosePerson::is_abstract_class(),
    );
    check_held(
        "L164",
        &["refute_predicate"],
        !LooseDescendant::is_abstract_class(),
    );
}

#[tokio::test]
async fn inheritance__test_abstract_inheritance_base_class() {
    let _cx = Cx::new(&[]).await;
    check("L181", &class(LoosePerson::base_class_name()));
    check_held("L182", &["assert_predicate"], LoosePerson::is_base_class());
    check("L183", &class(LooseDescendant::base_class_name()));
    check_held(
        "L184",
        &["assert_predicate"],
        LooseDescendant::is_base_class(),
    );
    check("L185", &class(TightPerson::base_class_name()));
    check_held("L186", &["assert_predicate"], TightPerson::is_base_class());
    check("L187", &class(TightDescendant::base_class_name()));
    check_held(
        "L188",
        &["refute_predicate"],
        !TightDescendant::is_base_class(),
    );
}

fn models() -> loco_orm::model::registry::ModelRegistry {
    loco_orm::model::registry::ModelRegistry::new()
        .register::<Company>()
        .register::<Author>()
}

#[tokio::test]
async fn inheritance__test_compute_type_success() {
    let _cx = Cx::new(&[]).await;
    let found = models().compute_type::<Company>("Author").expect("Author");
    check(
        "L61",
        &class(if found.is::<Author>() {
            found.name
        } else {
            "?"
        }),
    );
}

#[tokio::test]
async fn inheritance__test_compute_type_nonexistent_constant() {
    use loco_orm::model::registry::ModelRegistry;
    let _cx = Cx::new(&[]).await;
    let missing = models().compute_type::<Company>("NonexistentModel");
    check_err("L65", &missing);
    let message = missing
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    loco_orm_conformance::oracle::check_match(
        "L68",
        &message,
        "uninitialized constant Company::NonexistentModel",
    );
    check(
        "L69",
        &ModelRegistry::candidates::<Company>("NonexistentModel")[0],
    );
}
