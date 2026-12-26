//! `associations/belongs_to_associations_test.rb`, the required-parent rows (unit HY, D260): a
//! `belongs_to .. required` checks in the validation phase of a save that the parent exists
//! ("X must exist"), by one `SELECT` when the key is new or changed, none when it did not move.

use loco_orm_conformance::ar::assoc::hy::{
    BookWithRequiredOrder, RqDeveloper, RqShip, RqShipAlways,
};
use loco_orm_conformance::ar::cr::{CrAuthor, CrOrder};
use loco_orm_conformance::oracle::{check_pair_equal, check_sql_tail};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::{capture, capture_counted};

const CPK: &[&str] = &["cpk_orders", "cpk_books", "cpk_authors"];

// Rails counts the `SAVEPOINT` / `RELEASE` pair its `update!` opens around the `SELECT` and the
// `UPDATE` (3 = pair + `UPDATE`, 4 = pair + `SELECT` + `UPDATE`). A write is sent without an
// implicit transaction here (SPEC §12.10), so the port opens the pair itself with
// `begin_savepoint` (as `Topic.transaction do .. end` rows do) and captures the whole block:
// what is compared is the statements Rails sent, the lookup of the parent among them or not.

const SHIPS: &[&str] = &["developers", "ships"];

async fn developer(name: &str, tx: &Transaction<'_>) -> RqDeveloper {
    RqDeveloper::new()
        .set(RqDeveloper::name, name)
        .set(RqDeveloper::salary, 80000)
        .create()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_changed_or_nil(
) {
    let cx = Cx::new(SHIPS).await;
    let tx = cx.tx().await;
    let david = developer("David", &tx).await;
    let jamis = developer("Jamis", &tx).await;
    let ship = RqShip::new()
        .set(RqShip::name, "Medusa")
        .set(RqShip::developer_id, Some(david.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let owner = ship
        .related(RqShip::developer)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_pair_equal("L1817", &owner.map(|d| d.id), &Some(david.id));
    let ship_id = ship.id;
    // `assert_queries_count(4) { ship.update!(developer_id: jamis.id) }`
    let (done, sql, control) = Box::pin(capture_counted(async {
        let block = tx.begin_savepoint().await?;
        let moved = ship
            .change()
            .set(RqShip::developer_id, Some(jamis.id))
            .update()
            .on(&block)
            .await?;
        block.commit().await?;
        Ok::<_, Error>(moved)
    }))
    .await;
    done.unwrap();
    check(
        "L1819/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check_sql_tail("L1819", &sql);
    // `ship.update_column(:developer_id, nil); ship.reload`
    RqShip::filter(RqShip::id.eq(ship_id))
        .change()
        .set(RqShip::developer_id, None)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let ship = RqShip::find(ship_id).on(&tx).await.unwrap();
    let (done, sql, control) = Box::pin(capture_counted(async {
        let block = tx.begin_savepoint().await?;
        let ship = ship
            .change()
            .set(RqShip::developer_id, Some(david.id))
            .update()
            .on(&block)
            .await?;
        block.commit().await?;
        Ok::<_, Error>(ship)
    }))
    .await;
    done.unwrap();
    check(
        "L1826/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check_sql_tail("L1826", &sql);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_if_parent_has_not_changed(
) {
    let cx = Cx::new(SHIPS).await;
    let tx = cx.tx().await;
    let david = developer("David", &tx).await;
    let ship = RqShip::new()
        .set(RqShip::name, "Medusa")
        .set(RqShip::developer_id, Some(david.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = RqShip::find(ship.id).on(&tx).await.unwrap();
    // `assert_queries_count(3) { ship.update!(name: "Leviathan") }`: UPDATE only.
    let (done, sql, control) = Box::pin(capture_counted(async {
        let block = tx.begin_savepoint().await?;
        let ship = ship
            .change()
            .set(RqShip::name, "Leviathan")
            .update()
            .on(&block)
            .await?;
        block.commit().await?;
        Ok::<_, Error>(ship)
    }))
    .await;
    done.unwrap();
    check(
        "L1836/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check_sql_tail("L1836", &sql);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_runs_parent_presence_check_if_parent_has_not_changed_and_belongs_to_required_validates_foreign_key_is_set(
) {
    let cx = Cx::new(SHIPS).await;
    let tx = cx.tx().await;
    let david = developer("David", &tx).await;
    let ship = RqShipAlways::new()
        .set(RqShipAlways::name, "Medusa")
        .set(RqShipAlways::developer_id, Some(david.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = RqShipAlways::find(ship.id).on(&tx).await.unwrap();
    // `assert_queries_count(4)`: the unchanged parent is looked up too.
    let (done, sql, control) = Box::pin(capture_counted(async {
        let block = tx.begin_savepoint().await?;
        let ship = ship
            .change()
            .set(RqShipAlways::name, "Leviathan")
            .update()
            .on(&block)
            .await?;
        block.commit().await?;
        Ok::<_, Error>(ship)
    }))
    .await;
    done.unwrap();
    check(
        "L1881/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check_sql_tail("L1881", &sql);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_skips_parent_presence_check_for_composite_foreign_key_if_parent_has_not_changed(
) {
    let cx = Cx::new(CPK).await;
    let tx = cx.tx().await;
    CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    BookWithRequiredOrder::new()
        .set(BookWithRequiredOrder::author_id, Id::new(3))
        .set(BookWithRequiredOrder::id, 4)
        .set(BookWithRequiredOrder::order_id, Some(2))
        .set(BookWithRequiredOrder::shop_id, Some(1))
        .set(BookWithRequiredOrder::title, "Book")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = BookWithRequiredOrder::find((Id::<CrAuthor>::new(3), 4))
        .on(&tx)
        .await
        .unwrap();
    // `assert_no_queries { assert book.valid? }`.
    let (valid, sql) = capture(book.change().validate_with().on(&tx)).await;
    check("L1846", &sql.statements.len());
    valid.unwrap();
}

#[tokio::test]
async fn associations__belongs_to_associations__test_validates_composite_foreign_key_belongs_to_when_foreign_key_column_changes(
) {
    let cx = Cx::new(CPK).await;
    let tx = cx.tx().await;
    CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = BookWithRequiredOrder::new()
        .set(BookWithRequiredOrder::author_id, Id::new(3))
        .set(BookWithRequiredOrder::id, 4)
        .set(BookWithRequiredOrder::order_id, Some(2))
        .set(BookWithRequiredOrder::shop_id, Some(1))
        .set(BookWithRequiredOrder::title, "Book")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `book.order_id = 999999`.
    let invalid = book
        .change()
        .set(BookWithRequiredOrder::order_id, Some(999_999))
        .validate_with()
        .on(&tx)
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
        .set(BookWithRequiredOrder::author_id, Id::new(1))
        .set(BookWithRequiredOrder::id, 1)
        .set(BookWithRequiredOrder::shop_id, None)
        .set(BookWithRequiredOrder::order_id, None)
        .set(BookWithRequiredOrder::title, "Book")
        .validate_with()
        .on(&tx)
        .await;
    let messages = match invalid {
        Err(loco_orm::Error::Validation(errors)) => errors.full_messages(),
        _ => Vec::new(),
    };
    check("L1853", &messages.is_empty());
    check("L1854", &messages);
}
