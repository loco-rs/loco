//! `insert_all_test.rb`.
//!
//! Worked examples for bulk writes. `Book.insert_all!(rows)` is `Book::insert_many(rows)`
//! over finished create shapes (`Book::new().name(..)`) and `.run(&tx)`, which answers the
//! number inserted; `insert_all` (skip duplicates) adds `.on_conflict_ignore()`. Rails'
//! `assert_difference "Book.count", n` is a count before and after, and the port checks
//! the difference.
//!
//! `upsert_all` rows port to `Book::upsert(..).on_conflict(target)` (D82); the ones that need
//! an index name, an expression target, raw SQL or a nil key stay unported.

use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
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

// `upsert_all` (D82): `Book::upsert(row).on_conflict(target)` and `upsert_many` in a transaction.
// Rails' default target is the primary key; `unique_by:` names the columns of an index.

#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new_name = "Agile Web Development with Rails, 4th Edition";
    let row = Book::new().id(Id::new(1)).name(new_name);
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(1), &tx).await;
    check("L433", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_record_by_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let row = Book::new().id(Id::new(1)).name("New edition");
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(1), &tx).await;
    check("L441", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_upsert_all_only_applies_last_value_when_given_duplicate_identifiers() {
    // PostgreSQL refuses a statement that touches one row twice; Rails skips it there.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Book::new()
        .id(Id::new(112))
        .name("original_name")
        .create(&tx)
        .await
        .unwrap();
    let rows = ["unexpected_new_name", "expected_new_name"]
        .map(|name| Book::new().id(Id::new(112)).name(name));
    tx.transaction(async |sp| {
        Book::upsert_many(rows)
            .on_conflict(Book::id)
            .update_all()
            .run(sp)
            .await
    })
    .await
    .unwrap();
    let found = Book::find(Id::new(112), &tx).await;
    check("L471", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_update_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Book::new().id(Id::new(101)).name("Perelandra").author_id(7);
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    // `unique_by: :index_books_on_author_id_and_name`: the columns of that index.
    let second = Book::new()
        .id(Id::new(103))
        .name("Perelandra")
        .author_id(7)
        .isbn("1974522598");
    Book::upsert(second)
        .on_conflict((Book::author_id, Book::name))
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    let book = Book::query()
        .filter(Book::name.eq("Perelandra"))
        .one(&tx)
        .await
        .unwrap();
    check("L509", &book.id);
    check("L510", &book.isbn);
}

#[tokio::test]
async fn insert_all__test_upsert_all_only_updates_the_column_provided_via_update_only() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Book::new()
        .id(Id::new(101))
        .name("Perelandra")
        .author_id(7)
        .isbn("1974522598");
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    let second = Book::new()
        .id(Id::new(101))
        .name("Perelandra 2")
        .author_id(7)
        .isbn("111111");
    Book::upsert(second)
        .on_conflict(Book::id)
        .update(Book::name)
        .run(&tx)
        .await
        .unwrap();
    let book = Book::find(Id::new(101), &tx).await.unwrap();
    check("L526", &book.name);
    check("L527", &book.isbn);
}

#[tokio::test]
async fn insert_all__test_upsert_all_only_updates_the_list_of_columns_provided_via_update_only() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Book::new()
        .id(Id::new(101))
        .name("Perelandra")
        .author_id(7)
        .isbn("1974522598");
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    let second = Book::new()
        .id(Id::new(101))
        .name("Perelandra 2")
        .author_id(6)
        .isbn("111111");
    Book::upsert(second)
        .on_conflict(Book::id)
        .update((Book::name, Book::isbn))
        .run(&tx)
        .await
        .unwrap();
    let book = Book::find(Id::new(101), &tx).await.unwrap();
    check("L537", &book.name);
    check("L538", &book.isbn);
    check("L539", &book.author_id);
}

// ---- batch C ----------------------------------------------------------------------------

/// `enum :status, [:proposed, :written, :published]` (`models/book.rb`): the column holds
/// the index, Rails reads the name.
const fn status_name(status: Option<i32>) -> Option<&'static str> {
    match status {
        Some(0) => Some("proposed"),
        Some(1) => Some("written"),
        Some(2) => Some("published"),
        _ => None,
    }
}

#[tokio::test]
async fn insert_all__test_insert() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    let id = Id::<Book, i32>::new(1_000_000);
    Book::insert_many([Book::new().id(id).name("Rework").author_id(1)])
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L35", &(after - before));
    let row = Book::new().id(id).name("Remote").author_id(1);
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all()
        .run(&tx)
        .await
        .unwrap();
    check("L41", &Book::find(id, &tx).await.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_insert_all_with_skip_duplicates_and_autonumber_id_not_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // Same `(author_id, name)`, no ids: the unique index skips the second.
    let rows = [(); 2].map(|()| Book::new().author_id(8).name("Refactoring"));
    Book::insert_many(rows)
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L165", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_implicitly_sets_primary_keys_when_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `{ id: nil, .. }` is a row with no key: the database numbers it.
    Book::insert_many([Book::new().name("New edition")])
        .run(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L457", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_with_enum_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The enum is a name in Rails and its index in the column.
    let rows = [
        Book::new()
            .status(2)
            .isbn("1234566")
            .name("Rework")
            .author_id(1),
        Book::new()
            .status(0)
            .isbn("1234567")
            .name("Remote")
            .author_id(2),
    ];
    Book::insert_many(rows).run(&tx).await.unwrap();
    let found = Book::filter(Book::isbn.in_list(["1234566", "1234567"]))
        .order_by(Book::id.asc())
        .all(&tx)
        .await;
    check(
        "L784",
        &found.map(|books| {
            books
                .iter()
                .map(|b| status_name(b.status))
                .collect::<Vec<_>>()
        }),
    );
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_nothing_with_on_duplicate_skip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = Book::find(Id::new(2), &tx).await.unwrap();
    check("L920", &status_name(book.status));
    let row = Book::new()
        .name(book.name.clone().unwrap_or_default())
        .author_id(book.author_id.unwrap_or_default())
        .status(2);
    Book::upsert(row)
        .on_conflict((Book::name, Book::author_id))
        .ignore()
        .run(&tx)
        .await
        .unwrap();
    check(
        "L927",
        &book.reload(&tx).await.map(|b| status_name(b.status)),
    );
}

// Rows loco-orm cannot express (see `GAPS-PP.md`): the port stops on both dialects.

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_primary_keys_when_nil() {
    if gap("upsert-index-name") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_using_provided_sql() {
    if gap("upsert-index-name") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_using_values_function_on_duplicate_raw_sql() {
    if gap("upsert-index-name") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_using_provided_sql_and_unique_by() {
    if gap("upsert-index-name") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_works_with_composite_primary_keys_when_unique_by_is_provided(
) {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_does_not_require_unique_index() {
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_touch_updated_at_when_values_do_not_change() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_touches_updated_at_and_updated_on_when_values_change() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_respects_updated_at_precision_when_touched_implicitly() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_uses_given_updated_at_over_implicit_updated_at() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_uses_given_updated_on_over_implicit_updated_on() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_create_when_model_record_timestamps_is_true(
) {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_respects_created_at_precision_when_touched_implicitly() {
    if gap("upsert-timestamps") {
        return;
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_update_when_model_record_timestamps_is_true(
) {
    if gap("upsert-timestamps") {
        return;
    }
}
