//! Building through an association onto an STI hierarchy (unit XA, D2007): `firm.companies.build`,
//! `firm.build_account` and `client.build_firm` answer the class the `type` column names. A kind
//! that is not in the hierarchy does not compile (see `tests/ui/associations__*__test_building_*`).
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[db_enum]
pub enum SbKind {
    #[stored("Company")]
    Company,
    #[stored("Client")]
    Client,
    #[stored("Firm")]
    Firm,
}

/// `companies` with `has_many :companies`, `has_one :account` and `belongs_to :firm`.
#[model(table_name = "companies", sti(column = type_))]
#[has_many(companies: SbCompany, foreign_key = client_of)]
#[has_one(account: SbCompany, foreign_key = firm_id)]
#[belongs_to(firm: SbCompany, foreign_key = client_of)]
pub struct SbCompany {
    pub id: Id<SbCompany>,
    #[column(name = "type")]
    pub type_: Option<SbKind>,
    pub client_of: Option<Id<SbCompany>>,
    pub firm_id: Option<Id<SbCompany>>,
    pub name: Option<String>,
}

/// The class Rails reports for a record built with this `type` (`nil` is the base class).
fn class(kind: Option<SbKind>) -> serde_json::Value {
    let name = kind.map_or("Company", |k| loco_orm::__private::DbEnum::as_db(&k));
    serde_json::json!({ "__class": name })
}

#[tokio::test]
async fn associations__has_many_associations__test_building_the_associated_object_with_implicit_sti_base_class(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner.assoc(SbCompany::companies).build(SbCompany::new());
    check("L359", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__has_many_associations__test_building_the_associated_object_with_explicit_sti_base_class(
) {
    let _cx = Cx::new(&["companies"]).await;
    let built = SbCompany::new()
        .related(SbCompany::companies)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Company));
    check("L365", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__has_many_associations__test_building_the_associated_object_with_sti_subclass(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner
        .assoc(SbCompany::companies)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Client));
    check("L371", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__has_one_associations__test_building_the_associated_object_with_implicit_sti_base_class(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner.assoc(SbCompany::account).build(SbCompany::new());
    check("L329", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__has_one_associations__test_building_the_associated_object_with_explicit_sti_base_class(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner
        .assoc(SbCompany::account)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Company));
    check("L335", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__has_one_associations__test_building_the_associated_object_with_sti_subclass()
{
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner
        .assoc(SbCompany::account)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Client));
    check("L341", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_with_implicit_sti_base_class(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner.assoc(SbCompany::firm).build(SbCompany::new());
    check("L440", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_with_explicit_sti_base_class(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner
        .assoc(SbCompany::firm)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Company));
    check_held(
        "L446#0",
        &["assert_kind_of"],
        built.get(SbCompany::type_) == Some(SbKind::Company),
    );
    check("L446#0", &class(built.get(SbCompany::type_)));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_with_sti_subclass(
) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let owner = SbCompany::find(Id::new(1)).on(&tx).await.unwrap();
    let built = owner
        .assoc(SbCompany::firm)
        .build(SbCompany::new().set(SbCompany::type_, SbKind::Firm));
    check("L452", &class(built.get(SbCompany::type_)));
}
