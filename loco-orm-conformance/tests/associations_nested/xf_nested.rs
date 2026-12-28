//! `nested_attributes_test.rb`: the rows that were `na(R09)` / `na(R17)` and read an association
//! target before the save (D2534). `Graph::targets` is the in-memory target, `Graph::load_target` is
//! Rails' `owner.relation.load_target`; what a save stored is read back for the rest.
use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::ar::hc::{self, Parrot as HcParrot};
use loco_orm_conformance::oracle::{check_held, use_class};
use loco_orm_conformance::prelude::*;

use crate::nested_attributes::{hc_parrots, hc_pirate_with_parrots, hc_rows};

const FIXTURES: &[&str] = &["companies", "accounts"];
const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

fn ship<S: AsRef<str>>(json: S) -> ShipParams {
    serde_json::from_str(json.as_ref()).unwrap()
}

fn birds<S: AsRef<str>>(json: S) -> NestedMany<BirdParams> {
    serde_json::from_str(json.as_ref()).unwrap()
}

async fn pirate_with_birds(tx: &Transaction<'_>) -> (Pirate, Bird, Bird) {
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let one = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "Posideons Killer"))
        .on(tx)
        .await
        .unwrap();
    let two = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "Killer bandita Dionne"))
        .on(tx)
        .await
        .unwrap();
    (pirate, one, two)
}

#[tokio::test]
async fn nested_attributes__test_should_also_work_with_a_hashwithindifferentaccess() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship_ = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    // `ActiveSupport::HashWithIndifferentAccess.new(id: .., name: ..)`: params read from JSON take
    // string keys, as the indifferent hash does.
    let graph = Graph::of(&pirate).nested(
        Pirate::ship,
        ship(format!(
            r#"{{"id": {}, "name": "Davy Jones Gold Dagger"}}"#,
            ship_.id.get()
        )),
    );
    // `pirate.ship` before any save: the stored ship with the new name.
    let targets = graph.targets(Pirate::ship);
    check_held("L368", &["assert_predicate"], !targets[0].new_record());
    check("L369", &targets[0].get(Ship::name));
}

#[tokio::test]
async fn nested_attributes__test_should_defer_updating_nested_associations_until_after_base_attributes_are_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship_ = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    // `ship_part.attributes = { ship_attributes: { name: "Prometheus" }, ship_id: ship.id }`: the
    // nested ship wins over the foreign key whatever order the hash is written in.
    let graph = Graph::create(
        ShipPart::new()
            .set(ShipPart::name, "Stern")
            .set(ShipPart::ship_id, ship_.id),
    )
    .nested(ShipPart::ship, ship(r#"{"name": "Prometheus"}"#));
    let targets = graph.targets(ShipPart::ship);
    let [nested] = targets.as_slice() else {
        panic!("one ship is nested, got {}", targets.len());
    };
    check("L386", &nested.get(Ship::name));
    let part = graph.save().on(&tx).await.unwrap();
    let saved = part.related(ShipPart::ship).first().on(&tx).await.unwrap();
    if saved.as_ref().and_then(|ship| ship.name.as_deref()) != Some("Prometheus") {
        panic!("the saved part's ship is {saved:?}");
    }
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
    // The stored row as the graph will save it, not as the table holds it.
    let loaded = graph.load_target(Pirate::birds).on(&tx).await.unwrap();
    let name = loaded
        .stored
        .iter()
        .find(|(bird, _)| bird.id == child_1.id)
        .and_then(|(bird, _)| bird.name.clone());
    check("L699", &name);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await[0].id;
    let params = format!(r#"[{{"id": {}, "name": "Grace OMalley"}}]"#, first.get());
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, hc_parrots(&params));
    let loaded = graph
        .load_target(hc::Pirate::parrots)
        .on(&tx)
        .await
        .unwrap();
    let held = loaded.stored.iter().find(|(parrot, _)| parrot.id == first);
    check("L699", &held.and_then(|(parrot, _)| parrot.name.clone()));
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
    let loaded = graph.load_target(Pirate::birds).on(&tx).await.unwrap();
    if loaded.len() != 2 {
        panic!("both stored birds are loaded, got {}", loaded.len());
    }
    check("L705", &loaded.stored[0].0.id);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await[0].id;
    let params = format!(r#"[{{"id": {}, "name": "Grace OMalley"}}]"#, first.get());
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, hc_parrots(&params));
    let loaded = graph
        .load_target(hc::Pirate::parrots)
        .on(&tx)
        .await
        .unwrap();
    if loaded.len() != 2 {
        panic!("both stored parrots are loaded, got {}", loaded.len());
    }
    check("L705", &loaded.stored[0].0.id);
}

#[tokio::test]
async fn nested_attributes__test_should_refresh_saved_records_when_not_overwriting_unsaved_updates()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    // `birds << record; record.save!`: the collection, not loaded, holds the record it saved.
    // `birds.last.update!(name: "Polly")` writes the row through another value, and `load_target`
    // reads it.
    macro_rules! refresh {
        ($pirate:expr, $rel:expr, $child:ident :: $name:ident) => {
            let mut held = $pirate.assoc($rel).collection();
            held.build($child::new().set($child::$name, "Grace OMalley"));
            held.save_built().on(&tx).await.unwrap();
            let Some(loco_orm::Entry::Stored(last)) = held.last_entry().on(&tx).await.unwrap()
            else {
                panic!("the last record is stored");
            };
            let change = last.change().set($child::$name, "Polly");
            change.update().on(&tx).await.unwrap();
            held.load().on(&tx).await.unwrap();
            check("L714", &held.last().and_then(|row| row.name.clone()));
        };
    }
    refresh!(pirate, Pirate::birds, Bird::name);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    refresh!(pirate, hc::Pirate::parrots, HcParrot::name);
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
    let loaded = graph.load_target(Pirate::birds).on(&tx).await.unwrap();
    let marked = loaded
        .stored
        .iter()
        .any(|(bird, marked)| bird.id == child_1.id && *marked);
    check_held("L720", &["assert_predicate"], marked);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await[0].id;
    let params = format!(r#"[{{"id": {}, "_destroy": "1"}}]"#, first.get());
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, hc_parrots(&params));
    let loaded = graph
        .load_target(hc::Pirate::parrots)
        .on(&tx)
        .await
        .unwrap();
    let held = loaded.stored.iter().find(|(parrot, _)| parrot.id == first);
    let marked = held.is_some_and(|(_, marked)| *marked);
    check_held("L720", &["assert_predicate"], marked);
}

// ---- owner-method reject_if, the numeric column, nested_attributes_target, a transient child --------

use loco_orm_conformance::ar::assoc::xf;

#[tokio::test]
async fn nested_attributes__test_reject_if_method_without_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = xf::XfShip::query().count().on(&tx).await.unwrap();
    // `reject_if: :new_record?`: a new pirate rejects the ship.
    Graph::create(xf::XfPirate::new().set(xf::XfPirate::catchphrase, "Stop wastin' me time"))
        .nested(
            xf::XfPirate::ship_if_new,
            xf::XfShipParams::new().name("Black Pearl"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L103",
        &(xf::XfShip::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn nested_attributes__test_reject_if_method_with_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let attrs = || -> xf::XfShipParams {
        serde_json::from_str(r#"{"name": "Red Pearl", "reject_me_if_new": true}"#).unwrap()
    };
    let before = xf::XfShip::query().count().on(&tx).await.unwrap();
    let pirate =
        Graph::create(xf::XfPirate::new().set(xf::XfPirate::catchphrase, "Stop wastin' me time"))
            .nested(xf::XfPirate::ship_on_create, attrs())
            .save()
            .on(&tx)
            .await
            .unwrap();
    let mid = xf::XfShip::query().count().on(&tx).await.unwrap();
    check("L111", &(mid - before));
    // The method answers false for the saved pirate: the ship is built.
    Graph::of(&pirate)
        .nested(xf::XfPirate::ship_on_create, attrs())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L116",
        &(xf::XfShip::query().count().on(&tx).await.unwrap() - mid),
    );
}

#[tokio::test]
async fn nested_attributes__test_numeric_column_changes_from_zero_to_no_empty_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = xf::XfHuman::new()
        .set(xf::XfHuman::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = human
        .assoc(xf::XfHuman::interests)
        .create(
            xf::XfInterest::new()
                .set(xf::XfInterest::topic, "bar")
                .set(xf::XfInterest::zine_id, 0),
        )
        .on(&tx)
        .await
        .unwrap();
    check("L890", &interest.change().update().on(&tx).await.is_ok());
    // `human.update(interests_attributes: { id:, zine_id: "foo" })`: the params are typed, so the
    // text never reaches the rule. What the rule refuses here is the missing number.
    let params = |zine_id: &str| {
        let id = interest.id.get();
        serde_json::from_str::<NestedMany<xf::XfInterestParams>>(&format!(
            r#"{{"id": {id}, "zine_id": {zine_id}}}"#
        ))
    };
    if params(r#""foo""#).is_ok() {
        panic!("text is no number for the typed params");
    }
    let graph = Graph::of(&human).nested(xf::XfHuman::interests, params("null").unwrap());
    check("L891", &graph.save().on(&tx).await.is_ok());
}

/// `@pirate.birds_attributes = params; @pirate.save`, then `nested_attributes_target`.
async fn bird_target(tx: &Transaction<'_>, blank: bool) -> Vec<Option<Bird>> {
    let (pirate, one, two) = pirate_with_birds(tx).await;
    let mut list = vec![
        BirdParams::new().id(one.id).name("Grace OMalley"),
        BirdParams::new().id(two.id).name("Privateers Greed"),
    ];
    if blank {
        list.insert(1, BirdParams::new());
    }
    let graph = Graph::of(&pirate).nested(Pirate::birds, list);
    let saved = graph.save_saved().on(tx).await.unwrap();
    saved.nested_target(Pirate::birds)
}

/// The same on `parrots` (has_and_belongs_to_many).
async fn parrot_target(tx: &Transaction<'_>, blank: bool) -> Vec<Option<HcParrot>> {
    let pirate = hc_pirate_with_parrots(tx).await;
    let held = hc_rows(&pirate, tx).await;
    let mut list = vec![
        hc::ParrotParams::new().id(held[0].id).name("Grace OMalley"),
        hc::ParrotParams::new()
            .id(held[1].id)
            .name("Privateers Greed"),
    ];
    if blank {
        list.insert(1, hc::ParrotParams::new());
    }
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, list);
    let saved = graph.save_saved().on(tx).await.unwrap();
    saved.nested_target(hc::Pirate::parrots)
}

#[tokio::test]
async fn nested_attributes__test_assigning_nested_attributes_target() {
    let cx = Cx::new(FIXTURES).await;
    use_class("HasMany");
    let tx = cx.tx().await;
    check("L899", &bird_target(&tx, false).await);
    use_class("HasAndBelongsToMany");
    check("L899", &parrot_target(&tx, false).await);
}

#[tokio::test]
async fn nested_attributes__test_assigning_nested_attributes_target_with_nil_placeholder_for_rejected_item(
) {
    let cx = Cx::new(FIXTURES).await;
    use_class("HasMany");
    let tx = cx.tx().await;
    check("L907", &bird_target(&tx, true).await);
    use_class("HasAndBelongsToMany");
    check("L907", &parrot_target(&tx, true).await);
}

#[tokio::test]
async fn nested_attributes__test_attr_accessor_of_child_should_be_value_provided_during_update() {
    let cx = Cx::new(&["owners", "pets"]).await;
    let tx = cx.tx().await;
    xf::reset_pet_after_destroy_output();
    let ashley = xf::XfOwner::query()
        .filter(xf::XfOwner::name.eq("ashley"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let chew = xf::XfPet::query()
        .filter(xf::XfPet::name.eq("chew"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let pets: NestedMany<xf::XfPetParams> = serde_json::from_str(&format!(
        r#"{{"1": {{"id": {}, "name": "Foo2", "current_user": "John", "_destroy": true}}}}"#,
        chew.pet_id.get()
    ))
    .unwrap();
    Graph::of(&ashley)
        .nested(xf::XfOwner::pets, pets)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1055", &xf::pet_after_destroy_output());
}

#[tokio::test]
async fn nested_attributes__test_circular_references_do_not_perform_unnecessary_queries() {
    use loco_orm_conformance::ar::assoc::xf2::*;
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ship.parts.build(name: "Stern")`, `ship.treasures.build(looter: part)`: the part is saved
    // once, by the attachment that holds it, and the treasure reads it from there.
    // Rails' test transaction is already open and written to (fixtures), so `save!` is a real
    // savepoint; write one row first so this one is too.
    XfShip::new()
        .set(XfShip::name, "warm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = loco_orm::Sibling::<XfShipPart>::new();
    let graph = Graph::create(XfShip::new().set(XfShip::name, "The Black Rock"))
        .has_many(
            XfShip::parts,
            Graph::create(XfShipPart::new().set(XfShipPart::name, "Stern")).saved_into(&part),
        )
        .has_many(
            XfShip::treasures,
            Graph::create(XfTreasure::new()).belongs_to_morph(XfTreasure::looter, part.clone()),
        );
    let (saved, sql, control) = capture_counted(graph.save().on(&tx)).await;
    saved.unwrap();
    check("L1160", &(sql.statements.len() + control));
}

#[tokio::test]
async fn nested_attributes__test_should_build_a_new_record_based_on_the_delegated_type() {
    use loco_orm_conformance::ar::assoc::xf3::*;
    let _cx = Cx::new(&[]).await;
    let params: Xf3MessageParams = serde_json::from_str(r#"{"subject": "Hello world!"}"#).unwrap();
    // `Entry.new(entryable_type: "Message", entryable_attributes: { subject: "Hello world!" })`.
    let graph =
        Graph::create(Xf3Entry::new()).nested_morph::<_, Xf3Message>(Xf3Entry::entryable, params);
    let built = graph.morph_target::<_, Xf3Message>(Xf3Entry::entryable);
    check_held(
        "L1244",
        &["refute_predicate"],
        built.as_ref().is_some_and(loco_orm::Attached::new_record),
    );
    check("L1245", &built.and_then(|m| m.get(Xf3Message::subject)));
}
