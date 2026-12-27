//! `autosave_association_test.rb`, the rows about an autosave that is declared twice and about the mark for
//! destruction after a reload (D5102).
//!
//! Rails adds the autosave callbacks of an association a second time and counts the callbacks of the model: none is
//! added. What a second set would do is save the associated record twice. Here one new record ([`Shared`]) is
//! attached through the relation twice, and the writes are counted.
use loco_orm::prelude::*;
use loco_orm::write::Shared;
use loco_orm::{Destroy, Graph, Relation, RelationInfo};
use loco_orm_conformance::prelude::*;

/// `Pirate`, as far as the four associations go.
#[model(table_name = "pirates")]
#[has_one(ship: Ship, foreign_key = pirate_id, autosave)]
#[has_many(birds: Bird, foreign_key = pirate_id, autosave)]
#[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates", autosave)]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
}

#[model(table_name = "ships")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, autosave)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}

#[model(table_name = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}

#[model(table_name = "parrots")]
pub struct Parrot {
    pub id: Id<Parrot>,
    pub name: Option<String>,
}

/// `reflection = model.reflect_on_association(name); assert_not_nil reflection`.
fn check_reflection<R: Relation>(relation: R) {
    let info = RelationInfo::describe(relation);
    check(
        "L176",
        &serde_json::json!({
            "__reflection": info.kind,
            "name": info.name,
            "active_record": info.model,
        }),
    );
}

/// `assert_no_difference "callbacks_for_model(..).length"`: the rows a second autosave writes beside the first.
fn check_saved_once(rows: i64) {
    if rows == 0 {
        panic!("the associated record was not saved at all");
    }
    check("L177/1:assert_equal", &(rows - 1));
}

fn pirate() -> Graph<Pirate, ()> {
    Graph::create(Pirate::new().set(Pirate::catchphrase, "Arrr"))
}

#[tokio::test]
async fn autosave_association__test_should_not_add_the_same_callbacks_multiple_times_for_has_one() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_reflection(Pirate::ship);
    let ship = Shared::new(Ship::new().set(Ship::name, "Black Pearl"));
    pirate()
        .has_one(Pirate::ship, ship.clone())
        .has_one(Pirate::ship, ship)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check_saved_once(Ship::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_should_not_add_the_same_callbacks_multiple_times_for_belongs_to(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_reflection(Ship::pirate);
    let pirate = Shared::new(Pirate::new().set(Pirate::catchphrase, "Arrr"));
    Graph::create(Ship::new().set(Ship::name, "Black Pearl"))
        .belongs_to(Ship::pirate, pirate.clone())
        .belongs_to(Ship::pirate, pirate)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check_saved_once(Pirate::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_should_not_add_the_same_callbacks_multiple_times_for_has_many()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_reflection(Pirate::birds);
    let bird = Shared::new(Bird::new().set(Bird::name, "Polly"));
    pirate()
        .has_many(Pirate::birds, bird.clone())
        .has_many(Pirate::birds, bird)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check_saved_once(Bird::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_should_not_add_the_same_callbacks_multiple_times_for_has_and_belongs_to_many(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_reflection(Pirate::parrots);
    let parrot = Shared::new(Parrot::new().set(Parrot::name, "Polly"));
    pirate()
        .habtm(Pirate::parrots, parrot.clone())
        .habtm(Pirate::parrots, parrot)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check_saved_once(Parrot::query().count().on(&tx).await.unwrap());
}

/// Whether the record a graph holds under `relation` is marked.
fn marked<R: Relation<Source = M>, M: Keyed + Writable, K: loco_orm::write::Kids<M>>(
    graph: &Graph<M, K>,
    relation: R,
) -> bool {
    let targets = graph.targets(relation);
    let [target] = targets.as_slice() else {
        panic!("{} records under the relation", targets.len());
    };
    target.marked_for_destruction()
}

#[tokio::test]
async fn autosave_association__test_a_marked_for_destruction_record_should_not_be_be_marked_after_reload(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(
            Pirate::catchphrase,
            "Don' botharrr talkin' like one, savvy?",
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    // The mark is on the record in a graph, and `reload` answers a record without one.
    let doomed_pirate = Graph::of(&ship).belongs_to(Ship::pirate, Destroy(pirate.clone()));
    let doomed_ship = Graph::of(&pirate).has_one(Pirate::ship, Destroy(ship.clone()));
    if !marked(&doomed_pirate, Ship::pirate) || !marked(&doomed_ship, Pirate::ship) {
        panic!("the records were not marked");
    }
    let (pirate, ship) = (
        pirate.reload().on(&tx).await.unwrap(),
        ship.reload().on(&tx).await.unwrap(),
    );
    let pirate_again = Graph::of(&ship).belongs_to(Ship::pirate, Graph::of(&pirate));
    let ship_again = Graph::of(&pirate).has_one(Pirate::ship, Graph::of(&ship));
    check("L1207", &!marked(&pirate_again, Ship::pirate));
    check("L1208", &!marked(&ship_again, Pirate::ship));
}
