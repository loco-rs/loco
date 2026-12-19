//! Deferred audit XC (D1859b): attributes of nested attributes (`birds_attributes: [{ parts_attributes:
//! [..] }]`), with Rails' param shape (a list, or the `{"0": {..}}` hash, at every level; `_destroy`
//! at each), saved with the owner in one transaction, errors filed with both positions.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Graph, NestedMany};

#[model(table_name = "xc_nd_captains", params)]
#[has_many(birds: Bird, foreign_key = captain_id, nested(allow_destroy, index_errors))]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

#[model(table_name = "xc_nd_birds", params)]
#[has_many(parts: Part, foreign_key = bird_id, nested(allow_destroy, index_errors))]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "xc_nd_parts", params)]
pub struct Part {
    pub id: Id<Part>,
    #[validate(presence)]
    pub name: Option<String>,
    pub bird_id: Option<Id<Bird>>,
}

async fn part_names(db: &Db) -> Vec<String> {
    Part::query()
        .order(Part::id)
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|p| p.name)
        .collect()
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    // The form as Rails sends it: hashes keyed by position, `_destroy` as a string, at both levels.
    let form: NestedMany<BirdParams> = serde_json::from_value(serde_json::json!({
        "0": {"name": "Rio", "parts_attributes": {"0": {"name": "wing"}, "1": {"name": "beak"}}},
        "1": {"name": "Zazu", "parts_attributes": [{"name": "tail"}]}
    }))
    .unwrap();
    let captain = Graph::create(Captain::new().set(Captain::name, "Deep"))
        .nested(Captain::birds, form)
        .save()
        .on(db)
        .await
        .unwrap();
    assert_eq!(part_names(db).await, ["wing", "beak", "tail"]);

    // An update at both levels, `_destroy` at the inner one.
    let rio = Bird::filter(Bird::name.eq("Rio"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    let parts = Part::filter(Part::bird_id.eq(rio.id))
        .order(Part::id)
        .all()
        .on(db)
        .await
        .unwrap();
    let form: NestedMany<BirdParams> = serde_json::from_value(serde_json::json!([{
        "id": rio.id.get(),
        "parts_attributes": [
            {"id": parts[0].id.get(), "name": "wing II"},
            {"id": parts[1].id.get(), "_destroy": "1"},
            {"name": "claw"}
        ]
    }]))
    .unwrap();
    Graph::of(&captain)
        .nested(Captain::birds, form)
        .save()
        .on(db)
        .await
        .unwrap();
    assert_eq!(part_names(db).await, ["wing II", "tail", "claw"]);

    // A grandchild that fails: the error carries both positions and nothing is written.
    let before = Part::query().count().on(db).await.unwrap();
    let bad = BirdParams::new().name("Bad").parts_attributes(vec![
        PartParams::new().name("ok"),
        PartParams::new().name(""),
    ]);
    let out = Graph::of(&captain)
        .nested(Captain::birds, vec![bad])
        .save()
        .on(db)
        .await;
    let Err(Error::Validation(errors)) = out else {
        panic!("{out:?}");
    };
    assert_eq!(
        errors.iter().collect::<Vec<_>>(),
        [("birds[0].parts[1].name", "can't be blank")]
    );
    assert_eq!(Part::query().count().on(db).await.unwrap(), before);
    assert!(!Bird::filter(Bird::name.eq("Bad"))
        .exists()
        .on(db)
        .await
        .unwrap());
}

#[tokio::test]
async fn sqlite_deep() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_nd_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
            "CREATE TABLE xc_nd_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
            "CREATE TABLE xc_nd_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, bird_id INTEGER)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_deep() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_nd_parts, xc_nd_birds, xc_nd_captains",
            "CREATE TABLE xc_nd_captains (id bigserial PRIMARY KEY, name text)",
            "CREATE TABLE xc_nd_birds (id bigserial PRIMARY KEY, name text, captain_id bigint)",
            "CREATE TABLE xc_nd_parts (id bigserial PRIMARY KEY, name text, bird_id bigint)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_nd_parts, xc_nd_birds, xc_nd_captains")
        .run()
        .on(&db)
        .await
        .unwrap();
}
