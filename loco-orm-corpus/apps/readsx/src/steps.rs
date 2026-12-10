//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::expr::upper;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book};

/// Unused: every step runs on both dialects. `main` records the dialect here.
pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
    ("R04", |db| Box::pin(r04(db))),
    ("R05", |db| Box::pin(r05(db))),
    ("R06", |db| Box::pin(r06(db))),
    ("R07", |db| Box::pin(r07(db))),
];

/// R01 computed columns read back.
async fn r01(db: &Db) -> Value {
    let rows: Vec<(String, i32, String)> = Book::query()
        .order_by(Book::id.asc())
        .limit(4)
        .select((Book::title, Book::pages * 2, upper(Book::title)))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// R02 pluck over a join, qualified names.
async fn r02(db: &Db) -> Value {
    let rows: Vec<(String, String)> = Book::query()
        .join(Book::author)
        .filter(Author::country.eq("us"))
        .order_by(Book::id.asc())
        .select((Author::name, Book::title))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// R03 pick.
async fn r03(db: &Db) -> Value {
    let one: Option<String> = Book::filter(Book::genre.eq("sci"))
        .order_by(Book::id.asc())
        .select(Book::title)
        .first(db)
        .await
        .unwrap();
    let two: Option<(String, i32)> = Book::query()
        .order_by(Book::pages.desc())
        .select((Book::title, Book::pages))
        .first(db)
        .await
        .unwrap();
    let none: Option<String> = Book::filter(Book::genre.eq("cooking"))
        .select(Book::title)
        .first(db)
        .await
        .unwrap();
    json!({"one": one, "two": two, "none": none})
}

/// R04 ids over a join: duplicated, then distinct.
async fn r04(db: &Db) -> Value {
    let dup: Vec<i64> = Author::query()
        .join(Author::books)
        .order_by(Author::id.asc())
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.into_inner())
        .collect();
    let distinct: Vec<i64> = Author::query()
        .join(Author::books)
        .distinct()
        .order_by(Author::id.asc())
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.into_inner())
        .collect();
    json!({"joined": dup, "distinct": distinct})
}

/// R05 distinct pluck.
async fn r05(db: &Db) -> Value {
    let genres: Vec<String> = Book::query()
        .distinct()
        .order_by(Book::genre.asc())
        .select(Book::genre)
        .all(db)
        .await
        .unwrap();
    let pairs: Vec<(i64, String)> = Book::query()
        .distinct()
        .order_by((Book::author_id.asc(), Book::genre.asc()))
        .select((Book::author_id, Book::genre))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(a, g): (Id<Author>, String)| (a.into_inner(), g))
        .collect();
    json!({"genres": genres, "author_genres": pairs})
}

/// R06 an inline async read equals the foreground read.
async fn r06(db: &Db) -> Value {
    let sync: Vec<String> = Book::query()
        .order_by(Book::id.asc())
        .select(Book::title)
        .all(db)
        .await
        .unwrap();
    let mut loading = Book::query()
        .order_by(Book::id.asc())
        .select(Book::title)
        .load_async(db)
        .unwrap();
    let async_rows = loading.get().await.unwrap().clone();
    json!({"equal": async_rows == sync, "count": async_rows.len()})
}

/// R07 select and count.
async fn r07(db: &Db) -> Value {
    let all = Book::query().count(db).await.unwrap();
    let genres = Book::query()
        .select(count_distinct(Book::genre))
        .one::<i64, _>(db)
        .await
        .unwrap();
    let plain = Book::query().select(count()).one::<i64, _>(db).await.unwrap();
    json!({"count": all, "count_distinct_genre": genres, "count_star": plain})
}
