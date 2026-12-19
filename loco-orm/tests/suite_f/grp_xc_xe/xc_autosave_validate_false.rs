//! `has_many .., autosave: true, validate: false` inserts a new child without its rules (Rails
//! `association.insert_record(record, false)` in `save_collection_association`); without `autosave` a new invalid
//! child is left unsaved (D2205). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Graph;

#[model(table_name = "xc_av_captains")]
#[has_many(lax_birds: Bird, foreign_key = captain_id, autosave, validate = false)]
#[has_many(quiet_birds: Bird, foreign_key = captain_id, validate = false)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: String,
}

#[model(table_name = "xc_av_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    Graph::create(Captain::new().set(Captain::name, "a"))
        .has_many(Captain::lax_birds, Bird::new().set(Bird::name, ""))
        .save()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Bird::query().count().on(db).await.unwrap(),
        1,
        "autosave + validate: false writes the invalid child"
    );
    Graph::create(Captain::new().set(Captain::name, "b"))
        .has_many(Captain::quiet_birds, Bird::new().set(Bird::name, ""))
        .save()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Bird::query().count().on(db).await.unwrap(),
        1,
        "without autosave the invalid child is left unsaved"
    );
}

#[tokio::test]
async fn sqlite_autosave_validate_false() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &[
            "CREATE TABLE xc_av_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_av_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_autosave_validate_false() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_av_birds, xc_av_captains",
            "CREATE TABLE xc_av_captains (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_av_birds (id bigserial PRIMARY KEY, name text, captain_id bigint)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_av_birds, xc_av_captains")
        .run()
        .on(&db)
        .await
        .unwrap();
}
