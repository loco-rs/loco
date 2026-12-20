//! `find_each` / `find_in_batches` with loaded relations (D1841): Rails `Document.includes(:reviews)
//! .find_each(batch_size: 2)` hands over records whose association is preloaded, one preload per batch.
//! Here the closure receives the loaded value (`includes(..)`, `eager_load(..)`); with nothing loaded it is the
//! plain model as before. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_fe_docs")]
#[has_many(reviews: Review)]
#[belongs_to(owner: Owner)]
pub struct Doc {
    pub id: Id<Doc>,
    pub owner_id: Option<Id<Owner>>,
    pub title: String,
    pub published: bool,
}

#[model(table_name = "xi_fe_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "xi_fe_reviews")]
#[belongs_to(doc: Doc)]
pub struct Review {
    pub id: Id<Review>,
    pub doc_id: Id<Doc>,
    pub score: i32,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Owner::new().set(Owner::name, "Ann").create().on(db).await?;
    for (title, published, scores) in [
        ("a", true, vec![1, 2]),
        ("b", false, vec![]),
        ("c", true, vec![3]),
        ("d", true, vec![4, 5, 6]),
        ("e", false, vec![7]),
    ] {
        let doc = Doc::new()
            .set(Doc::title, title)
            .set(Doc::published, published)
            .set(
                Doc::owner_id,
                if title == "c" { None } else { Some(ann.id) },
            )
            .create()
            .on(db)
            .await?;
        for s in scores {
            Review::new()
                .set(Review::doc_id, doc.id)
                .set(Review::score, s)
                .create()
                .on(db)
                .await?;
        }
    }
    let statements = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = statements.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));

    // find_each over a preload: every row arrives with its reviews, batch by batch, in key order.
    let seen = Mutex::new(Vec::new());
    let n = Doc::query()
        .includes(Doc::reviews)
        .batch_size(2)
        .find_each(async |doc| {
            seen.lock()
                .unwrap()
                .push((doc.title.clone(), doc.reviews().len()));
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(n, 5);
    assert_eq!(
        seen.into_inner().unwrap(),
        [
            ("a".to_owned(), 2),
            ("b".to_owned(), 0),
            ("c".to_owned(), 1),
            ("d".to_owned(), 3),
            ("e".to_owned(), 1)
        ]
    );
    // Three batches of at most two rows, one review read each: no read per row.
    let reads = statements
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.contains("xi_fe_reviews"))
        .count();
    assert_eq!(reads, 3, "{:?}", statements.lock().unwrap());

    // find_in_batches with a condition and two loads.
    let batches = Mutex::new(Vec::new());
    Doc::filter(Doc::published.eq(true))
        .includes(Doc::reviews)
        .includes(Doc::owner)
        .batch_size(2)
        .find_in_batches(async |batch| {
            batches.lock().unwrap().push(
                batch
                    .iter()
                    .map(|d| {
                        (
                            d.title.clone(),
                            d.reviews().iter().map(|r| r.score).sum::<i32>(),
                            d.owner().map(|o| o.name.clone()),
                        )
                    })
                    .collect::<Vec<_>>(),
            );
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(
        batches.into_inner().unwrap(),
        [
            vec![
                ("a".to_owned(), 3, Some("Ann".to_owned())),
                ("c".to_owned(), 3, None)
            ],
            vec![("d".to_owned(), 15, Some("Ann".to_owned()))],
        ]
    );

    // A joined load (`eager_load`) is read for each batch through the batch's relation.
    let eager = Mutex::new(Vec::new());
    Doc::query()
        .eager_load(Doc::reviews)
        .batch_size(2)
        .find_each(async |doc| {
            eager
                .lock()
                .unwrap()
                .push((doc.title.clone(), doc.reviews().len()));
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(
        eager.into_inner().unwrap(),
        [
            ("a".to_owned(), 2),
            ("b".to_owned(), 0),
            ("c".to_owned(), 1),
            ("d".to_owned(), 3),
            ("e".to_owned(), 1)
        ]
    );

    // Nothing loaded: the plain model.
    let plain = Mutex::new(Vec::new());
    Doc::query()
        .batch_size(4)
        .find_each(async |doc: Doc| {
            plain.lock().unwrap().push(doc.title);
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(plain.into_inner().unwrap(), ["a", "b", "c", "d", "e"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(run(
        &db,
        &[
            "CREATE TABLE xi_fe_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_fe_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER, title TEXT NOT NULL, published BOOLEAN NOT NULL)",
            "CREATE TABLE xi_fe_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, doc_id INTEGER NOT NULL, score INTEGER NOT NULL)",
        ],
    ))
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_find_each_includes: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_fe_reviews",
            "DROP TABLE IF EXISTS xi_fe_docs",
            "DROP TABLE IF EXISTS xi_fe_owners",
            "CREATE TABLE xi_fe_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_fe_docs (id bigserial PRIMARY KEY, owner_id bigint, title text NOT NULL, published boolean NOT NULL)",
            "CREATE TABLE xi_fe_reviews (id bigserial PRIMARY KEY, doc_id bigint NOT NULL, score integer NOT NULL)",
        ],
    ))
    .await?;
    for table in ["xi_fe_reviews", "xi_fe_docs", "xi_fe_owners"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
