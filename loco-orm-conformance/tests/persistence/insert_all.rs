//! `insert_all_test.rb`.
//!
//! Worked examples for bulk writes. `Book.insert_all!(rows)` is `Book::insert_many(rows)`
//! over finished create shapes (`Book::new().name(..)`) and `.run(&tx)`, which answers the
//! number inserted; `insert_all` (skip duplicates) adds `.on_conflict_ignore()`. Rails'
//! `assert_difference "Book.count", n` is a count before and after, and the port checks
//! the difference.
//!
//! Not ported here: every `upsert_all` row, which has no loco-orm counterpart (GAPS-PP.md).

use loco_orm_conformance::models::Book;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

/// A row of `Book.insert_all! [{ name:, author_id: 1 }, ..]`.
fn book(name: &str) -> impl loco_orm::write::NewRow<Book> {
    Book::new().name(name).author_id(1)
}

/// `Book.count`, before or after a block.
async fn book_count(tx: &Transaction<'_>) -> Result<i64> {
    Book::query().count(tx).await
}

#[tokio::test]
async fn insert_all__test_insert_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    let inserted = Book::new().name("Rework").author_id(1).create(&tx).await;
    inserted.unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L45", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    let rows = [
        "Rework",
        "Patterns of Enterprise Application Architecture",
        "Design of Everyday Things",
        "Practical Object-Oriented Design in Ruby",
        "Clean Code",
        "Ruby Under a Microscope",
        "The Principles of Product Development Flow",
        "Peopleware",
        "About Face",
        "Eloquent Ruby",
    ]
    .map(book);
    Book::insert_many(rows).run(&tx).await.unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L62", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_raises_on_duplicate_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The third title is a fixture: the `(author_id, name)` unique index refuses it.
    let rows = [
        "Rework",
        "Patterns of Enterprise Application Architecture",
        "Agile Web Development with Rails",
    ]
    .map(book);
    let inserted = Book::insert_many(rows).run(&tx).await;
    check_err("L87", &inserted);
}

#[tokio::test]
async fn insert_all__test_insert_all_can_skip_duplicate_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `insert_all` skips; the key is given, so it is the fixture row that conflicts.
    let row = Book::new()
        .id(Id::new(1))
        .name("Agile Web Development with Rails");
    Book::insert_many([row])
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L139", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_with_skip_duplicates_and_autonumber_id_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // Two ids, one `(author_id, name)`: the second is skipped.
    let rows = [(200, "Refactoring"), (201, "Refactoring")]
        .map(|(id, name)| Book::new().id(Id::new(id)).author_id(8).name(name));
    Book::insert_many(rows)
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L180", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_only_applies_last_value_when_given_duplicate_identifiers() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Despite the name, the first row wins: the second one is skipped as a duplicate.
    let rows = [(111, "expected_new_name"), (111, "unexpected_new_name")]
        .map(|(id, name)| Book::new().id(Id::new(id)).name(name));
    Book::insert_many(rows)
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(111), &tx).await;
    check("L195", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_skip_duplicates_strategy_does_not_secretly_upsert() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Book::new()
        .format("EXPECTED")
        .author_id(8)
        .name("Refactoring")
        .create(&tx)
        .await
        .unwrap();
    let before = book_count(&tx).await.unwrap();
    let row = Book::new()
        .format("UNEXPECTED")
        .author_id(8)
        .name("Refactoring");
    Book::insert_many([row])
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L203", &(after - before));
    check("L207", &created.reload(&tx).await.map(|b| b.format));
}
