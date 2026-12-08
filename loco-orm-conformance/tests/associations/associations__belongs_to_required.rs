//! `associations/belongs_to_associations_test.rb`, the required-parent rows (unit HY, D260): a
//! `belongs_to .. required` checks in the validation phase of a save that the parent exists
//! ("X must exist"), by one `SELECT` when the key is new or changed, none when it did not move.

use loco_orm_conformance::ar::assoc::hy::BookWithRequiredOrder;
use loco_orm_conformance::ar::cr::{CrAuthor, CrOrder};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

const CPK: &[&str] = &["cpk_orders", "cpk_books", "cpk_authors"];

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

// The three rows below count statements around a save: Rails' `assert_queries_count` includes the
// `SAVEPOINT` / `RELEASE` pair of the test transaction (3 = pair + `UPDATE`, 4 = pair + `SELECT` +
// `UPDATE`). A write is sent without an implicit transaction here (SPEC §12.10), so loco-orm sends
// the `SELECT` and the `UPDATE` alone. What the rows are about (the parent is looked up when its
// key is new, changed or `always`, and not otherwise) is asserted by `loco-orm/tests/hy_required.rs`.

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_changed_or_nil(
) {
    if gap("one-statement-write-count") {
        return;
    }
    unreachable!("known gap: one-statement-write-count");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_if_parent_has_not_changed(
) {
    if gap("one-statement-write-count") {
        return;
    }
    unreachable!("known gap: one-statement-write-count");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_has_not_changed_and_belongs_to_required_validates_foreign_key_is_set(
) {
    if gap("one-statement-write-count") {
        return;
    }
    unreachable!("known gap: one-statement-write-count");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_for_composite_foreign_key_if_parent_has_not_changed(
) {
    let cx = Cx::new(CPK).await;
    let tx = cx.tx().await;
    CrOrder::new().shop_id(1).id(2).create(&tx).await.unwrap();
    BookWithRequiredOrder::new()
        .author_id(Id::new(3))
        .id(4)
        .order_id(Some(2))
        .shop_id(Some(1))
        .title("Book")
        .create(&tx)
        .await
        .unwrap();
    let book = BookWithRequiredOrder::find((Id::<CrAuthor>::new(3), 4), &tx)
        .await
        .unwrap();
    // `assert_no_queries { assert book.valid? }`.
    let (valid, sql) = capture(book.change().validate_with(&tx)).await;
    check("L1846", &sql.statements.len());
    valid.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_changes(
) {
    let cx = Cx::new(CPK).await;
    let tx = cx.tx().await;
    CrOrder::new().shop_id(1).id(2).create(&tx).await.unwrap();
    let book = BookWithRequiredOrder::new()
        .author_id(Id::new(3))
        .id(4)
        .order_id(Some(2))
        .shop_id(Some(1))
        .title("Book")
        .create(&tx)
        .await
        .unwrap();
    // `book.order_id = 999999`.
    let invalid = book
        .change()
        .order_id(Some(999_999))
        .validate_with(&tx)
        .await;
    let messages = match invalid {
        Err(loco_orm::Error::Validation(errors)) => errors.full_messages(),
        _ => Vec::new(),
    };
    check("L1863", &messages.is_empty());
    check("L1864", &messages);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_is_nil(
) {
    let cx = Cx::new(CPK).await;
    let tx = cx.tx().await;
    // `Cpk::BookWithRequiredOrder.new(id: [1, 1], shop_id: nil, order_id: nil, title: "Book")`.
    let invalid = BookWithRequiredOrder::new()
        .author_id(Id::new(1))
        .id(1)
        .shop_id(None)
        .order_id(None)
        .title("Book")
        .validate_with(&tx)
        .await;
    let messages = match invalid {
        Err(loco_orm::Error::Validation(errors)) => errors.full_messages(),
        _ => Vec::new(),
    };
    check("L1853", &messages.is_empty());
    check("L1854", &messages);
}
