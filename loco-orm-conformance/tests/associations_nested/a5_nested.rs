//! `nested_attributes_test.rb`, the rows deferred before unit A5 (D164).
//!
//! `pirate.attributes = { ship_attributes: { parts_attributes: [..] } }; pirate.save` is a graph
//! per level: `Graph::of(&pirate).has_one(.., Graph::of(&ship).has_many(.., Graph::of(&part)
//! .nested(.., params)))`; a record changed in memory is `Graph::update(..)`.
//! `assert_difference("@part.trinkets.count", n)` is the difference of the stored count.
#![allow(non_snake_case)]
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "the #[model] params struct derives PartialEq over all-Eq fields; test code"
)]
use loco_orm::load::Relation;
use loco_orm_conformance::ar::assoc::a5::*;
use loco_orm_conformance::ar::assoc::n2;
use loco_orm_conformance::ar::hc;
use loco_orm_conformance::oracle::{check_held, use_class};
use loco_orm_conformance::prelude::*;

use crate::nested_attributes::{birds, hc_parrots, hc_pirate_with_parrots, pirate_with_birds};

/// `autosave` on the declaration (`reflect_on_association(..).options[:autosave]`).
fn autosaves<R: Relation>(_relation: R) -> bool {
    R::AUTOSAVE == Some(true)
}

/// `{ ship_attributes: { id:, parts_attributes: [{ id:, trinkets_attributes: [trinket] }] } }`.
fn ship_params(ship: &NestedShip, part: &NestedPart, trinket: &str) -> NestedShipParams {
    serde_json::from_str(&format!(
        r#"{{"id": {}, "parts_attributes": [{{"id": {}, "trinkets_attributes": [{trinket}]}}]}}"#,
        ship.id.get(),
        part.id.get()
    ))
    .unwrap()
}

/// `{ parts_attributes: [{ id:, trinkets_attributes: [trinket] }] }`.
fn part_params(part: &NestedPart, trinket: &str) -> Vec<NestedPartParams> {
    serde_json::from_str(&format!(
        r#"[{{"id": {}, "trinkets_attributes": [{trinket}]}}]"#,
        part.id.get()
    ))
    .unwrap()
}

async fn pirate_with_hierarchy(
    tx: &Transaction<'_>,
) -> (NestedPirate, NestedShip, NestedPart, NestedTrinket) {
    let pirate = NestedPirate::new()
        .set(
            NestedPirate::catchphrase,
            "My baby takes tha mornin' train!",
        )
        .create()
        .on(tx)
        .await
        .unwrap();
    let (ship, part, trinket) = ship_with_hierarchy_of(Some(&pirate), tx).await;
    (pirate, ship, part, trinket)
}

async fn ship_with_hierarchy_of(
    pirate: Option<&NestedPirate>,
    tx: &Transaction<'_>,
) -> (NestedShip, NestedPart, NestedTrinket) {
    let new = NestedShip::new().set(NestedShip::name, "The good ship Dollypop");
    let ship = match pirate {
        Some(pirate) => pirate
            .assoc(NestedPirate::ship)
            .create(new)
            .on(tx)
            .await
            .unwrap(),
        None => new.create().on(tx).await.unwrap(),
    };
    let part = ship
        .assoc(NestedShip::parts)
        .create(NestedPart::new().set(NestedPart::name, "Mast"))
        .on(tx)
        .await
        .unwrap();
    let trinket = part
        .assoc(NestedPart::trinkets)
        .create(NestedTrinket::new().set(NestedTrinket::name, "Necklace"))
        .on(tx)
        .await
        .unwrap();
    (ship, part, trinket)
}

async fn trinkets(part: &NestedPart, tx: &Transaction<'_>) -> i64 {
    part.related(NestedPart::trinkets)
        .count()
        .on(tx)
        .await
        .unwrap() as i64
}

// ---- autosave is on whenever nested attributes are accepted ---------------------------------------

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association() {
    let _cx = Cx::new(&[]).await;
    check("L402", &autosaves(NestedPirate::ship));
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association_2() {
    let _cx = Cx::new(&[]).await;
    check("L593", &autosaves(NestedPart::ship));
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association_3() {
    let _cx = Cx::new(&[]).await;
    check("L858", &autosaves(NestedShip::parts));
}

// ---- a has_one that itself has autosave associations ----------------------------------------------

#[tokio::test]
async fn nested_attributes__test_when_great_grandchild_changed_in_memory_saving_parent_should_save_great_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship, part, trinket) = pirate_with_hierarchy(&tx).await;
    Graph::of(&pirate)
        .has_one(
            NestedPirate::ship,
            Graph::of(&ship).has_many(
                NestedShip::parts,
                Graph::of(&part).has_many(
                    NestedPart::trinkets,
                    Graph::update(trinket.clone().change().set(NestedTrinket::name, "changed")),
                ),
            ),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1072",
        &NestedTrinket::find(trinket.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn nested_attributes__test_when_great_grandchild_changed_via_attributes_saving_parent_should_save_great_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship, part, trinket) = pirate_with_hierarchy(&tx).await;
    let params = format!(r#"{{"id": {}, "name": "changed"}}"#, trinket.id.get());
    Graph::of(&pirate)
        .nested(NestedPirate::ship, ship_params(&ship, &part, &params))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1078",
        &NestedTrinket::find(trinket.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn nested_attributes__test_when_great_grandchild_marked_for_destruction_via_attributes_saving_parent_should_destroy_great_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship, part, trinket) = pirate_with_hierarchy(&tx).await;
    let before = trinkets(&part, &tx).await;
    let params = format!(r#"{{"id": {}, "_destroy": true}}"#, trinket.id.get());
    Graph::of(&pirate)
        .nested(NestedPirate::ship, ship_params(&ship, &part, &params))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1083", &(trinkets(&part, &tx).await - before));
}

#[tokio::test]
async fn nested_attributes__test_when_great_grandchild_added_via_attributes_saving_parent_should_create_great_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship, part, _trinket) = pirate_with_hierarchy(&tx).await;
    let before = trinkets(&part, &tx).await;
    Graph::of(&pirate)
        .nested(
            NestedPirate::ship,
            ship_params(&ship, &part, r#"{"name": "created"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1088", &(trinkets(&part, &tx).await - before));
}

// ---- a has_many that itself has autosave associations ---------------------------------------------

#[tokio::test]
async fn nested_attributes__test_when_grandchild_changed_in_memory_saving_parent_should_save_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, trinket) = ship_with_hierarchy_of(None, &tx).await;
    Graph::of(&ship)
        .has_many(
            NestedShip::parts,
            Graph::of(&part).has_many(
                NestedPart::trinkets,
                Graph::update(trinket.clone().change().set(NestedTrinket::name, "changed")),
            ),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1129",
        &NestedTrinket::find(trinket.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn nested_attributes__test_when_grandchild_changed_via_attributes_saving_parent_should_save_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, trinket) = ship_with_hierarchy_of(None, &tx).await;
    let params = format!(r#"{{"id": {}, "name": "changed"}}"#, trinket.id.get());
    Graph::of(&ship)
        .nested(NestedShip::parts, part_params(&part, &params))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1135",
        &NestedTrinket::find(trinket.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn nested_attributes__test_when_grandchild_marked_for_destruction_via_attributes_saving_parent_should_destroy_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, trinket) = ship_with_hierarchy_of(None, &tx).await;
    let before = trinkets(&part, &tx).await;
    let params = format!(r#"{{"id": {}, "_destroy": true}}"#, trinket.id.get());
    Graph::of(&ship)
        .nested(NestedShip::parts, part_params(&part, &params))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1140", &(trinkets(&part, &tx).await - before));
}

#[tokio::test]
async fn nested_attributes__test_when_grandchild_added_via_attributes_saving_parent_should_create_grandchild(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, _trinket) = ship_with_hierarchy_of(None, &tx).await;
    let before = trinkets(&part, &tx).await;
    Graph::of(&ship)
        .nested(
            NestedShip::parts,
            part_params(&part, r#"{"name": "created"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1145", &(trinkets(&part, &tx).await - before));
}

// ---- a nested belongs_to is validated ------------------------------------------------------------

#[tokio::test]
async fn nested_attributes__test_nested_singular_associations_are_validated() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let ship: NestedShipParams = serde_json::from_str(r#"{"name": null}"#).unwrap();
    let graph = Graph::create(NestedPart::new().set(NestedPart::name, "Stern"))
        .nested(NestedPart::ship, ship);
    let errors = graph.validate();
    check("L1168", &errors.is_err());
    check("L1169", &errors.unwrap_err().full_messages());
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_records_with_non_standard_primary_key() {
    let cx = Cx::new(&["owners", "pets"]).await;
    let tx = cx.tx().await;
    let owner = PetOwner::query()
        .filter(PetOwner::name.eq("ashley"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let pet = |name: &str| {
        OwnedPet::query()
            .filter(OwnedPet::name.eq(name))
            .first()
            .on(&tx)
    };
    let (chew, mochi) = (
        pet("chew").await.unwrap().unwrap(),
        pet("mochi").await.unwrap().unwrap(),
    );
    let params: NestedMany<OwnedPetParams> = serde_json::from_str(&format!(
        r#"{{"0": {{"id": {}, "name": "Foo"}}, "1": {{"id": {}, "name": "Bar"}}}}"#,
        chew.pet_id.get(),
        mochi.pet_id.get()
    ))
    .unwrap();
    Graph::of(&owner)
        .nested(PetOwner::pets, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let names: Vec<_> = owner
        .related(PetOwner::pets)
        .order(OwnedPet::pet_id)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    check("L1044", &names);
}

// ---- a `has_many` declared in an STI subclass (autosave_association_test.rb:2419, D456) -----------
//
// `Firm` declares `has_many :projects`; `Agency < Firm` declares it again, with
// `accepts_nested_attributes_for :projects`. Each model has its own relation of that name.

/// The class names stored in `companies.type` for the agency hierarchy.
#[db_enum]
pub enum AgencyKind {
    #[stored("Firm")]
    Firm,
    #[stored("Agency")]
    Agency,
}

/// `Firm`, the parent class: `has_many :projects`, which takes no nested attributes.
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [AgencyKind::Firm, AgencyKind::Agency])
)]
#[has_many(projects: AgencyFirmProject, foreign_key = firm_id)]
pub struct AgencyFirm {
    pub id: Id<AgencyFirm>,
    #[column(name = "type")]
    pub type_: AgencyKind,
    pub name: Option<String>,
}

/// `Project` as `Firm` declares it.
#[model(table_name = "projects")]
pub struct AgencyFirmProject {
    pub id: Id<AgencyFirmProject>,
    pub name: Option<String>,
    pub firm_id: Option<Id<AgencyFirm>>,
}

/// `Agency < Firm`: declares `has_many :projects` again, with nested attributes.
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [AgencyKind::Agency], within = [AgencyFirm])
)]
#[has_many(projects: AgencyProject, foreign_key = firm_id, nested)]
pub struct Agency {
    pub id: Id<Agency>,
    #[column(name = "type")]
    pub type_: AgencyKind,
    pub name: Option<String>,
}

/// `Project` of an agency.
#[model(table_name = "projects", params)]
pub struct AgencyProject {
    pub id: Id<AgencyProject>,
    pub name: Option<String>,
    pub firm_id: Option<Id<Agency>>,
}

#[tokio::test]
async fn autosave_association__test_should_update_children_when_association_redefined_in_subclass()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let agency = Agency::new()
        .set(Agency::name, "Agency")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let project = AgencyProject::new()
        .set(AgencyProject::name, "Initial")
        .set(AgencyProject::firm_id, agency.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let params: AgencyProjectParams = serde_json::from_str(&format!(
        r#"{{"id": {}, "name": "Updated"}}"#,
        project.id.get()
    ))
    .unwrap();
    Graph::of(&agency)
        .nested(Agency::projects, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2432",
        &AgencyProject::find(project.id).on(&tx).await.unwrap().name,
    );
    // The same agency read as a `Firm` has the project through the relation it redefines.
    let firm = agency.becomes::<AgencyFirm>().unwrap();
    let held = firm.related(AgencyFirm::projects).count().on(&tx).await;
    if held.unwrap() != 1 {
        panic!("the firm's own relation reaches the project");
    }
}

// ---- `valid?` does not read what it does not need -------------------------------------------------

/// `@trinket.name = "changed"; Ship.create!(..); ShipPart.create!(..); assert_no_queries { @x.valid? }`:
/// validating a graph is a pure function of what was attached, so no statement is sent whatever
/// extra rows the tables hold.
#[tokio::test]
async fn nested_attributes__test_when_extra_records_exist_for_associations_validate_which_calls_nested_records_changed_for_autosave_should_not_load_them_up(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship, part, trinket) = pirate_with_hierarchy(&tx).await;
    NestedShip::new()
        .set(NestedShip::name, "The Black Rock")
        .set(NestedShip::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    NestedPart::new()
        .set(NestedPart::name, "Stern")
        .set(NestedPart::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = Graph::of(&pirate).has_one(
        NestedPirate::ship,
        Graph::of(&ship).has_many(
            NestedShip::parts,
            Graph::of(&part).has_many(
                NestedPart::trinkets,
                Graph::update(trinket.clone().change().set(NestedTrinket::name, "changed")),
            ),
        ),
    );
    let (valid, sql) = capture(async { graph.validate() }).await;
    valid.unwrap();
    check("L1095", &sql.statements.len());
}

#[tokio::test]
async fn nested_attributes__test_when_extra_records_exist_for_associations_validate_which_calls_nested_records_changed_for_autosave_should_not_load_them_up_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, trinket) = ship_with_hierarchy_of(None, &tx).await;
    NestedShip::new()
        .set(NestedShip::name, "The Black Rock")
        .create()
        .on(&tx)
        .await
        .unwrap();
    NestedPart::new()
        .set(NestedPart::name, "Stern")
        .set(NestedPart::ship_id, ship.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = Graph::of(&ship).has_many(
        NestedShip::parts,
        Graph::of(&part).has_many(
            NestedPart::trinkets,
            Graph::update(trinket.clone().change().set(NestedTrinket::name, "changed")),
        ),
    );
    let (valid, sql) = capture(async { graph.validate() }).await;
    valid.unwrap();
    check("L1152", &sql.statements.len());
}

// ---- unit XI (D2807): attributes assigned to an association that is not loaded, read before the save ------------

/// `@ship.parts_attributes = [{ id: @part.id, name: "Deck" }]`: the ship's graph holds the one part with the new name
/// before anything is saved (`:1108`).
#[tokio::test]
async fn nested_attributes__test_if_association_is_not_loaded_and_association_record_is_saved_and_then_in_memory_record_attributes_should_be_saved(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, _trinket) = ship_with_hierarchy_of(None, &tx).await;
    let params: Vec<NestedPartParams> =
        serde_json::from_str(&format!(r#"[{{"id": {}, "name": "Deck"}}]"#, part.id.get())).unwrap();
    let graph = Graph::of(&ship).nested(NestedShip::parts, params);
    let targets = graph.targets(NestedShip::parts);
    check("L1110", &targets.len());
    check("L1111", &targets[0].get(NestedPart::name));
}

/// `@ship.parts_attributes = [{ id: @part.id, trinkets_attributes: [{ id: @trinket.id, name: "Ruby" }] }]`: the part is
/// unchanged ("Mast"), the one target stays one, and the grandchild has its new name before and after the save (`:1114`).
#[tokio::test]
async fn nested_attributes__test_if_association_is_not_loaded_and_child_doesn_t_change_and_i_am_saving_a_grandchild_then_in_memory_record_should_be_used(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, part, trinket) = ship_with_hierarchy_of(None, &tx).await;
    let params: Vec<NestedPartParams> = serde_json::from_str(&format!(
        r#"[{{"id": {}, "trinkets_attributes": [{{"id": {}, "name": "Ruby"}}]}}]"#,
        part.id.get(),
        trinket.id.get()
    ))
    .unwrap();
    // `ship.parts[0].trinkets[0]` before the save: a graph lists the targets of its own record, so
    // the attributes the part's entry holds are read on the part.
    let inner = Graph::of(&part).nested(
        NestedPart::trinkets,
        params[0].trinkets_attributes.clone().unwrap(),
    );
    let held = inner.load_target(NestedPart::trinkets).on(&tx).await;
    check("L1121", &held.unwrap().stored[0].0.name);
    let graph = Graph::of(&ship).nested(NestedShip::parts, params);
    let targets = graph.targets(NestedShip::parts);
    check("L1116", &targets.len());
    let loaded = graph.load_target(NestedShip::parts).on(&tx).await.unwrap();
    check("L1117", &loaded.stored[0].0.name);
    let again = graph.targets(NestedShip::parts).len();
    check_held("L1118", &["assert_no_difference"], again == 1);
    graph.save().on(&tx).await.unwrap();
    let parts = ship.related(NestedShip::parts).all().on(&tx).await.unwrap();
    let ruby = parts[0]
        .related(NestedPart::trinkets)
        .all()
        .on(&tx)
        .await
        .unwrap()[0]
        .name
        .clone();
    check("L1123", &ruby);
}

/// `@pirate.birds_attributes = { "foo" => { "_destroy" => "0" } }` (`:768`): the `_destroy` key is a control key of the params,
/// not an attribute of the record; reading it into the params and attaching it raises nothing and sets no column.
#[tokio::test]
async fn nested_attributes__test_should_not_assign_destroy_key_to_a_record() {
    let cx = Cx::new(&[]).await;
    use_class("HasMany");
    let tx = cx.tx().await;
    let params = r#"{"foo": {"_destroy": "0"}}"#;
    // One bird is built, and it has no name.
    let (pirate, _one, _two) = pirate_with_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(n2::Pirate::birds, birds(params));
    let held = graph.targets(n2::Pirate::birds);
    let plain = held.len() == 1 && held[0].new_record() && held[0].get(n2::Bird::name).is_none();
    check_held("L769", &["assert_nothing_raised"], plain);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, hc_parrots(params));
    let held = graph.targets(hc::Pirate::parrots);
    let plain = held.len() == 1 && held[0].new_record() && held[0].get(hc::Parrot::name).is_none();
    check_held("L769", &["assert_nothing_raised"], plain);
}
