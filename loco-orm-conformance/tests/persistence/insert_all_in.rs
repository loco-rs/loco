//! `insert_all_test.rb`: the `*_without_unpersisted_records_has_no_deprecation` rows.
//!
//! A bulk write through `author.assoc(books).collection()` answers `Written`, whose `deprecation` is what
//! Rails' deprecator would report: nothing when the target holds no unsaved record.
//!
//! - `author.books.insert_all(rows)` / `.insert(row)` skip duplicates: `insert_all(rows).on_conflict_ignore()`.
//! - `author.books.insert_all!(rows)` is `insert_all(rows)`.
//! - `author.books.upsert_all(rows)` / `.upsert(row)` is `upsert_all(rows)`.

use loco_orm_conformance::ar::assoc::i3::{AuthorI3, BookI3};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

/// `Author.create!(name: "Rafael")`
async fn rafael(tx: &Transaction<'_>) -> AuthorI3 {
    AuthorI3::new()
        .set(AuthorI3::name, "Rafael")
        .create()
        .on(tx)
        .await
        .unwrap()
}

/// `{ title: "New Book" }`
fn new_book() -> impl loco_orm::write::PartialRow<BookI3> {
    BookI3::new().set(BookI3::name, "New Book")
}

#[tokio::test]
async fn insert_all__test_insert_all_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let mut books = author.assoc(AuthorI3::books).collection();
    let write = books.insert_all([new_book()]).on_conflict_ignore();
    let written = books.write(write, &tx).await.unwrap();
    check("L971", &written.deprecation.is_none());
}

#[tokio::test]
async fn insert_all__test_insert_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let mut books = author.assoc(AuthorI3::books).collection();
    let write = books.insert_all([new_book()]).on_conflict_ignore();
    let written = books.write(write, &tx).await.unwrap();
    check("L995", &written.deprecation.is_none());
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let mut books = author.assoc(AuthorI3::books).collection();
    let write = books.insert_all([new_book()]);
    let written = books.write(write, &tx).await.unwrap();
    check("L1015", &written.deprecation.is_none());
}

#[tokio::test]
async fn insert_all__test_upsert_all_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let mut books = author.assoc(AuthorI3::books).collection();
    let write = books
        .upsert_all([new_book()])
        .on_conflict(BookI3::id)
        .update_all_columns();
    let written = books.write(write, &tx).await.unwrap();
    check("L1039", &written.deprecation.is_none());
}

#[tokio::test]
async fn insert_all__test_upsert_without_unpersisted_records_has_no_deprecation() {
    // `books.upsert(..)`: a collection has the bulk form only, which Rails' `upsert` calls with a list of
    // one.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let mut books = author.assoc(AuthorI3::books).collection();
    let write = books
        .upsert_all([new_book()])
        .on_conflict(BookI3::id)
        .update_all_columns();
    let written = books.write(write, &tx).await.unwrap();
    check("L1063", &written.deprecation.is_none());
}
