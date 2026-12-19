//! Nested attributes (unit N2, D124): `Graph::of(&captain).nested(Captain::birds, params)`.
//! SQL snapshots for SQLite and Postgres; behaviour on SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §60 is `guide_example`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Graph, NestedMany};

fn no_blank_name(bird: &BirdParams) -> bool {
    bird.name.as_ref().and_then(Option::as_deref) == Some("skip me")
}

#[model(table_name = "n2f_captains", params)]
#[has_one(ship: Ship, foreign_key = captain_id, nested(allow_destroy, reject_all_blank))]
#[has_one(solo_ship: Ship, foreign_key = captain_id, nested(update_only))]
#[has_many(birds: Bird, foreign_key = captain_id, nested(allow_destroy, limit = 2, reject_if = no_blank_name, index_errors))]
pub struct Captain {
    pub id: Id<Captain>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "n2f_ships", params)]
#[belongs_to(captain: Captain, nested(allow_destroy))]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "n2f_birds", params)]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: String,
    pub captain_id: Option<Id<Captain>>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE n2f_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE n2f_ships (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
    "CREATE TABLE n2f_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, color TEXT NOT NULL DEFAULT '', captain_id INTEGER)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS n2f_birds",
    "DROP TABLE IF EXISTS n2f_ships",
    "DROP TABLE IF EXISTS n2f_captains",
    "CREATE TABLE n2f_captains (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE n2f_ships (id bigserial PRIMARY KEY, name text, captain_id bigint)",
    "CREATE TABLE n2f_birds (id bigserial PRIMARY KEY, name text, color text NOT NULL DEFAULT '', captain_id bigint)",
];

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .collect()
}

/// What a Loco controller does: the JSON body is the params, the graph applies them.
/// `captain.update(birds_attributes: [{name: "Polly"}, {id: 3, color: "red"}, {id: 4, _destroy: "1"}])`.
async fn guide_example(db: &Db, captain: &Captain, body: &str) -> Result<Captain> {
    #[derive(serde::Deserialize)]
    struct Form {
        birds: NestedMany<BirdParams>,
    }
    let form: Form = serde_json::from_str(body).expect("params");
    Graph::of(captain)
        .nested(Captain::birds, form.birds)
        .save()
        .on(db)
        .await
}

async fn count_birds(db: &Db) -> Result<i64> {
    Bird::query().count().on(db).await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let hook = Captain::new()
        .set(Captain::name, "Hook")
        .create()
        .on(db)
        .await?;

    // New records from a JSON list, a Rails-style hash keyed by position (kept in the order written).
    seen.take();
    guide_example(
        db,
        &hook,
        r#"{"birds": {"1": {"name": "Kiwi", "color": "brown"}, "0": {"name": "Polly", "color": "green"}}}"#,
    )
    .await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"INSERT INTO "n2f_birds" ("name", "color", "captain_id") VALUES (?, ?, ?)"#,
            r#"INSERT INTO "n2f_birds" ("name", "color", "captain_id") VALUES (?, ?, ?)"#,
        ]
    );
    let birds = hook
        .related(Captain::birds)
        .order(Bird::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        birds
            .iter()
            .map(|b| b.name.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["Kiwi", "Polly"]
    );

    // An id updates only that record of this owner (only the named ids are read);
    // `_destroy` removes one (the string "1" is truthy).
    let (polly, kiwi) = (birds[0].clone(), birds[1].clone());
    seen.take();
    let body = format!(
        r#"{{"birds": [{{"id": "{}", "color": "red"}}, {{"id": {}, "_destroy": "1"}}]}}"#,
        polly.id.get(),
        kiwi.id.get()
    );
    guide_example(db, &hook, &body).await?;
    let statements = plain(seen.take());
    assert_eq!(statements.len(), 3, "{statements:?}");
    assert!(
        statements[0].starts_with(r#"SELECT"#)
            && statements[0].contains(r#""n2f_birds"."id" IN (?, ?)"#)
    );
    assert_eq!(
        statements[1],
        r#"DELETE FROM "n2f_birds" WHERE "n2f_birds"."id" = ?"#
    );
    assert_eq!(
        statements[2],
        r#"UPDATE "n2f_birds" SET "color" = ? WHERE "n2f_birds"."id" = ?"#
    );
    assert_eq!(count_birds(db).await?, 1);
    assert_eq!(Bird::find(polly.id).on(db).await?.color, "red");

    // An id this owner does not have: a typed error naming it, nothing written.
    let other = Captain::new()
        .set(Captain::name, "Smee")
        .create()
        .on(db)
        .await?;
    let stranger = Bird::new()
        .set(Bird::name, "Tweety")
        .set(Bird::color, "y")
        .set(Bird::captain_id, other.id)
        .create()
        .on(db)
        .await?;
    let missing = Graph::of(&hook)
        .nested(
            Captain::birds,
            BirdParams::new().id(stranger.id).name("Stolen"),
        )
        .save()
        .on(db)
        .await;
    match missing {
        Err(Error::NestedNotFound {
            relation,
            model,
            id,
            owner,
            ..
        }) => {
            assert_eq!((relation, model, owner), ("birds", "Bird", "Captain"));
            assert_eq!(id, stranger.id.get().to_string());
        }
        other => panic!("expected NestedNotFound, got {other:?}"),
    }
    assert_eq!(
        Bird::find(stranger.id).on(db).await?.name.as_deref(),
        Some("Tweety")
    );

    // `limit = 2`: three records are refused before any statement.
    seen.take();
    let too_many = Graph::of(&hook)
        .nested(
            Captain::birds,
            vec![
                BirdParams::new().name("a"),
                BirdParams::new().name("b"),
                BirdParams::new().name("c"),
            ],
        )
        .save()
        .on(db)
        .await;
    assert!(matches!(
        too_many,
        Err(Error::TooManyRecords {
            relation: "birds",
            limit: 2,
            given: 3
        })
    ));
    assert!(seen.take().is_empty());

    // `reject_if`: the record is skipped; a blank name fails validation, indexed.
    let before = count_birds(db).await?;
    Graph::of(&hook)
        .nested(Captain::birds, BirdParams::new().name("skip me"))
        .save()
        .on(db)
        .await?;
    assert_eq!(count_birds(db).await?, before);
    let invalid = Graph::of(&hook)
        .nested(
            Captain::birds,
            vec![BirdParams::new().name("fine"), BirdParams::new().name("")],
        )
        .save()
        .on(db)
        .await;
    let Err(Error::Validation(errors)) = invalid else {
        panic!("a blank bird name is invalid");
    };
    assert_eq!(errors.on_assoc_at(Captain::birds, 1, Bird::name).count(), 1);
    assert_eq!(errors.on_assoc_at(Captain::birds, 0, Bird::name).count(), 0);
    assert_eq!(count_birds(db).await?, before);

    // Unknown attributes do not deserialize.
    assert!(serde_json::from_str::<BirdParams>(r#"{"sail": true}"#).is_err());
    assert!(serde_json::from_str::<BirdParams>(r#"{"id": "", "_destroy": "0"}"#).is_ok());

    // has_one: no id builds a new ship and frees the old one; `reject_all_blank` skips blanks.
    let first = Graph::of(&other)
        .nested(Captain::ship, ShipParams::new().name("Revenge"))
        .save()
        .on(db)
        .await?;
    assert_eq!(first.id, other.id);
    let revenge = other.related(Captain::ship).first().on(db).await?.unwrap();
    Graph::of(&other)
        .nested(Captain::ship, ShipParams::new().name("Adventure"))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        other
            .related(Captain::ship)
            .first()
            .on(db)
            .await?
            .unwrap()
            .name
            .as_deref(),
        Some("Adventure")
    );
    assert_eq!(Ship::find(revenge.id).on(db).await?.captain_id, None);
    let ships = Ship::query().count().on(db).await?;
    Graph::of(&other)
        .nested(Captain::ship, ShipParams::new())
        .save()
        .on(db)
        .await?;
    // `reject_all_blank` with `_destroy` and no id builds nothing either.
    Graph::of(&other)
        .nested(Captain::ship, ShipParams::new().name("").destroy())
        .save()
        .on(db)
        .await?;
    assert_eq!(Ship::query().count().on(db).await?, ships);

    // `update_only` updates the current record whatever the id says.
    Graph::of(&other)
        .nested(Captain::solo_ship, ShipParams::new().name("Renamed"))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        other
            .related(Captain::ship)
            .first()
            .on(db)
            .await?
            .unwrap()
            .name
            .as_deref(),
        Some("Renamed")
    );

    // belongs_to: the ship's captain is updated in place; `_destroy` frees the key and
    // deletes the captain.
    let ship = other.related(Captain::ship).first().on(db).await?.unwrap();
    Graph::of(&ship)
        .nested(
            Ship::captain,
            CaptainParams::new().id(other.id).name("Smee II"),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Captain::find(other.id).on(db).await?.name.as_deref(),
        Some("Smee II")
    );
    let ship = Ship::find(ship.id).on(db).await?;
    let freed = Graph::of(&ship)
        .nested(Ship::captain, CaptainParams::new().id(other.id).destroy())
        .save()
        .on(db)
        .await?;
    assert_eq!(freed.captain_id, None);
    assert!(Captain::find(other.id).on(db).await.is_err());

    // A ship created with its captain through nested attributes on a new record.
    let created = Graph::create(Ship::new().set(Ship::name, "Queen Anne"))
        .nested(Ship::captain, CaptainParams::new().name("Teach"))
        .save()
        .on(db)
        .await?;
    let teach = Captain::find(created.captain_id.unwrap()).on(db).await?;
    assert_eq!(teach.name.as_deref(), Some("Teach"));
    let _ = ErrorKind::Blank;

    // Nothing is written when a nested entry is invalid, even inside the caller's own
    // transaction (where `save` opens none): the owner's change is not kept.
    let captain = Captain::new()
        .set(Captain::name, "Flint")
        .create()
        .on(db)
        .await?;
    let outcome = db
        .transaction(async |tx| {
            let attempt = Graph::update(captain.clone().change().set(Captain::name, "Billy Bones"))
                .nested(Captain::birds, BirdParams::new().name(""))
                .save()
                .on(tx)
                .await;
            assert!(matches!(attempt, Err(Error::Validation(_))));
            Captain::find(captain.id).on(tx).await
        })
        .await?;
    assert_eq!(outcome.name.as_deref(), Some("Flint"));
    assert_eq!(
        Captain::find(captain.id).on(db).await?.name.as_deref(),
        Some("Flint")
    );

    // `validate()` reports the owner and the new nested records together; an update by id
    // is read at `save`.
    let errors = Graph::create(Captain::new().set(Captain::name, ""))
        .nested(
            Captain::birds,
            vec![BirdParams::new().name("ok"), BirdParams::new().name("")],
        )
        .validate()
        .unwrap_err();
    assert_eq!(errors.on(Captain::name).count(), 1);
    assert_eq!(errors.on_assoc_at(Captain::birds, 1, Bird::name).count(), 1);
    assert_eq!(errors.on_assoc_at(Captain::birds, 0, Bird::name).count(), 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("n2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE n2f_birds",
        "DROP TABLE n2f_ships",
        "DROP TABLE n2f_captains",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
