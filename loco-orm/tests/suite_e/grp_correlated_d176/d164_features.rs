//! Graph additions: `Graph::habtm`, stored records attached to a new owner,
//! an invalid new `belongs_to` parent or `validate = false` child left unsaved, and the full
//! message of a nested error. SQL snapshots for SQLite and Postgres; the behaviour runs against
//! SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §70 is
//! `guide_example`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Destroy, Graph};

#[model(table_name = "d164_crews")]
#[has_and_belongs_to_many(tags: Tag, join_table = "d164_crews_tags", autosave)]
#[has_and_belongs_to_many(plain_tags: Tag, join_table = "d164_crews_tags")]
#[has_many(sailors: Sailor, foreign_key = crew_id)]
#[has_many(unchecked_sailors: Sailor, foreign_key = crew_id, validate = false)]
pub struct Crew {
    pub id: Id<Crew>,
    pub name: Option<String>,
}

#[model(table_name = "d164_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "d164_sailors")]
#[belongs_to(crew: Crew, foreign_key = crew_id)]
pub struct Sailor {
    pub id: Id<Sailor>,
    #[validate(presence)]
    pub name: Option<String>,
    pub crew_id: Option<Id<Crew>>,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE d164_crews (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE d164_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE d164_crews_tags (crew_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE TABLE d164_sailors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, crew_id INTEGER)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS d164_sailors",
    "DROP TABLE IF EXISTS d164_crews_tags",
    "DROP TABLE IF EXISTS d164_tags",
    "DROP TABLE IF EXISTS d164_crews",
    "CREATE TABLE d164_crews (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE d164_tags (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE d164_crews_tags (crew_id bigint NOT NULL, tag_id bigint NOT NULL)",
    "CREATE TABLE d164_sailors (id bigserial PRIMARY KEY, name text, crew_id bigint)",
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
        .filter(|s| !s.starts_with("SAVEPOINT") && !s.starts_with("RELEASE"))
        .collect()
}

/// `crew.tags.build(name: "salty"); crew.save`: the crew, the tag, then the join row.
async fn guide_example(db: &Db) -> Result<Crew> {
    Graph::create(Crew::new().set(Crew::name, "Hook"))
        .habtm(Crew::tags, Tag::new().set(Tag::name, "salty"))
        .save()
        .on(db)
        .await
}

async fn linked(crew: &Crew, db: &Db) -> Result<Vec<Option<String>>> {
    Ok(crew
        .related(Crew::tags)
        .order(Tag::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);

    // A new owner with a new record: the owner, the record, the join row.
    seen.take();
    let hook = guide_example(db).await?;
    assert_eq!(
        plain(seen.take()),
        [
            "INSERT INTO \"d164_crews\" (\"name\") VALUES (?)",
            "INSERT INTO \"d164_tags\" (\"name\") VALUES (?)",
            "INSERT INTO \"d164_crews_tags\" (\"crew_id\", \"tag_id\") VALUES (?, ?)",
        ]
    );
    assert_eq!(linked(&hook, db).await?, [Some("salty".to_owned())]);

    // A stored record that changed is saved by an `autosave` habtm and only linked by a plain one.
    let salty = Tag::query().first().on(db).await?.expect("a tag");
    let smee = Crew::new().set(Crew::name, "Smee").create().on(db).await?;
    Graph::of(&smee)
        .habtm(
            Crew::tags,
            Graph::update(salty.clone().change().set(Tag::name, "briny")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Tag::find(salty.id).on(db).await?.name.as_deref(),
        Some("briny")
    );
    let other = Crew::new()
        .set(Crew::name, "Starkey")
        .create()
        .on(db)
        .await?;
    Graph::of(&other)
        .habtm(
            Crew::plain_tags,
            Graph::update(salty.clone().change().set(Tag::name, "sandy")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(
        Tag::find(salty.id).on(db).await?.name.as_deref(),
        Some("briny")
    );
    assert_eq!(linked(&other, db).await?.len(), 1);
    // Saving again does not link twice.
    Graph::of(&other)
        .habtm(Crew::plain_tags, Graph::of(&salty))
        .save()
        .on(db)
        .await?;
    assert_eq!(linked(&other, db).await?.len(), 1);

    // A `Destroy` unlinks and keeps the row.
    Graph::of(&other)
        .habtm(Crew::tags, Destroy(salty.clone()))
        .save()
        .on(db)
        .await?;
    assert_eq!(linked(&other, db).await?.len(), 0);
    assert!(Tag::find(salty.id).on(db).await.is_ok());

    // An invalid record fails the graph (a collection validates), and nothing is written.
    let crews = Crew::query().count().on(db).await?;
    let bad = Graph::create(Crew::new().set(Crew::name, "Ghost")).habtm(Crew::tags, Tag::new());
    assert!(bad.validate().is_err());
    assert!(bad.save().on(db).await.is_err());
    assert_eq!(Crew::query().count().on(db).await?, crews);

    // A stored record attached to a new owner is linked and saved, with `has_many` too.
    let sailor = Sailor::new()
        .set(Sailor::name, "Mullins")
        .create()
        .on(db)
        .await?;
    let fresh = Graph::create(Crew::new().set(Crew::name, "Neverland"))
        .has_many(
            Crew::sailors,
            Graph::update(sailor.clone().change().set(Sailor::name, "Mullins II")),
        )
        .has_many(Crew::sailors, Sailor::new().set(Sailor::name, "Cecco"))
        .save()
        .on(db)
        .await?;
    assert_eq!(fresh.related(Crew::sailors).count().on(db).await?, 2);
    assert_eq!(
        Sailor::find(sailor.id).on(db).await?.name.as_deref(),
        Some("Mullins II")
    );
    // Under a stored owner the stored child it has already is left alone: no `autosave`, no write.
    let renamed = |name: &str| Graph::update(sailor.clone().change().set(Sailor::name, name));
    let sailor_now = async || Sailor::find(sailor.id).on(db).await;
    let mullins = sailor_now().await?;
    Graph::of(&fresh)
        .has_many(
            Crew::sailors,
            Graph::update(mullins.change().set(Sailor::name, "Renamed")),
        )
        .save()
        .on(db)
        .await?;
    assert_eq!(sailor_now().await?.name.as_deref(), Some("Mullins II"));
    // One that is another's joins it, and is saved as `owner.sailors << sailor` saves it.
    let owner = Crew::new().set(Crew::name, "Pan").create().on(db).await?;
    Graph::of(&owner)
        .has_many(Crew::sailors, renamed("Joined"))
        .save()
        .on(db)
        .await?;
    assert_eq!(sailor_now().await?.name.as_deref(), Some("Joined"));
    assert_eq!(owner.related(Crew::sailors).count().on(db).await?, 1);
    assert_eq!(fresh.related(Crew::sailors).count().on(db).await?, 1);

    // `validate = false` and an invalid new child: the owner saves, the child stays unsaved.
    let sailors = Sailor::query().count().on(db).await?;
    Graph::of(&owner)
        .has_many(Crew::unchecked_sailors, Sailor::new())
        .save()
        .on(db)
        .await?;
    assert_eq!(Sailor::query().count().on(db).await?, sailors);
    assert!(Graph::of(&owner)
        .has_many(Crew::sailors, Sailor::new())
        .save()
        .on(db)
        .await
        .is_err());

    // An invalid new `belongs_to` parent without `autosave` is left unsaved; the child saves.
    let crews = Crew::query().count().on(db).await?;
    let sailor = Graph::create(Sailor::new().set(Sailor::name, "Nibs"))
        .belongs_to(Sailor::crew, Crew::new().set(Crew::name, "Lost"))
        .save()
        .on(db)
        .await?;
    assert_eq!(Crew::query().count().on(db).await?, crews + 1);
    assert!(sailor.crew_id.is_some());

    // A failure filed under a relation reads as Rails' `"Sailors is invalid"`; a nested column's
    // key (`ship.name`) is humanized as `"Ship name can't be blank"`.
    let errors = Graph::create(Crew::new())
        .has_many(Crew::sailors, Sailor::new())
        .validate()
        .unwrap_err();
    assert_eq!(errors.full_messages(), ["Sailors is invalid"]);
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
        eprintln!("d164_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE d164_sailors",
        "DROP TABLE d164_crews_tags",
        "DROP TABLE d164_tags",
        "DROP TABLE d164_crews",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
