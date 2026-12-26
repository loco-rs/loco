//! PostgreSQL gets a limit as a number, which lets it keep one plan. Few different ones, as each
//! makes a prepared statement, and everything the application sees still has the bind.
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

use super::support::{run, statements, targets};

#[model(table_name = "limited_books")]
pub struct Book {
    pub id: Id<Book>,
    pub pages: i64,
}

async fn books(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE limited_books (id {id}, pages BIGINT NOT NULL)"),
        )
        .await;
        for pages in 1..=60 {
            let book = Book::new().set(Book::pages, pages);
            book.create().on(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

/// The statements on `limited_books` the server has prepared, and how often it made a plan for one
/// set of values.
async fn prepared(db: &Db) -> Vec<(String, i64)> {
    raw::query::<(String, i64)>(
        "SELECT statement, custom_plans FROM pg_prepared_statements \
         WHERE statement LIKE 'SELECT \"limited_books%' ORDER BY prepare_time",
    )
    .all()
    .on(db)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_limit_is_sent_as_a_number_and_reported_as_a_bind() {
    for db in books("own_limited").await {
        let log = statements(&db);
        for _ in 0..12 {
            let found = Book::query().order(Book::id).limit(5).all().on(&db).await;
            assert_eq!(found.unwrap().len(), 5);
        }
        let reported = log.all();
        assert!(!reported.is_empty());
        for sql in &reported {
            assert!(!sql.contains("LIMIT 5"), "{sql}");
        }
        if db.dialect() == Dialect::Postgres {
            let sent = prepared(&db).await;
            assert_eq!(sent.len(), 1, "{sent:?}");
            assert!(sent[0].0.ends_with(" LIMIT 5"), "{sent:?}");
            assert_eq!(sent[0].1, 0, "planned again: {sent:?}");
        }
    }
}

#[tokio::test]
async fn every_limit_finds_its_rows_and_few_are_written() {
    for db in books("own_limited_many").await {
        for limit in 0..=60_u64 {
            let read = Book::filter(Book::pages.gt(0)).order(Book::id);
            let found = read.clone().limit(limit).all().on(&db).await.unwrap();
            assert_eq!(found.len() as u64, limit);
            let page = read.limit(limit).offset(50).all().on(&db).await.unwrap();
            assert_eq!(page.len() as u64, limit.min(10));
        }
        if db.dialect() == Dialect::Postgres {
            // At most sixteen with a number, one with a bind, and one for all the pages.
            let sent = prepared(&db).await;
            assert!(sent.len() <= 18, "{}: {sent:?}", sent.len());
            let pages: Vec<_> = (sent.iter().filter(|(sql, _)| sql.contains("OFFSET"))).collect();
            assert_eq!(pages.len(), 1, "{pages:?}");
        }
    }
}

/// The value of the limit is also the one compared with, which may be sent once for both.
#[tokio::test]
async fn a_limit_equal_to_another_value() {
    for db in books("own_limited_equal").await {
        for n in [1_i64, 7, 7, 30] {
            let found = Book::filter(Book::pages.gt(n))
                .order(Book::id)
                .limit(n.unsigned_abs())
                .all()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(found.len(), usize::try_from(n).unwrap());
            assert_eq!(found[0].pages, n + 1);
        }
    }
}

#[tokio::test]
async fn a_limit_in_written_sql() {
    for db in books("own_limited_raw").await {
        if db.dialect() != Dialect::Postgres {
            continue;
        }
        let ids = |sql: &'static str| raw::query::<(i64,)>(sql);
        let shared = ids("SELECT id FROM limited_books WHERE pages > $1 ORDER BY id LIMIT $1");
        assert_eq!(shared.bind(9_i64).all().on(&db).await.unwrap().len(), 9);
        let null = ids("SELECT id FROM limited_books LIMIT $1").bind_null::<i64>();
        assert_eq!(null.all().on(&db).await.unwrap().len(), 60);
        let negative = ids("SELECT id FROM limited_books LIMIT $1").bind(-1_i64);
        let refused = negative.all().on(&db).await.unwrap_err().to_string();
        assert!(refused.contains("LIMIT must not be negative"), "{refused}");
    }
}
