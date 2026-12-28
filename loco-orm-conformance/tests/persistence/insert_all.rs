//! `insert_all_test.rb`.
//!
//! Worked examples for bulk writes. `Book.insert_all!(rows)` is `Book::insert_all(rows)`
//! over finished create shapes (`Book::new().name(..)`) and `.run(&tx)`, which answers the
//! number inserted; `insert_all` (skip duplicates) adds `.on_conflict_ignore()`. Rails'
//! `assert_difference "Book.count", n` is a count before and after, and the port checks
//! the difference.
//!
//! `upsert_all` rows port to `Book::upsert(..).on_conflict(target)` (D82); the ones that need
//! an index name, an expression target, raw SQL or a nil key stay unported.

use chrono::{Datelike, Timelike};
use loco_orm_conformance::ar::assoc::p1::{StampedBook, StampedShip};
use loco_orm_conformance::int_enums::BookStatus;
use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::{check_err, check_match, check_pair_equal, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

/// A row of `Book.insert_all! [{ name:, author_id: 1 }, ..]`.
fn book(name: &str) -> impl loco_orm::write::NewRow<Book> {
    Book::new().set(Book::name, name).set(Book::author_id, 1)
}

/// `Book.count`, before or after a block.
async fn book_count(tx: &Transaction<'_>) -> Result<i64> {
    Book::query().count().on(tx).await
}

#[tokio::test]
async fn insert_all__test_insert_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    Book::insert_all([book("Rework")])
        .run()
        .on(&tx)
        .await
        .unwrap();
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
    Book::insert_all(rows).run().on(&tx).await.unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L62", &(after - before));
}

/// `result.columns`: the columns the statement's `RETURNING` lists; none without the clause.
pub fn returned_columns(sql: &Sql) -> Vec<String> {
    let Some((_, list)) = sql.only().rsplit_once(" RETURNING ") else {
        return Vec::new();
    };
    list.split(',')
        .map(|column| {
            let name = column.rsplit('.').next().unwrap_or(column);
            name.trim().trim_matches('"').to_owned()
        })
        .collect()
}

#[tokio::test]
async fn insert_all__test_insert_all_returns_primary_key_if_returning_is_supported() {
    // `insert_all!` answers the key by default; `returning_keys` is that answer.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (keys, sql) = capture(Book::insert_all([book("Rework")]).returning_keys().on(&tx)).await;
    keys.unwrap();
    check("L105", &returned_columns(&sql));
}

#[tokio::test]
async fn insert_all__test_insert_all_returns_nothing_if_returning_is_false() {
    // `returning: false`: `run` lists no column.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (inserted, sql) = capture(Book::insert_all([book("Rework")]).run().on(&tx)).await;
    inserted.unwrap();
    check("L119", &returned_columns(&sql));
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
    let inserted = Book::insert_all(rows).run().on(&tx).await;
    check_err("L87", &inserted);
}

#[tokio::test]
async fn insert_all__test_insert_all_can_skip_duplicate_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `insert_all` skips; the key is given, so it is the fixture row that conflicts.
    let row = Book::new()
        .set(Book::id, Id::new(1))
        .set(Book::name, "Agile Web Development with Rails");
    Book::insert_all([row])
        .on_conflict_ignore()
        .run()
        .on(&tx)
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
    let rows = [(200, "Refactoring"), (201, "Refactoring")].map(|(id, name)| {
        Book::new()
            .set(Book::id, Id::new(id))
            .set(Book::author_id, 8)
            .set(Book::name, name)
    });
    Book::insert_all(rows)
        .on_conflict_ignore()
        .run()
        .on(&tx)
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
        .map(|(id, name)| Book::new().set(Book::id, Id::new(id)).set(Book::name, name));
    Book::insert_all(rows)
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(111)).on(&tx).await;
    check("L195", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_skip_duplicates_strategy_does_not_secretly_upsert() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Book::new()
        .set(Book::format, "EXPECTED")
        .set(Book::author_id, 8)
        .set(Book::name, "Refactoring")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = book_count(&tx).await.unwrap();
    let row = Book::new()
        .set(Book::format, "UNEXPECTED")
        .set(Book::author_id, 8)
        .set(Book::name, "Refactoring");
    Book::insert_all([row])
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L203", &(after - before));
    check("L207", &created.reload().on(&tx).await.map(|b| b.format));
}

// `upsert_all` (D82): `Book::upsert(row).on_conflict(target)` and `upsert_all` in a transaction.
// Rails' default target is the primary key; `unique_by:` names the columns of an index.

#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new_name = "Agile Web Development with Rails, 4th Edition";
    let row = Book::new()
        .set(Book::id, Id::new(1))
        .set(Book::name, new_name);
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(1)).on(&tx).await;
    check("L433", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_existing_record_by_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let row = Book::new()
        .set(Book::id, Id::new(1))
        .set(Book::name, "New edition");
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let found = Book::find(Id::new(1)).on(&tx).await;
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
        .set(Book::id, Id::new(112))
        .set(Book::name, "original_name")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let rows = ["unexpected_new_name", "expected_new_name"].map(|name| {
        Book::new()
            .set(Book::id, Id::new(112))
            .set(Book::name, name)
    });
    tx.transaction(async |sp| {
        Book::upsert_all(rows)
            .on_conflict(Book::id)
            .update_all_columns()
            .run()
            .on(sp)
            .await
    })
    .await
    .unwrap();
    let found = Book::find(Id::new(112)).on(&tx).await;
    check("L471", &found.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_update_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Book::new()
        .set(Book::id, Id::new(101))
        .set(Book::name, "Perelandra")
        .set(Book::author_id, 7);
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    // `unique_by: :index_books_on_author_id_and_name`: the columns of that index.
    let second = Book::new()
        .set(Book::id, Id::new(103))
        .set(Book::name, "Perelandra")
        .set(Book::author_id, 7)
        .set(Book::isbn, "1974522598");
    Book::upsert(second)
        .on_conflict((Book::author_id, Book::name))
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::query()
        .filter(Book::name.eq("Perelandra"))
        .sole()
        .on(&tx)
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
        .set(Book::id, Id::new(101))
        .set(Book::name, "Perelandra")
        .set(Book::author_id, 7)
        .set(Book::isbn, "1974522598");
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let second = Book::new()
        .set(Book::id, Id::new(101))
        .set(Book::name, "Perelandra 2")
        .set(Book::author_id, 7)
        .set(Book::isbn, "111111");
    Book::upsert(second)
        .on_conflict(Book::id)
        .update(Book::name)
        .run()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::find(Id::new(101)).on(&tx).await.unwrap();
    check("L526", &book.name);
    check("L527", &book.isbn);
}

#[tokio::test]
async fn insert_all__test_upsert_all_only_updates_the_list_of_columns_provided_via_update_only() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Book::new()
        .set(Book::id, Id::new(101))
        .set(Book::name, "Perelandra")
        .set(Book::author_id, 7)
        .set(Book::isbn, "1974522598");
    Book::upsert(first)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let second = Book::new()
        .set(Book::id, Id::new(101))
        .set(Book::name, "Perelandra 2")
        .set(Book::author_id, 6)
        .set(Book::isbn, "111111");
    Book::upsert(second)
        .on_conflict(Book::id)
        .update((Book::name, Book::isbn))
        .run()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::find(Id::new(101)).on(&tx).await.unwrap();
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
    Book::insert_all([Book::new()
        .set(Book::id, id)
        .set(Book::name, "Rework")
        .set(Book::author_id, 1)])
    .on_conflict_ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L35", &(after - before));
    let row = Book::new()
        .set(Book::id, id)
        .set(Book::name, "Remote")
        .set(Book::author_id, 1);
    Book::upsert(row)
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L41", &Book::find(id).on(&tx).await.map(|b| b.name));
}

#[tokio::test]
async fn insert_all__test_insert_all_with_skip_duplicates_and_autonumber_id_not_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // Same `(author_id, name)`, no ids: the unique index skips the second.
    let rows = [(); 2].map(|()| {
        Book::new()
            .set(Book::author_id, 8)
            .set(Book::name, "Refactoring")
    });
    Book::insert_all(rows)
        .on_conflict_ignore()
        .run()
        .on(&tx)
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
    Book::insert_all([Book::new().set(Book::name, "New edition")])
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L457", &(after - before));
}

/// `Book` with `enum :status, [:proposed, :written, :published]`.
#[model(table_name = "books")]
struct EnumBook {
    id: Id<EnumBook, i32>,
    author_id: Option<i64>,
    name: Option<String>,
    isbn: Option<String>,
    status: Option<BookStatus>,
}

#[tokio::test]
async fn insert_all__test_insert_all_with_enum_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = [
        (BookStatus::Published, "1234566", "Rework", 1),
        (BookStatus::Proposed, "1234567", "Remote", 2),
    ]
    .map(|(status, isbn, name, author)| {
        EnumBook::new()
            .set(EnumBook::status, status)
            .set(EnumBook::isbn, isbn)
            .set(EnumBook::name, name)
            .set(EnumBook::author_id, author)
    });
    EnumBook::insert_all(rows).run().on(&tx).await.unwrap();
    let found = EnumBook::filter(EnumBook::isbn.in_list(["1234566", "1234567"]))
        .order(EnumBook::id)
        .select(EnumBook::status)
        .all()
        .on(&tx)
        .await;
    check("L784", &found);
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_nothing_with_on_duplicate_skip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = Book::find(Id::new(2)).on(&tx).await.unwrap();
    check("L920", &status_name(book.status));
    let row = Book::new()
        .set(Book::name, book.name.clone().unwrap_or_default())
        .set(Book::author_id, book.author_id.unwrap_or_default())
        .set(Book::status, 2);
    Book::upsert(row)
        .on_conflict((Book::name, Book::author_id))
        .ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L927",
        &book.reload().on(&tx).await.map(|b| status_name(b.status)),
    );
}

// Rows loco-orm cannot express (see `GAPS-PP.md`): the port stops on both dialects.

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_works_with_composite_primary_keys_when_unique_by_is_provided(
) {
    use loco_orm_conformance::ar::assoc::ck::CkCart;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = CkCart::query().count().on(&tx).await.unwrap();
    // `insert_all [..], unique_by: [:shop_id, :id]`, then `upsert_all` over the same index.
    CkCart::upsert_all([CkCart::new()
        .set(CkCart::id, 1)
        .set(CkCart::shop_id, 1)
        .set(CkCart::title, "My cart")])
    .on_conflict((CkCart::shop_id, CkCart::id))
    .ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    CkCart::upsert(
        CkCart::new()
            .set(CkCart::id, 3)
            .set(CkCart::shop_id, 2)
            .set(CkCart::title, "My other cart"),
    )
    .on_conflict((CkCart::shop_id, CkCart::id))
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = CkCart::query().count().on(&tx).await.unwrap();
    check("L279", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_does_not_require_unique_index() {
    use loco_orm_conformance::ar::assoc::ck::CkCart;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = CkCart::query().count().on(&tx).await.unwrap();
    CkCart::insert_all([CkCart::new()
        .set(CkCart::id, 2)
        .set(CkCart::shop_id, 1)
        .set(CkCart::title, "My cart")])
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = CkCart::query().count().on(&tx).await.unwrap();
    check("L289", &(after - before));
}

// ---- upsert_all and the managed timestamps (P1, D103) ---------------------------------
//
// `StampedBook` / `StampedShip` (`ar::assoc::p1`) manage `created_at`, `updated_at` and the
// second spelling `updated_on` (`created_on` on a ship), as Rails' models do. A row Rails
// asserts on a clock reading (`assert_in_delta`) is `check_in_delta`: the port computes the
// instant it expects, as the Rails test does, instead of the oracle skipping a volatile value.

const SILENT_PLANET: &str = "Out of the Silent Planet";

/// `Date.new(1938, 4, y)` as the `datetime` column `published_on`.
const fn published(day: u32) -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(1938, 4, day)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

fn years_ago(years: i64) -> NaiveDateTime {
    chrono::Utc::now().naive_utc() - chrono::Duration::days(365 * years)
}

/// `Book.insert_all [{ id: 101, name:, published_on:, <the stamps given> }]`.
macro_rules! first_edition {
    () => {
        StampedBook::new()
            .set(StampedBook::id, Id::new(101))
            .set(StampedBook::name, SILENT_PLANET)
            .set(StampedBook::published_on, published(1))
    };
}

/// `Book.upsert_all [row]`: update every column the row sets, keyed on the primary key.
async fn upsert_book(
    row: impl loco_orm::write::NewRow<StampedBook>,
    tx: &Transaction<'_>,
) -> Result<u64> {
    StampedBook::upsert(row)
        .on_conflict(StampedBook::id)
        .update_all_columns()
        .run()
        .on(tx)
        .await
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_touch_updated_at_when_values_do_not_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated_at = years_ago(5);
    StampedBook::insert_all([first_edition!().set(StampedBook::updated_at, updated_at)])
        .run()
        .on(&tx)
        .await
        .unwrap();
    upsert_book(first_edition!(), &tx).await.unwrap();
    let found = StampedBook::find(Id::new(101)).on(&tx).await.unwrap();
    check_in_delta("L559", updated_at, found.updated_at.unwrap(), 1.0);
}

#[tokio::test]
async fn insert_all__test_upsert_all_touches_updated_at_and_updated_on_when_values_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let long_ago = years_ago(5);
    StampedBook::insert_all([first_edition!()
        .set(StampedBook::updated_at, long_ago)
        .set(StampedBook::updated_on, long_ago.date())])
    .on_conflict_ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let revised = StampedBook::new()
        .set(StampedBook::id, Id::new(101))
        .set(StampedBook::name, SILENT_PLANET)
        .set(StampedBook::published_on, published(8));
    upsert_book(revised, &tx).await.unwrap();
    let found = StampedBook::find(Id::new(101)).on(&tx).await.unwrap();
    // `Time.now.utc.year` is recorded volatile.
    let year = Some(chrono::Utc::now().year());
    check_pair_equal("L568", &year, &found.updated_at.map(|t| t.year()));
    check_pair_equal("L569", &year, &found.updated_on.map(|d| d.year()));
}

#[tokio::test]
async fn insert_all__test_upsert_all_respects_updated_at_precision_when_touched_implicitly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let long_ago = years_ago(5);
    StampedBook::insert_all([first_edition!()
        .set(StampedBook::updated_at, long_ago)
        .set(StampedBook::updated_on, long_ago.date())])
    .run()
    .on(&tx)
    .await
    .unwrap();
    // A single upsert can land exactly on a second boundary, so try several times.
    let mut subsecond = false;
    for i in 1..=100 {
        let edition = StampedBook::new()
            .set(StampedBook::id, Id::new(101))
            .set(StampedBook::name, format!("{SILENT_PLANET} (Edition {i})"));
        upsert_book(edition, &tx).await.unwrap();
        let found = StampedBook::find(Id::new(101)).on(&tx).await.unwrap();
        if found.updated_at.is_some_and(|t| t.nanosecond() > 0) {
            subsecond = true;
            break;
        }
    }
    check("L583", &subsecond);
}

#[tokio::test]
async fn insert_all__test_upsert_all_uses_given_updated_at_over_implicit_updated_at() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated_at = years_ago(1);
    StampedBook::insert_all([first_edition!().set(StampedBook::updated_at, years_ago(5))])
        .run()
        .on(&tx)
        .await
        .unwrap();
    let revised = StampedBook::new()
        .set(StampedBook::id, Id::new(101))
        .set(StampedBook::name, SILENT_PLANET)
        .set(StampedBook::published_on, published(8))
        .set(StampedBook::updated_at, updated_at);
    upsert_book(revised, &tx).await.unwrap();
    let found = StampedBook::find(Id::new(101)).on(&tx).await.unwrap();
    check_in_delta("L593", updated_at, found.updated_at.unwrap(), 1.0);
}

#[tokio::test]
async fn insert_all__test_upsert_all_uses_given_updated_on_over_implicit_updated_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Time.now.utc.to_date - 30`
    let updated_on = chrono::Utc::now().date_naive() - chrono::Duration::days(30);
    StampedBook::insert_all([first_edition!().set(StampedBook::updated_on, years_ago(5).date())])
        .on_conflict_ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let revised = StampedBook::new()
        .set(StampedBook::id, Id::new(101))
        .set(StampedBook::name, SILENT_PLANET)
        .set(StampedBook::published_on, published(8))
        .set(StampedBook::updated_on, updated_on);
    upsert_book(revised, &tx).await.unwrap();
    let found = StampedBook::find(Id::new(101)).on(&tx).await.unwrap();
    check_pair_equal("L603", &Some(updated_on), &found.updated_on);
}

/// `Ship.upsert_all [{ id: 101, name: }]`.
async fn upsert_ship(name: &str, tx: &Transaction<'_>) -> Result<u64> {
    StampedShip::upsert(
        StampedShip::new()
            .set(StampedShip::id, Id::new(101))
            .set(StampedShip::name, name),
    )
    .on_conflict(StampedShip::id)
    .update_all_columns()
    .run()
    .on(tx)
    .await
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_create_when_model_record_timestamps_is_true(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    upsert_ship("RSS Boaty McBoatface", &tx).await.unwrap();
    let ship = StampedShip::find(Id::new(101)).on(&tx).await.unwrap();
    // `Time.new.utc.year` is recorded volatile.
    let now = Some(chrono::Utc::now().year());
    let year = |stamp: Option<NaiveDateTime>| stamp.map(|t| t.year());
    check_pair_equal("L613", &now, &year(ship.created_at));
    check_pair_equal("L614", &now, &year(ship.created_on));
    check_pair_equal("L615", &now, &year(ship.updated_at));
    check_pair_equal("L616", &now, &year(ship.updated_on));
}

#[tokio::test]
async fn insert_all__test_upsert_all_respects_created_at_precision_when_touched_implicitly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut subsecond = false;
    for i in 1..=100 {
        let row = StampedBook::new()
            .set(StampedBook::id, Id::new(101 + i))
            .set(StampedBook::name, SILENT_PLANET)
            .set(StampedBook::published_on, published(1));
        upsert_book(row, &tx).await.unwrap();
        let found = StampedBook::find(Id::new(101 + i)).on(&tx).await.unwrap();
        if found.created_at.is_some_and(|t| t.nanosecond() > 0) {
            subsecond = true;
            break;
        }
    }
    check("L671", &subsecond);
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_update_when_model_record_timestamps_is_true(
) {
    let cx = Cx::travelling(FIXTURES).await;
    let tx = cx.tx().await;
    // `travel_to(Date.new(2016, 4, 17)) { Ship.create! .. }`, then back to the present.
    let then = chrono::NaiveDate::from_ymd_opt(2016, 4, 17)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let back = chrono::Utc::now().naive_utc() - then;
    cx.travel(-back);
    StampedShip::new()
        .set(StampedShip::id, Id::new(101))
        .set(StampedShip::name, "RSS Boaty McBoatface")
        .create()
        .on(&tx)
        .await
        .unwrap();
    cx.travel(back);
    upsert_ship("RSS Sir David Attenborough", &tx)
        .await
        .unwrap();
    let ship = StampedShip::find(Id::new(101)).on(&tx).await.unwrap();
    let year = |stamp: Option<NaiveDateTime>| stamp.map(|t| t.year());
    check("L683", &year(ship.created_at));
    check("L684", &year(ship.created_on));
    // `Time.now.utc.year` is recorded volatile.
    let now = Some(chrono::Utc::now().year());
    check_pair_equal("L685", &now, &year(ship.updated_at));
    check_pair_equal("L686", &now, &year(ship.updated_on));
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Category, SpecialCategory, WhichCategory};
    use loco_orm_conformance::prelude::*;

    #[allow(
        clippy::single_option_map,
        reason = "mirrors Rails' nil-able discriminator argument"
    )]
    fn stored(kind: Option<WhichCategory>) -> Option<&'static str> {
        kind.map(|k| loco_orm::__private::DbEnum::as_db(&k))
    }

    /// `SpecialCategory.insert_all [{ name: "First" }, { name: "Second", type: nil }]`: the first
    /// row gets the subtype's `type`, the second says `nil`. Rows of one typed call share a
    /// model, so the `nil` row is a base `Category` row (a subtype's `type` is never NULL).
    #[tokio::test]
    async fn insert_all__test_insert_all_and_upsert_all_with_sti() {
        let cx = Cx::new(&["categories"]).await;
        let tx = cx.tx().await;
        let before = Category::query().count().on(&tx).await.unwrap();
        SpecialCategory::insert_all([SpecialCategory::new().set(SpecialCategory::name, "First")])
            .run()
            .on(&tx)
            .await
            .unwrap();
        Category::insert_all([Category::new()
            .set(Category::name, "Second")
            .set(Category::type_, None)])
        .run()
        .on(&tx)
        .await
        .unwrap();
        let after = Category::query().count().on(&tx).await.unwrap();
        check("L375", &(after - before));
        let mut last = Category::query()
            .order(Category::id.desc())
            .limit(2)
            .all()
            .on(&tx)
            .await
            .unwrap();
        last.reverse();
        check("L380", &stored(last[0].type_));
        check("L381", &stored(last[1].type_));

        SpecialCategory::upsert(
            SpecialCategory::new()
                .set(SpecialCategory::id, Id::new(103))
                .set(SpecialCategory::name, "First"),
        )
        .on_conflict(SpecialCategory::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
        Category::upsert(
            Category::new()
                .set(Category::id, Id::new(104))
                .set(Category::name, "Second")
                .set(Category::type_, None),
        )
        .on_conflict(Category::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
        let third = Category::find(Id::new(103)).on(&tx).await.unwrap();
        check("L386", &stored(third.type_));
        let fourth = Category::find(Id::new(104)).on(&tx).await.unwrap();
        check("L389", &stored(fourth.type_));
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_returns_requested_sql_fields() {
    // `returning: Arel.sql("UPPER(name) as name")`: an expression in `RETURNING`, typed.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let names = Book::insert_all([book("Rework")])
        .returning_with(upper(Book::name))
        .on(&tx)
        .await;
    check("L133", &names);
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_with_expression_index() {
    // `unique_by: :index_books_on_lower_external_id` is the expression `lower(external_id)`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book_row = Book::new()
        .set(Book::external_id, "abc")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = book_count(&tx).await.unwrap();
    // `insert_all` skips the duplicate: `ABC` is `abc` to the index.
    Book::upsert(Book::new().set(Book::external_id, "ABC"))
        .on_conflict_expr(lower(Book::external_id))
        .ignore()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L239", &(after - before));
    // `upsert_all` updates it.
    Book::upsert(Book::new().set(Book::external_id, "Abc"))
        .on_conflict_expr(lower(Book::external_id))
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    let found = Book::find(book_row.id).on(&tx).await;
    check("L245", &found.map(|b| b.external_id));
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_raises_when_index_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `unique_by: :cats`: `Book` has no such column to name.
    for (key, kind) in [
        ("L252#0", "assert_raises"),
        ("L255#0", "assert_match"),
        ("L257#0", "assert_raises"),
        ("L260#0", "assert_match"),
    ] {
        unchecked(
            key,
            &[kind],
            "a conflict target is a column of the model: `Book::cats` does not compile",
        );
    }
    // `[:author_id, :isbn]` and `:author_id` are columns with no unique index of their own.
    let by_pair = Book::upsert_all([book("Rework")])
        .on_conflict((Book::author_id, Book::isbn))
        .ignore()
        .run()
        .on(&tx)
        .await;
    check_err("L252#1", &by_pair);
    check_match(
        "L255#1",
        &by_pair.unwrap_err().to_string(),
        "No unique index found for \\[:author_id, :isbn\\]",
    );
    let by_pair = Book::upsert_all([book("Rework")])
        .on_conflict((Book::author_id, Book::isbn))
        .update_all_columns()
        .run()
        .on(&tx)
        .await;
    check_err("L257#1", &by_pair);
    check_match(
        "L260#1",
        &by_pair.unwrap_err().to_string(),
        "No unique index found for \\[:author_id, :isbn\\]",
    );
    let by_one = Book::upsert_all([book("Rework")])
        .on_conflict(Book::author_id)
        .ignore()
        .run()
        .on(&tx)
        .await;
    check_err("L252#2", &by_one);
    check_match(
        "L255#2",
        &by_one.unwrap_err().to_string(),
        "No unique index found for author_id",
    );
    let by_one = Book::upsert_all([book("Rework")])
        .on_conflict(Book::author_id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await;
    check_err("L257#2", &by_one);
    check_match(
        "L260#2",
        &by_one.unwrap_err().to_string(),
        "No unique index found for author_id",
    );
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_raises_when_no_unique_index_found_for_composite_primary_key(
) {
    // Rails infers the target `id` from the model; `on_conflict` is always given one, so the
    // inference is left out.
    use loco_orm_conformance::ar::assoc::ck::CkCart;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let row = || {
        CkCart::new()
            .set(CkCart::id, 2)
            .set(CkCart::shop_id, 1)
            .set(CkCart::title, "My cart")
    };
    let inserted = CkCart::upsert_all([row()])
        .on_conflict(CkCart::id)
        .ignore()
        .run()
        .on(&tx)
        .await;
    check_err("L297", &inserted);
    check_match(
        "L300",
        &inserted.unwrap_err().to_string(),
        "No unique index found for id",
    );
    let upserted = CkCart::upsert_all([row()])
        .on_conflict(CkCart::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await;
    check_err("L302", &upserted);
    check_match(
        "L305",
        &upserted.unwrap_err().to_string(),
        "No unique index found for id",
    );
}
