//! A statement that was polled in one database scope and is finished in another: every query it
//! sends goes to the database it started on.

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use loco_orm::prelude::*;
use loco_orm::raw;

use crate::common;

#[model(table_name = "mf_shelves")]
#[has_many(books: Book, foreign_key = shelf_id, dependent = delete, counter_cache = books_count)]
pub struct Shelf {
    pub id: Id<Shelf>,
    #[validate(presence, uniqueness)]
    pub name: String,
    #[column(default)]
    pub books_count: i64,
}

#[model(table_name = "mf_books")]
#[belongs_to(shelf: Shelf, foreign_key = shelf_id, counter_cache = books_count, touch)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Id<Shelf>,
}

type Log = Arc<Mutex<Vec<String>>>;

async fn opened(db: Db) -> (Db, Log) {
    let id = if db.dialect() == loco_orm::Dialect::Sqlite {
        "id INTEGER PRIMARY KEY"
    } else {
        "id BIGSERIAL PRIMARY KEY"
    };
    for sql in [
        format!("CREATE TABLE mf_shelves ({id}, name TEXT NOT NULL, books_count BIGINT NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE mf_books ({id}, shelf_id BIGINT NOT NULL)"),
        "INSERT INTO mf_shelves (name, books_count) VALUES ('a', 2), ('b', 0)".to_owned(),
        "INSERT INTO mf_books (shelf_id) VALUES (1), (1)".to_owned(),
    ] {
        raw::execute(&sql).run().on(&db).await.unwrap();
    }
    let log = Log::default();
    let sink = Arc::clone(&log);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    (db, log)
}

/// Polls `work` once.
async fn poll_once<T>(work: &mut Pin<Box<dyn Future<Output = T> + Send + '_>>) -> Option<T> {
    std::future::poll_fn(|_| {
        let mut nobody = Context::from_waker(Waker::noop());
        Poll::Ready(match work.as_mut().poll(&mut nobody) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        })
    })
    .await
}

/// Starts what `make` gives in the scope of `a`, finishes it in that of `b`, and checks that `b` saw
/// no statement.
async fn stays<F, T>(name: &str, a: &(Db, Log), b: &(Db, Log), make: impl FnOnce() -> F)
where
    F: IntoFuture<Output = loco_orm::Result<T>>,
    F::IntoFuture: Send,
{
    b.1.lock().unwrap().clear();
    a.1.lock().unwrap().clear();
    let mut work: Pin<Box<dyn Future<Output = loco_orm::Result<T>> + Send + '_>> =
        Box::pin(make().into_future());
    let done = a.0.scope(poll_once(&mut work)).await;
    let out = match done {
        Some(out) => out,
        None => b.0.scope(async { work.await }).await,
    };
    out.unwrap_or_else(|error| panic!("{name}: {error}"));
    let strays = b.1.lock().unwrap().clone();
    assert!(
        strays.is_empty(),
        "{name} sent to the other database: {strays:#?}"
    );
    assert!(!a.1.lock().unwrap().is_empty(), "{name}");
}

async fn every_statement_stays(a: (Db, Log), b: (Db, Log)) {
    let shelf = Shelf::find(1).on(&a.0).await.unwrap();
    stays("find", &a, &b, || Shelf::find(1)).await;
    stays("includes", &a, &b, || {
        Shelf::query().includes(Shelf::books).all()
    })
    .await;
    stays("create", &a, &b, || {
        Shelf::new().set(Shelf::name, "c").create()
    })
    .await;
    stays("create with a count", &a, &b, || {
        Book::new().set(Book::shelf_id, shelf.id).create()
    })
    .await;
    stays("update", &a, &b, || {
        shelf.clone().change().set(Shelf::name, "d").update()
    })
    .await;
    stays("find_or_create_by", &a, &b, || {
        Shelf::query().find_or_create_by(Shelf::name.eq("e"), Shelf::new().set(Shelf::name, "e"))
    })
    .await;
    stays("graph", &a, &b, || {
        loco_orm::Graph::create(Shelf::new().set(Shelf::name, "f"))
            .has_many(Shelf::books, Book::new())
            .save()
    })
    .await;
    let books = shelf.assoc(Shelf::books);
    stays("association", &a, &b, || books.clear()).await;
    stays("find_each", &a, &b, || {
        Shelf::query()
            .batch_size(1)
            .find_in_batches(async |_rows| Ok(()))
    })
    .await;
    stays("transaction", &a, &b, || {
        loco_orm::transaction(async |_| {
            Shelf::count().await?;
            Book::count().await
        })
    })
    .await;
    stays("destroy", &a, &b, || shelf.destroy()).await;
}

#[tokio::test]
async fn a_statement_stays_on_its_sqlite_database() {
    let memory = async || opened(Db::connect("sqlite::memory:").await.unwrap()).await;
    every_statement_stays(memory().await, memory().await).await;
}

#[tokio::test]
async fn a_statement_stays_on_its_pg_database() {
    let (Some(a), Some(b)) = (common::pg("mf_a").await, common::pg("mf_b").await) else {
        return;
    };
    every_statement_stays(opened(a).await, opened(b).await).await;
}
