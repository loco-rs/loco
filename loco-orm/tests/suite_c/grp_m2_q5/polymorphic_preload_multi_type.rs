//! `join_model_test.rb` `test_preload_polymorph_many_types` and `test_preload_nil_polymorphic_belongs_to`:
//! one preload of a `morph_to` reads every target model the rows name (one statement per model, none
//! more when the accessor is read), and a row with no taggable preloads without raising.
#![allow(dead_code, clippy::unwrap_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect, StatementEvent};

use super::common;

#[model(table_name = "pm_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "pm_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

#[model(table_name = "pm_taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    #[polymorphic(Post, Item)]
    pub taggable: Option<Taggable>,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Postgres => vec![
            "CREATE TABLE pm_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
            "CREATE TABLE pm_items (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE pm_taggings (id bigserial PRIMARY KEY, taggable_type text, taggable_id bigint)",
        ],
        _ => vec![
            "CREATE TABLE pm_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
            "CREATE TABLE pm_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE pm_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, taggable_type TEXT, taggable_id INTEGER)",
        ],
    }
}

fn sink(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let out = Arc::clone(&seen);
    db.on_statement(move |event: &StatementEvent<'_>| {
        if !event.is_transaction_control() {
            out.lock().unwrap().push(event.sql().to_string());
        }
    });
    seen
}

#[tokio::test]
async fn preload_of_many_types_and_of_a_nil_taggable() {
    for db in common::dbs("pm_multi").await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
        }
        let welcome = Post::new()
            .set(Post::title, "welcome")
            .create()
            .on(&db)
            .await
            .unwrap();
        let dvd = Item::new()
            .set(Item::name, "dvd")
            .create()
            .on(&db)
            .await
            .unwrap();
        Tagging::new()
            .set(Tagging::taggable, Some(Taggable::from(welcome.id)))
            .create()
            .on(&db)
            .await
            .unwrap();
        Tagging::new()
            .set(Tagging::taggable, Some(Taggable::from(dvd.id)))
            .create()
            .on(&db)
            .await
            .unwrap();

        // test_preload_polymorph_many_types: the taggings, then one read per target model.
        let seen = sink(&db);
        let taggings = Tagging::query()
            .includes(Tagging::taggable)
            .order(Tagging::id)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(seen.lock().unwrap().len(), 3, "{:?}", seen.lock().unwrap());
        seen.lock().unwrap().clear();
        let shown: Vec<String> = taggings
            .iter()
            .map(|t| format!("{:?}", t.taggable()))
            .collect();
        assert!(
            seen.lock().unwrap().is_empty(),
            "reading the preload sent SQL"
        );
        assert!(shown[0].contains("welcome"), "{shown:?}");
        assert!(shown[1].contains("dvd"), "{shown:?}");

        // test_preload_nil_polymorphic_belongs_to: a row with no taggable preloads without raising.
        raw::execute("INSERT INTO pm_taggings (taggable_type, taggable_id) VALUES (NULL, NULL)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let all = Tagging::query()
            .includes(Tagging::taggable)
            .filter(Tagging::id.gt(taggings[1].id))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(all.len(), 1);
    }
}
