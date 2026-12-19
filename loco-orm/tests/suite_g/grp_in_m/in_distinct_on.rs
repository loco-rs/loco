//! D786: typed `DISTINCT ON` (PostgreSQL), `Unsupported` on SQLite.
#![allow(dead_code)]
use loco_orm::prelude::*;
use loco_orm::{raw, Db};

#[model(table_name = "don_posts")]
pub struct DonPost {
    pub id: Id<DonPost>,
    pub author: i32,
    pub score: i32,
}

async fn setup(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS don_posts")
        .run()
        .on(db)
        .await
        .unwrap();
    let pk = if db.dialect() == loco_orm::error::Dialect::Postgres {
        "bigserial primary key"
    } else {
        "integer primary key"
    };
    raw::execute(&format!(
        "CREATE TABLE don_posts (id {pk}, author integer not null, score integer not null)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    raw::execute("INSERT INTO don_posts (author, score) VALUES (1,5),(1,9),(2,3),(2,1)")
        .run()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn postgres_distinct_on() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    setup(&db).await;
    // No order: the distinct_on column is prepended.
    let rows = DonPost::query()
        .distinct_on(DonPost::author)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.iter().map(|r| r.author).collect::<Vec<_>>(), [1, 2]);
    // Order not starting with it: prepended, then score DESC picks the best per author.
    let rows = DonPost::query()
        .distinct_on(DonPost::author)
        .order(DonPost::score.desc())
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.iter().map(|r| r.score).collect::<Vec<_>>(), [9, 3]);
    // Already leading: left alone (descending author).
    let rows = DonPost::query()
        .distinct_on(DonPost::author)
        .order((DonPost::author.desc(), DonPost::score.asc()))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.iter().map(|r| r.score).collect::<Vec<_>>(), [1, 5]);
    raw::execute("DROP TABLE don_posts")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_is_unsupported() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    setup(&db).await;
    let err = DonPost::query()
        .distinct_on(DonPost::author)
        .all()
        .on(&db)
        .await
        .unwrap_err();
    assert!(
        matches!(err, loco_orm::error::Error::Unsupported { .. }),
        "{err:?}"
    );
}
