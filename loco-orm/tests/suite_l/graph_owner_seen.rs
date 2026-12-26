//! Whether a new child's rules see the owner a [`Graph`] attaches it to. Rails hands the child an
//! owner that is not saved through the inverse of the relation, so without one (`inverse_of: false`)
//! `validates :ship, presence: true` refuses the save; a stored owner has a key to give. The expected answers are those of Rails 8.1.4.1.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::{raw, Graph};

use crate::common;

#[model(table_name = "os_ships")]
#[has_many(parts: Part, foreign_key = ship_id, inverse_of = ship, nested)]
#[has_many(plain_parts: Part, foreign_key = ship_id, inverse_of = false, nested)]
#[has_many(quiet_parts: Part, foreign_key = ship_id, inverse_of = false, validate = false)]
#[has_one(mast: Part, foreign_key = ship_id, inverse_of = ship, autosave)]
#[has_one(plain_mast: Part, foreign_key = ship_id, inverse_of = false, autosave)]
#[has_one(loose_mast: Part, foreign_key = ship_id, inverse_of = false)]
#[has_many(sails: Sail, foreign_key = ship_id, inverse_of = ship)]
#[has_many(plain_sails: Sail, foreign_key = ship_id, inverse_of = false)]
#[has_many(decks: Deck, foreign_key = ship_id, inverse_of = ship, nested)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
}

#[model(table_name = "os_parts", params)]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
pub struct Part {
    pub id: Id<Part>,
    #[validate(presence)]
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "os_sails")]
#[belongs_to(ship: Ship, foreign_key = ship_id, required)]
pub struct Sail {
    pub id: Id<Sail>,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "os_decks", params)]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
#[has_many(planks: Plank, foreign_key = deck_id, inverse_of = deck, nested)]
#[has_many(plain_planks: Plank, foreign_key = deck_id, inverse_of = false, nested)]
pub struct Deck {
    pub id: Id<Deck>,
    #[validate(presence)]
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "os_planks", params)]
#[belongs_to(deck: Deck, foreign_key = deck_id)]
pub struct Plank {
    pub id: Id<Plank>,
    #[validate(presence)]
    pub deck_id: Option<Id<Deck>>,
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            ("os_ships", "name TEXT"),
            ("os_parts", "ship_id BIGINT"),
            ("os_sails", "ship_id BIGINT"),
            ("os_decks", "ship_id BIGINT"),
            ("os_planks", "deck_id BIGINT"),
        ] {
            raw::execute(&format!("CREATE TABLE {table} ({id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    out
}

fn params<T: serde::de::DeserializeOwned>(json: serde_json::Value) -> T {
    serde_json::from_value(json).unwrap()
}

/// The failures of a save, or "saved".
macro_rules! told {
    ($db:ident, $graph:expr) => {
        match $graph.save().on($db).await {
            Ok(_) => "saved".to_owned(),
            Err(Error::Validation(errors)) => errors
                .iter()
                .map(|(name, message)| format!("{name} {message}"))
                .collect::<Vec<_>>()
                .join("; "),
            Err(other) => panic!("{other:?}"),
        }
    };
}

#[tokio::test]
async fn a_child_sees_its_unsaved_owner_through_the_inverse() {
    for db in &dbs("os_seen").await {
        let part = || params::<PartParams>(serde_json::json!({}));
        for stored in [false, true] {
            // one ship per save: a `has_one` would push out the part an earlier one left
            let mut ships = Vec::new();
            for _ in 0..10 {
                ships.push(Ship::new().create().on(db).await.unwrap());
            }
            let mut ship = || {
                if stored {
                    Graph::of(&ships.pop().unwrap())
                } else {
                    Graph::create(Ship::new())
                }
            };
            let or = |refused: &str| {
                if stored {
                    "saved".to_owned()
                } else {
                    refused.to_owned()
                }
            };
            // with an inverse
            assert_eq!(
                told!(db, ship().has_many(Ship::parts, Part::new())),
                "saved"
            );
            assert_eq!(told!(db, ship().has_one(Ship::mast, Part::new())), "saved");
            assert_eq!(
                told!(db, ship().has_many(Ship::sails, Sail::new())),
                "saved"
            );
            assert_eq!(told!(db, ship().nested(Ship::parts, [part()])), "saved");

            // without one
            let before = Part::query().count().on(db).await.unwrap();
            assert_eq!(
                told!(db, ship().has_many(Ship::plain_parts, Part::new())),
                or("plain_parts.ship_id can't be blank"),
            );
            assert_eq!(
                told!(db, ship().has_one(Ship::plain_mast, Part::new())),
                or("plain_mast.ship_id can't be blank"),
            );
            // `required` asks for the row when the child is written, and by then the owner has one.
            // Rails asks before the save and refuses it under a new owner.
            assert_eq!(
                told!(db, ship().has_many(Ship::plain_sails, Sail::new())),
                "saved"
            );
            assert_eq!(
                told!(db, ship().nested(Ship::plain_parts, [part()])),
                or("plain_parts.ship_id can't be blank"),
            );
            let after = Part::query().count().on(db).await.unwrap();
            assert_eq!(after - before, if stored { 3 } else { 0 });

            // a relation that does not validate its records saves them, the owner having its key
            assert_eq!(
                told!(db, ship().has_one(Ship::loose_mast, Part::new())),
                "saved"
            );
            assert_eq!(
                told!(db, ship().has_many(Ship::quiet_parts, Part::new())),
                "saved"
            );
        }
    }
}

/// The same one level down: the deck is new whatever the ship is.
#[tokio::test]
async fn a_grandchild_sees_its_unsaved_owner_through_the_inverse() {
    for db in &dbs("os_deep").await {
        let ship = Ship::new().create().on(db).await.unwrap();
        for stored in [false, true] {
            let ship = || {
                if stored {
                    Graph::of(&ship)
                } else {
                    Graph::create(Ship::new())
                }
            };
            let deck = || Graph::create(Deck::new());
            assert_eq!(
                told!(
                    db,
                    ship().has_many(Ship::decks, deck().has_many(Deck::planks, Plank::new()))
                ),
                "saved"
            );
            assert_eq!(
                told!(
                    db,
                    ship().has_many(
                        Ship::decks,
                        deck().has_many(Deck::plain_planks, Plank::new())
                    )
                ),
                "decks.plain_planks.deck_id can't be blank"
            );
            let nested = |json| ship().nested(Ship::decks, [params::<DeckParams>(json)]);
            assert_eq!(
                told!(db, nested(serde_json::json!({"planks_attributes": [{}]}))),
                "saved"
            );
            assert_eq!(
                told!(
                    db,
                    nested(serde_json::json!({"plain_planks_attributes": [{}]}))
                ),
                "decks.plain_planks.deck_id can't be blank"
            );
        }
        assert_eq!(Plank::query().count().on(db).await.unwrap(), 4);
    }
}
