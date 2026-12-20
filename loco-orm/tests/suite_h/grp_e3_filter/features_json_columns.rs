//! Feature `json_columns` (KPI 7): a `Json<T>` column holds a typed document. It
//! round-trips through create, find and update on both databases; PostgreSQL also
//! filters by containment and SQLite says it cannot. Guide: `basics.md` §15.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub tags: Vec<String>,
    pub limit: Option<i64>,
    pub nested: Nested,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nested {
    pub ratio: f64,
    pub label: String,
}

#[model(table_name = "fjc_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub name: String,
    pub settings: Json<Settings>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE fjc_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, settings TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS fjc_profiles",
    "CREATE TABLE fjc_profiles (id bigserial PRIMARY KEY, name text NOT NULL, settings jsonb NOT NULL)",
];

fn dark() -> Settings {
    Settings {
        theme: "dark \u{1f319} \"quoted\"".to_owned(),
        tags: vec!["a".to_owned(), "b".to_owned()],
        limit: Some(10),
        nested: Nested {
            ratio: 0.25,
            label: "x".to_owned(),
        },
    }
}

async fn every_check(db: &Db, postgres: bool) -> Result<()> {
    let created = Profile::new()
        .set(Profile::name, "ann")
        .set(Profile::settings, Json(dark()))
        .create()
        .on(db)
        .await?;
    assert_eq!(created.settings.0, dark());
    // Read back from the table: the document decodes into the same typed value.
    let found = Profile::find(created.id).on(db).await?;
    assert_eq!(found.settings.0, dark());

    // Update replaces the whole document; a `None` inside it survives the round trip.
    let mut light = dark();
    "light".clone_into(&mut light.theme);
    light.limit = None;
    light.tags.clear();
    let updated = found
        .change()
        .set(Profile::settings, Json(light.clone()))
        .update()
        .on(db)
        .await?;
    assert_eq!(updated.settings.0, light);
    assert_eq!(Profile::find(created.id).on(db).await?.settings.0, light);

    let bob = Profile::new()
        .set(Profile::name, "bob")
        .set(Profile::settings, Json(dark()))
        .create()
        .on(db)
        .await?;
    let all = Profile::query().order(Profile::id).all().on(db).await?;
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].settings.0.theme, "light");
    assert_eq!(all[1].id, bob.id);

    if postgres {
        // jsonb containment finds the row whose document holds the whole fragment.
        let fragment = Json(dark());
        let hits = Profile::filter(Profile::settings.contains(fragment))
            .select(Profile::name)
            .all()
            .on(db)
            .await?;
        assert_eq!(hits, ["bob"]);
    } else {
        let err = Profile::filter(Profile::settings.contains(Json(dark())))
            .count()
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    }
    Ok(())
}

#[tokio::test]
async fn json_documents_round_trip_typed() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db, false).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db, true).await?;
        raw::execute("DROP TABLE fjc_profiles")
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
