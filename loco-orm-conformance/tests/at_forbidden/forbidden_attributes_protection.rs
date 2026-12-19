//! `forbidden_attributes_protection_test.rb`.
//!
//! `ProtectedParams` is `ActionController::Parameters`: a hash that must be `permit!`ted
//! before a model takes it. loco-orm has no untyped attribute hash (D205, R17): a model is
//! assigned through its typed builder, whose fields are the permit list. The rows that
//! assert the refusal are `na(R17)`; the rows below assert what the permitted (or plain)
//! assignment stores, read back from the database.
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::prelude::*;

use crate::models::{Ship, ShipPart, Trinket, TrinketParams};
use loco_orm::write::NestedMany;
use loco_orm::Graph;

const FIXTURES: &[&str] = &["people"];

#[tokio::test]
async fn forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_mass_assignment(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `params.permit!; Person.new(params)`: the permitted keys are the builder's fields.
    let made = Person::new()
        .set(Person::first_name, "Guille")
        .set(Person::gender, "m")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L24", &person.first_name);
    check("L25", &person.gender);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_regular_hash_should_still_be_used_for_mass_assignment(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::new()
        .set(Person::first_name, "Guille")
        .set(Person::gender, "m")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L45", &person.first_name);
    check("L46", &person.gender);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_create_with_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::query()
        .create_with(Person::new().set(Person::first_name, "Guille"))
        .create(Person::new())
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L66", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_create_with_works_with_params_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::query()
        .create_with(Person::new().set(Person::first_name, "Guille"))
        .create(Person::new())
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L73", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.where(first_name: "Guille").create!` takes the condition's value.
    let made = Person::filter(Person::first_name.eq("Guille"))
        .create(Person::new())
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L88", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_works_with_params_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::filter(Person::first_name.eq("Guille"))
        .create(Person::new())
        .on(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id).on(&tx).await.unwrap();
    check("L95", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_not_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Person::new()
        .set(Person::first_name, "Guille")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(
        Person::filter(Person::first_name.ne("Guille"))
            .order(Person::id)
            .all()
            .on(&tx),
    )
    .await;
    // `.select { |p| p.first_name == "Guille" }` over the rows `!=` returned.
    let named: Result<Vec<Person>> = rows.map(|rows| {
        rows.into_iter()
            .filter(|p| p.first_name == "Guille")
            .collect()
    });
    check("L109", &named);
    check_sql("L109", &sql);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_strong_params_style_objects_work_with_singular_associations(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ShipPart.new(name: "Stern", ship_attributes: {name: "The Black Rock"})`, saved.
    let ship: crate::models::ShipParams =
        serde_json::from_str(r#"{"name": "The Black Rock"}"#).unwrap();
    let part = Graph::create(ShipPart::new().set(ShipPart::name, "Stern"))
        .nested(ShipPart::ship, ship)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let part = ShipPart::find(part.id).on(&tx).await.unwrap();
    let ship: Option<Ship> = part.related(ShipPart::ship).first().on(&tx).await.unwrap();
    check("L116", &part.name);
    check("L117", &ship.map(|s| s.name));
}

#[tokio::test]
async fn forbidden_attributes_protection__test_strong_params_style_objects_work_with_collection_associations(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `trinkets_attributes: {"0" => {name: "Necklace"}, "1" => {name: "Spoon"}}`.
    let trinkets: NestedMany<TrinketParams> =
        serde_json::from_str(r#"{"0": {"name": "Necklace"}, "1": {"name": "Spoon"}}"#).unwrap();
    let part = Graph::create(ShipPart::new())
        .nested(ShipPart::trinkets, trinkets)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let part = ShipPart::find(part.id).on(&tx).await.unwrap();
    let kids = part
        .related(ShipPart::trinkets)
        .order(Trinket::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L127", &kids.first().map(|t| t.name.clone()));
    check("L128", &kids.get(1).map(|t| t.name.clone()));
}

#[tokio::test]
async fn forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_sti_inheritance_column(
) {
    use loco_orm_conformance::ar::assoc::t2::{AnyCompany, Company, WhichCompany};
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    // `params = ProtectedParams.new(type: "Client"); params.permit!; Company.new(params)`: the
    // permitted `type` picks the subclass. Typed, `type_` is a builder field of the base, and
    // the row reads back as the `Client` variant of the family (D454 -> D575, STI exists, D455).
    let made = Company::new()
        .set(Company::type_, WhichCompany::Client)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let class = match AnyCompany::from_base(Company::find(made.id).on(&tx).await.unwrap()).unwrap()
    {
        AnyCompany::Client(_) => "Client",
        _ => "other",
    };
    check("L39", &serde_json::json!({ "__class": class }));
}
