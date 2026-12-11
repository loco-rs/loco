//! `nested_attributes_test.rb`: the rows that were `na(R09)` / `na(R17)` and read an association
//! target before the save (D2534). `Graph::targets` is Rails' `owner.relation.load_target` on a record
//! the attributes were assigned to; what a save stored is read back for the rest.
use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];
const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

fn ship<S: AsRef<str>>(json: S) -> ShipParams {
    serde_json::from_str(json.as_ref()).unwrap()
}

fn birds<S: AsRef<str>>(json: S) -> NestedMany<BirdParams> {
    serde_json::from_str(json.as_ref()).unwrap()
}

async fn pirate_with_birds(tx: &Transaction<'_>) -> (Pirate, Bird, Bird) {
    let pirate = Pirate::new().catchphrase(CATCH).create(tx).await.unwrap();
    let one = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().name("Posideons Killer"), tx)
        .await
        .unwrap();
    let two = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().name("Killer bandita Dionne"), tx)
        .await
        .unwrap();
    (pirate, one, two)
}

#[tokio::test]
async fn nested_attributes__test_should_also_work_with_a_hashwithindifferentaccess() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().catchphrase(CATCH).create(&tx).await.unwrap();
    let ship_ = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().name("Nights Dirty Lightning"), &tx)
        .await
        .unwrap();
    // `ActiveSupport::HashWithIndifferentAccess.new(id: .., name: ..)`: params read from JSON take
    // string keys, as the indifferent hash does.
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"id": {}, "name": "Davy Jones Gold Dagger"}}"#,
                ship_.id.get()
            )),
        )
        .save(&tx)
        .await
        .unwrap();
    let current = pirate.related(Pirate::ship).first(&tx).await.unwrap();
    check_held("L368", &["assert_predicate"], current.is_some());
    check("L369", &current.and_then(|s| s.name));
}

#[tokio::test]
async fn nested_attributes__test_should_defer_updating_nested_associations_until_after_base_attributes_are_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `ship_part.attributes = { ship_attributes: { name: "Prometheus" }, ship_id: ship.id }`: the
    // nested ship is built whatever order the hash is written in.
    let part = Graph::create(ShipPart::new().name("Stern"))
        .belongs_to(ShipPart::ship, Ship::new().name("Prometheus"))
        .save(&tx)
        .await
        .unwrap();
    let ship_ = part.related(ShipPart::ship).first(&tx).await.unwrap();
    check("L386", &ship_.and_then(|s| s.name));
}

#[tokio::test]
async fn nested_attributes__test_should_not_overwrite_unsaved_updates_when_loading_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, child_1, _) = pirate_with_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(
        Pirate::birds,
        birds(format!(
            r#"[{{"id": {}, "name": "Grace OMalley"}}]"#,
            child_1.id.get()
        )),
    );
    let name = graph
        .targets(Pirate::birds)
        .iter()
        .find(|t| t.key_text() == Some(child_1.id.get().to_string()))
        .and_then(|t| t.get(Bird::name));
    check("L699", &name);
}

#[tokio::test]
async fn nested_attributes__test_should_preserve_order_when_not_overwriting_unsaved_updates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, child_1, _) = pirate_with_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(
        Pirate::birds,
        birds(format!(
            r#"[{{"id": {}, "name": "Grace OMalley"}}]"#,
            child_1.id.get()
        )),
    );
    let first = graph
        .targets(Pirate::birds)
        .first()
        .and_then(|t| t.key_text());
    check_held(
        "L705",
        &["assert_equal"],
        first == Some(child_1.id.get().to_string()),
    );
}

#[tokio::test]
async fn nested_attributes__test_should_refresh_saved_records_when_not_overwriting_unsaved_updates()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    // `pirate.birds << Bird.new(name: ..)`, `record.save!`, `pirate.birds.last.update!(name: "Polly")`.
    let record = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().name("Grace OMalley"), &tx)
        .await
        .unwrap();
    record.change().name("Polly").update(&tx).await.unwrap();
    let mut all = pirate.related(Pirate::birds).all(&tx).await.unwrap();
    all.sort_by_key(|b| b.id);
    check("L714", &all.last().and_then(|b| b.name.clone()));
}

#[tokio::test]
async fn nested_attributes__test_should_not_remove_scheduled_destroys_when_loading_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, child_1, _) = pirate_with_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(
        Pirate::birds,
        birds(format!(
            r#"[{{"id": {}, "_destroy": "1"}}]"#,
            child_1.id.get()
        )),
    );
    let marked = graph
        .targets(Pirate::birds)
        .iter()
        .any(|t| t.key_text() == Some(child_1.id.get().to_string()) && t.marked_for_destruction());
    check_held("L720", &["assert_predicate"], marked);
}
