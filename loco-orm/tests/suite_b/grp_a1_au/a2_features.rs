//! Autosave graphs (unit A2, D114): `Graph::create(captain).has_one(Captain::ship, ship).save(&db)`.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §51 is `guide_example`.

// Tests fail by panicking.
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
use loco_orm::Destroy;
use loco_orm::Graph;

#[model(table_name = "a2f_captains")]
#[has_one(ship: Ship, foreign_key = captain_id, autosave)]
#[has_one(plain_ship: Ship, foreign_key = captain_id)]
#[has_one(manual_ship: Ship, foreign_key = captain_id, autosave = false)]
#[has_many(birds: Bird, foreign_key = captain_id, autosave)]
#[has_many(plain_birds: Bird, foreign_key = captain_id)]
#[has_many(unchecked_birds: Bird, foreign_key = captain_id, autosave, validate = false)]
pub struct Captain {
    pub id: Id<Captain>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "a2f_ships")]
#[belongs_to(captain: Captain, autosave)]
#[belongs_to(plain_captain: Captain, foreign_key = captain_id)]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "a2f_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: String,
    pub captain_id: Option<Id<Captain>>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE a2f_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE a2f_ships (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
    "CREATE TABLE a2f_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, color TEXT NOT NULL, captain_id INTEGER)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS a2f_birds",
    "DROP TABLE IF EXISTS a2f_ships",
    "DROP TABLE IF EXISTS a2f_captains",
    "CREATE TABLE a2f_captains (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE a2f_ships (id bigserial PRIMARY KEY, name text, captain_id bigint)",
    "CREATE TABLE a2f_birds (id bigserial PRIMARY KEY, name text, color text NOT NULL, captain_id bigint)",
];

/// Every statement the pool sends once [`Seen::on`] was called, in order.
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

/// The statements, placeholders folded to `?`, `RETURNING` and transaction control dropped.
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

async fn names(db: &Db) -> Result<(i64, i64, i64)> {
    Ok((
        Captain::query().count().on(db).await?,
        Ship::query().count().on(db).await?,
        Bird::query().count().on(db).await?,
    ))
}

/// `captain.build_ship(..); captain.birds.build(..); captain.save`: the parent first, then
/// the children with its key, in one transaction.
async fn guide_example(db: &Db) -> Result<Captain> {
    Graph::create(Captain::new().set(Captain::name, "Hook"))
        .has_one(Captain::ship, Ship::new().set(Ship::name, "Jolly Roger"))
        .has_many(
            Captain::birds,
            Bird::new()
                .set(Bird::name, "Polly")
                .set(Bird::color, "green"),
        )
        .save()
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);

    // A new parent with a has_one and a has_many child: parent first, then children.
    let hook = guide_example(db).await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"INSERT INTO "a2f_captains" ("name") VALUES (?)"#,
            r#"INSERT INTO "a2f_ships" ("name", "captain_id") VALUES (?, ?)"#,
            r#"INSERT INTO "a2f_birds" ("name", "color", "captain_id") VALUES (?, ?, ?)"#,
        ]
    );
    assert_eq!(names(db).await?, (1, 1, 1));
    let ship = hook.related(Captain::ship).first().on(db).await?.unwrap();
    assert_eq!(ship.name.as_deref(), Some("Jolly Roger"));
    assert_eq!(ship.captain_id, Some(hook.id));

    // A belongs_to target is saved first and its key lands on the child.
    seen.take();
    let ship = Graph::create(Ship::new().set(Ship::name, "Revenge"))
        .belongs_to(Ship::captain, Captain::new().set(Captain::name, "Teach"))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        plain(seen.take()),
        [
            r#"INSERT INTO "a2f_captains" ("name") VALUES (?)"#,
            r#"INSERT INTO "a2f_ships" ("name", "captain_id") VALUES (?, ?)"#,
        ]
    );
    let teach = Captain::find(ship.captain_id.unwrap()).on(db).await?;
    assert_eq!(teach.name.as_deref(), Some("Teach"));

    // Validation: the failure is filed on the parent under the relation, nothing is sent.
    let before = names(db).await?;
    seen.take();
    let invalid = Graph::create(Captain::new().set(Captain::name, "Smee"))
        .has_one(Captain::ship, Ship::new().set(Ship::name, ""))
        .has_many(
            Captain::birds,
            Bird::new().set(Bird::name, "ok").set(Bird::color, "red"),
        )
        .has_many(
            Captain::birds,
            Bird::new().set(Bird::name, "").set(Bird::color, "red"),
        )
        .index_errors();
    let Err(errors) = invalid.validate() else {
        panic!("a blank ship name is invalid");
    };
    assert_eq!(errors.on_assoc(Captain::ship, Ship::name).count(), 1);
    assert_eq!(
        errors.kinds_on_assoc(Captain::ship, Ship::name).next(),
        Some(&ErrorKind::Blank)
    );
    assert_eq!(errors.on_assoc_at(Captain::birds, 1, Bird::name).count(), 1);
    assert_eq!(errors.on_assoc_at(Captain::birds, 0, Bird::name).count(), 0);
    assert!(matches!(
        invalid.save().on(db).await,
        Err(Error::Validation(_))
    ));
    assert!(seen.take().is_empty());
    assert_eq!(names(db).await?, before);

    // Without `autosave` the failure is the relation's own `is invalid`.
    let invalid = Graph::create(Captain::new().set(Captain::name, "Smee")).has_many(
        Captain::plain_birds,
        Bird::new().set(Bird::name, "").set(Bird::color, "red"),
    );
    let Err(errors) = invalid.validate() else {
        panic!("a blank bird name is invalid");
    };
    assert_eq!(
        errors.on_relation(Captain::plain_birds).collect::<Vec<_>>(),
        ["is invalid"]
    );
    // `validate = false` skips the child's rules; the write then reaches the database.
    let unchecked = Graph::create(Captain::new().set(Captain::name, "Smee")).has_many(
        Captain::unchecked_birds,
        Bird::new().set(Bird::name, "").set(Bird::color, "red"),
    );
    assert!(unchecked.validate().is_ok());

    // `skip_validation` saves the invalid graph (Rails `save(validate: false)`).
    let smee = Graph::create(Captain::new().set(Captain::name, ""))
        .has_one(Captain::ship, Ship::new().set(Ship::name, ""))
        .skip_validation()
        .save()
        .on(db)
        .await?;
    assert_eq!(smee.name.as_deref(), Some(""));
    assert_eq!(Ship::query().count().on(db).await?, before.1 + 1);

    // A stored child is saved only with `autosave`; a destroy likewise.
    let ship = hook.related(Captain::ship).first().on(db).await?.unwrap();
    Graph::of(&hook)
        .has_one(
            Captain::plain_ship,
            Graph::update(ship.clone().change().set(Ship::name, "Ignored")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Ship::find(ship.id).on(db).await?.name.as_deref(),
        Some("Jolly Roger")
    );
    Graph::of(&hook)
        .has_one(
            Captain::ship,
            Graph::update(ship.clone().change().set(Ship::name, "Black Pearl")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Ship::find(ship.id).on(db).await?.name.as_deref(),
        Some("Black Pearl")
    );
    Graph::of(&hook)
        .has_one(Captain::plain_ship, Destroy(ship.clone()))
        .save()
        .on(db)
        .await?;
    assert!(Ship::find(ship.id).on(db).await.is_ok());
    seen.take();
    Graph::of(&hook)
        .has_one(Captain::ship, Destroy(ship.clone()))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        plain(seen.take()),
        [r#"DELETE FROM "a2f_ships" WHERE "a2f_ships"."id" = ?"#]
    );
    assert!(matches!(
        Ship::find(ship.id).on(db).await,
        Err(Error::NotFound { .. })
    ));

    // `autosave = false`: nothing attached is written.
    let before = names(db).await?;
    Graph::create(Captain::new().set(Captain::name, "Flint"))
        .has_one(Captain::manual_ship, Ship::new().set(Ship::name, "Walrus"))
        .save()
        .on(db)
        .await?;
    assert_eq!(names(db).await?, (before.0 + 1, before.1, before.2));

    // One transaction: a child the database refuses takes the parent back out.
    let before = names(db).await?;
    let refused = Graph::create(Captain::new().set(Captain::name, "Bones"))
        .has_one(Captain::ship, Ship::new().set(Ship::name, "Hispaniola"))
        .has_many(Captain::birds, Bird::new().set(Bird::name, "Mute"))
        .save()
        .on(db)
        .await;
    assert!(matches!(refused, Err(Error::NotNullViolation(_))));
    assert_eq!(names(db).await?, before);

    // An update of the parent with an attached new child.
    let flint = Captain::find(hook.id).on(db).await?;
    Graph::update(flint.clone().change().set(Captain::name, "Hook II"))
        .has_many(
            Captain::birds,
            Bird::new()
                .set(Bird::name, "Kiwi")
                .set(Bird::color, "brown"),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Captain::find(hook.id).on(db).await?.name.as_deref(),
        Some("Hook II")
    );
    assert_eq!(hook.related(Captain::birds).count().on(db).await?, 2);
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
        eprintln!("a2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE a2f_birds",
        "DROP TABLE a2f_ships",
        "DROP TABLE a2f_captains",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
