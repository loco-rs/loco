//! `insert_all_test.rb`, the five `*_logs_message_including_model_name` rows (D3021): the statement
//! of `insert`, `insert_all`, `upsert` and `upsert_all` is named for the model and the verb
//! (`Book Insert`, `Book Bulk Insert`, `Book Upsert`, `Book Bulk Upsert`) in the statement event,
//! as Rails' log line `Book Bulk Insert (0.1ms) INSERT ...` shows it.
use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use std::sync::{Arc, Mutex};

const FIXTURES: &[&str] = &["books"];

/// A model with another name over `books` (`Class.new(Book) { def self.name = "AnonymousBook" }`).
#[model(table_name = "books")]
pub struct AnonymousBook {
    pub id: Id<AnonymousBook, i32>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
}

/// What `capture_log_output` sees: the name of every statement a block sent, one per line.
fn names_seen(db: &loco_orm::Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |e| {
        if let Some(name) = e.name() {
            log.lock().unwrap().push(name);
        }
    });
    seen
}

fn logged(seen: &Arc<Mutex<Vec<String>>>) -> String {
    seen.lock().unwrap().join("\n")
}

#[tokio::test]
async fn insert_all__test_insert_logs_message_including_model_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = names_seen(cx.db());
    Book::insert_all([Book::new()
        .set(Book::name, "Rework")
        .set(Book::author_id, 1)])
    .insert()
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_match("L325", &logged(&seen), "Book Insert");
}

#[tokio::test]
async fn insert_all__test_insert_logs_message_including_model_name_from_anonymous_class() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = names_seen(cx.db());
    AnonymousBook::insert_all([AnonymousBook::new()
        .set(AnonymousBook::name, "Rework")
        .set(AnonymousBook::author_id, 1)])
    .insert()
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_match("L340", &logged(&seen), "AnonymousBook Insert");
}

#[tokio::test]
async fn insert_all__test_insert_all_logs_message_including_model_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = names_seen(cx.db());
    Book::insert_all([
        Book::new()
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
        Book::new()
            .set(Book::name, "Renote")
            .set(Book::author_id, 1),
    ])
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_match("L349", &logged(&seen), "Book Bulk Insert");
}

#[tokio::test]
async fn insert_all__test_upsert_logs_message_including_model_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = names_seen(cx.db());
    Book::upsert(
        Book::new()
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
    )
    .on_conflict(Book::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_match("L397", &logged(&seen), "Book Upsert");
}

#[tokio::test]
async fn insert_all__test_upsert_all_logs_message_including_model_name() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = names_seen(cx.db());
    Book::upsert_all([
        Book::new()
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
        Book::new()
            .set(Book::name, "Renote")
            .set(Book::author_id, 1),
    ])
    .on_conflict(Book::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_match("L424", &logged(&seen), "Book Bulk Upsert");
}
