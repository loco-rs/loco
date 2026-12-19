//! Statement names of the bulk writes (XK, D3021): `insert` is `Book Insert`, `insert_all`
//! `Book Bulk Insert`, `upsert` `Book Upsert`, `upsert_all` `Book Bulk Upsert`, as Rails'
//! `payload[:name]`. Runs on SQLite always and PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xk_names_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
}

fn seen(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |e| {
        if let Some(name) = e.name() {
            log.lock().unwrap().push(name);
        }
    });
    seen
}

async fn names(db: &Db) {
    let seen = seen(db);
    db.transaction(async |tx| {
        Book::insert_all([Book::new().set(Book::name, "a")])
            .insert()
            .run()
            .on(tx)
            .await?;
        Book::insert_all([
            Book::new().set(Book::name, "b"),
            Book::new().set(Book::name, "c"),
        ])
        .run()
        .on(tx)
        .await?;
        Book::upsert(Book::new().set(Book::id, Id::new(1)).set(Book::name, "d"))
            .on_conflict(Book::id)
            .update_all_columns()
            .run()
            .on(tx)
            .await?;
        Book::upsert_all([
            Book::new().set(Book::id, Id::new(2)).set(Book::name, "e"),
            Book::new().set(Book::id, Id::new(3)).set(Book::name, "f"),
        ])
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(tx)
        .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let got: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|n| n.starts_with("Book "))
        .cloned()
        .collect();
    assert_eq!(
        got,
        [
            "Book Insert",
            "Book Bulk Insert",
            "Book Upsert",
            "Book Bulk Upsert"
        ]
    );
}

#[tokio::test]
async fn bulk_write_statement_names() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE xk_names_books (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    names(&db).await;
    if let Ok(url) = crate::common::pg_url() {
        let db = Db::connect(&url).await.unwrap();
        raw::execute("DROP TABLE IF EXISTS xk_names_books")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("CREATE TABLE xk_names_books (id bigserial PRIMARY KEY, name text NOT NULL)")
            .run()
            .on(&db)
            .await
            .unwrap();
        names(&db).await;
    }
}
