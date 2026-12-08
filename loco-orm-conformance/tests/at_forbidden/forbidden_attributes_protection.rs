//! `forbidden_attributes_protection_test.rb`.
//!
//! `ProtectedParams` is `ActionController::Parameters`: a hash that must be `permit!`ted
//! before a model takes it. loco-orm has no untyped attribute hash (D205, R17): a model is
//! assigned through its typed builder, whose fields are the permit list. The rows that
//! assert the refusal are `na(R17)`; the rows below assert what the permitted (or plain)
//! assignment stores, read back from the database.
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

use crate::models::{Ship, ShipPart, Trinket, TrinketParams};
use loco_orm::write::NestedMany;
use loco_orm::Graph;

const FIXTURES: &[&str] = &["people"];

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_mass_assignment(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `params.permit!; Person.new(params)`: the permitted keys are the builder's fields.
    let made = Person::new()
        .first_name("Guille")
        .gender("m")
        .create(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L24", &person.first_name);
    check("L25", &person.gender);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_permitted_attributes_can_be_used_for_sti_inheritance_column(
) {
    // forbidden_attributes_protection_test.rb:39: `Company.new(type: "Client").class` is `Client`;
    // a record's class comes from a typed subtype, with no `type` attribute to assign.
    if gap("sti") {
        return;
    }
    unreachable!("known gap: sti");
}

#[tokio::test]
async fn forbidden_attributes_protection__test_regular_hash_should_still_be_used_for_mass_assignment(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::new()
        .first_name("Guille")
        .gender("m")
        .create(&tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L45", &person.first_name);
    check("L46", &person.gender);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_create_with_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::query()
        .create_with(Person::new().first_name("Guille"))
        .create(Person::new(), &tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L66", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_create_with_works_with_params_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::query()
        .create_with(Person::new().first_name("Guille"))
        .create(Person::new(), &tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L73", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.where(first_name: "Guille").create!` takes the condition's value.
    let made = Person::filter(Person::first_name.eq("Guille"))
        .create(Person::new(), &tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L88", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_works_with_params_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let made = Person::filter(Person::first_name.eq("Guille"))
        .create(Person::new(), &tx)
        .await
        .unwrap();
    let person = Person::find(made.id, &tx).await.unwrap();
    check("L95", &person.first_name);
}

#[tokio::test]
async fn forbidden_attributes_protection__test_where_not_works_with_permitted_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Person::new()
        .first_name("Guille")
        .create(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(
        Person::filter(Person::first_name.ne("Guille"))
            .order_by(Person::id)
            .all(&tx),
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
    let part = Graph::create(ShipPart::new().name("Stern"))
        .nested(ShipPart::ship, ship)
        .save(&tx)
        .await
        .unwrap();
    let part = ShipPart::find(part.id, &tx).await.unwrap();
    let ship: Option<Ship> = part.related(ShipPart::ship).first(&tx).await.unwrap();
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
        .save(&tx)
        .await
        .unwrap();
    let part = ShipPart::find(part.id, &tx).await.unwrap();
    let kids: Vec<Trinket> = part
        .related(ShipPart::trinkets)
        .order_by(Trinket::id)
        .all(&tx)
        .await
        .unwrap();
    check("L127", &kids.first().map(|t| t.name.clone()));
    check("L128", &kids.get(1).map(|t| t.name.clone()));
}
