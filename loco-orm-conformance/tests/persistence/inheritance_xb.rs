//! `inheritance_test.rb`, the class-reflection rows that show STI behaviour (unit XB, D2141):
//! `sti_name` (what a subtype stores in its inheritance column), `base_class`, `base_class?` and
//! `descends_from_active_record?` as `Model::sti_name`, `base_class_name`, `base_class` and
//! `descends_from_base`. The rows about Ruby's class tree (`compute_type`, abstract parents,
//! autoloading, an anonymous subclass) stay `na(R17)`.
#![allow(non_snake_case)]

use loco_orm::model::Model;
use loco_orm_conformance::ar::assoc::t2::{Company, Firm, NamespacedCompany};
use loco_orm_conformance::ar::assoc::t3::{
    Post, SpecialPost, StiPost, SubAbstractStiPost, SubStiPost,
};
use loco_orm_conformance::oracle::{unchecked, Dialect as OracleDialect};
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

#[tokio::test]
async fn inheritance__test_should_store_demodulized_class_name_with_store_full_sti_class_option_disabled(
) {
    let _cx = Cx::new(&[]).await;
    let item = DemodCompany::query().build(DemodCompany::new());
    check("L105", &item.get(DemodCompany::type_).map(|t| t.label()));
}

#[tokio::test]
async fn inheritance__test_should_store_full_class_name_with_store_full_sti_class_option_enabled() {
    let _cx = Cx::new(&[]).await;
    let item = NamespacedCompany::query().build(NamespacedCompany::new());
    check(
        "L112",
        &item.get(NamespacedCompany::type_).map(|t| t.label()),
    );
}

/// `LooseDescendant < LoosePerson`, whose parent is abstract: a model of its own.
#[model(table_name = "people")]
pub struct LooseDescendant {
    pub id: Id<LooseDescendant>,
}
/// `TightPerson`.
#[model(table_name = "people")]
pub struct TightPerson {
    pub id: Id<TightPerson>,
}
/// `TightDescendant < TightPerson`: `people` has no inheritance column, so the subclass is a model over the same table.
#[model(table_name = "people")]
pub struct TightDescendant {
    pub id: Id<TightDescendant>,
}

const NO_MODEL: &str =
    "a parent that is no model (`Base`, an abstract class) has no `descends_from_base`";

#[tokio::test]
async fn inheritance__test_descends_from_active_record() {
    let _cx = Cx::new(&[]).await;
    unchecked("L125", &["refute_predicate"], NO_MODEL);
    unchecked("L128", &["assert_predicate"], NO_MODEL);
    check("L131", &LooseDescendant::descends_from_base());
    check("L134", &TightPerson::descends_from_base());
    check("L137", &TightDescendant::descends_from_base());
    // A base model descends; a subtype of a single-table family does not.
    check("L140", &Post::descends_from_base());
    check("L143", &!StiPost::descends_from_base());
    check("L144", &!SubStiPost::descends_from_base());
    unchecked("L148", &["refute_predicate"], NO_MODEL);
    check("L151", &!SubAbstractStiPost::descends_from_base());
}

#[tokio::test]
async fn inheritance__test_company_descends_from_active_record() {
    let _cx = Cx::new(&[]).await;
    unchecked("L155", &["refute_predicate"], NO_MODEL);
    unchecked("L156", &["assert_predicate"], NO_MODEL);
    check("L157", &Company::descends_from_base());
    // `Class.new(Company)`: a subclass of a base model.
    check("L158", &Firm::descends_from_base());
}

#[tokio::test]
async fn inheritance__test_inheritance_base_class() {
    if known_gap(OracleDialect::Sqlite, "sti-abstract-parent-base")
        || known_gap(OracleDialect::Postgres, "sti-abstract-parent-base")
    {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L168", &class(Post::base_class_name()));
    check("L169", &Post::base_class());
    check("L170", &class(SpecialPost::base_class_name()));
    check("L171", &!SpecialPost::base_class());
    check("L172", &class(StiPost::base_class_name()));
    check("L173", &!StiPost::base_class());
    check("L174", &class(SubStiPost::base_class_name()));
    check("L175", &!SubStiPost::base_class());
    check("L176", &class(SubAbstractStiPost::base_class_name()));
    check("L177", &SubAbstractStiPost::base_class());
}

#[tokio::test]
async fn inheritance__test_new_with_complex_inheritance() {
    use loco_orm_conformance::ar::assoc::t2::{Client, WhichCompany};
    let _cx = Cx::new(&[]).await;
    // `Client.new(type: "VerySpecialClient")`: a descendant's kind is allowed on `Client`.
    let kind = WhichCompany::VerySpecialClient;
    let built = Client::query().build(Client::new().set(Client::type_, kind));
    check_held(
        "L367",
        &["assert_nothing_raised"],
        built.get(Client::type_) == Some(kind),
    );
}
