//! `insert_all_test.rb`, unit IN (D761): the `*_without_unpersisted_records_has_no_deprecation`
//! rows, which were `na(R16)` ("deprecated Rails behaviour") but whose bodies are ordinary
//! bulk writes through a has-many proxy.
//!
//! Rails' deprecation (`author.books.build` then a bulk write) has no counterpart here: a Rust
//! proxy has no in-memory target to lose. What is left, and what these tests check, is that the
//! write itself succeeds and lands one row for the owner:
//!
//! - `author.books.insert_all(rows)` / `.insert(row)` skip duplicates:
//!   `author.assoc(books).insert_all(rows).on_conflict_ignore()`.
//! - `author.books.insert_all!(rows)` is `author.assoc(books).insert_all(rows)`.
//! - `author.books.upsert_all(rows)` / `.upsert(row)` is `author.assoc(books).upsert_all(rows)`.

use loco_orm_conformance::ar::assoc::i3::{AuthorI3, BookI3};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

async fn rafael(tx: &Transaction<'_>) -> AuthorI3 {
    AuthorI3::new()
        .set(AuthorI3::name, "Rafael")
        .create()
        .on(tx)
        .await
        .unwrap()
}

async fn books_of(author: &AuthorI3, tx: &Transaction<'_>) -> i64 {
    author
        .related(AuthorI3::books)
        .count()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn insert_all__test_insert_all_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .insert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L971", &(books_of(&author, &tx).await - before == 1));
}

#[tokio::test]
async fn insert_all__test_insert_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .insert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L995", &(books_of(&author, &tx).await - before == 1));
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .insert_all([BookI3::new().set(BookI3::name, "New Book")])
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L1015", &(books_of(&author, &tx).await - before == 1));
}

#[tokio::test]
async fn insert_all__test_upsert_all_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .upsert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict(BookI3::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L1039", &(books_of(&author, &tx).await - before == 1));
}

#[tokio::test]
async fn insert_all__test_upsert_without_unpersisted_records_has_no_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = rafael(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .upsert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict(BookI3::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L1063", &(books_of(&author, &tx).await - before == 1));
}
