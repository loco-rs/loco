//! `persistence_test.rb`, unit FC (D198): `query_constraints` rows, a composite key with an
//! auto-populated component, a keyless table with a trigger-filled id.
//!
//! `ClothingItem` declares `query_constraints :clothing_type, :color`: a row is addressed by
//! those two columns. In loco-orm that is a composite key over the table (`FcpClothing`).
use loco_orm_conformance::ar::fcp::{
    FcpAfterCreateTopic, FcpAfterUpdateTopic, FcpBestSeller, FcpClothing, FcpFailBook, FcpOrder,
    FcpSizedClothing, FcpTriggerRecord, FcpUsedClothing,
};
use loco_orm_conformance::fixtures::clothing_items;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["clothing_items"];
const FIXTURES_TOPICS: &[&str] = &["topics"];

/// `clothing_items(:green_t_shirt)`.
async fn green_t_shirt(tx: &Transaction<'_>) -> FcpClothing {
    FcpClothing::filter(FcpClothing::id.eq(clothing_items::GREEN_T_SHIRT))
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

/// The statement Rails matched against `/WHERE .*clothing_type/` and `/WHERE .*color/`.
fn constraint_checks(keys: [&str; 2], sql: &Sql, statement: usize) {
    let text = &sql.statements[statement];
    check_match(keys[0], text, r"WHERE .*clothing_type");
    check_match(keys[1], text, r"WHERE .*color");
}

/// A write that did not take, or a read that found something else: the test fails with both values.
#[allow(
    clippy::needless_pass_by_value,
    reason = "takes both operands by value, and callers pass temporaries"
)]
fn expect<T: PartialEq + std::fmt::Debug>(what: &str, got: T, want: T) {
    if got != want {
        panic!("{what}: found {got:?}, expected {want:?}");
    }
}

/// The stored `description` of the green t-shirt, read again from the table.
async fn stored_description(tx: &Transaction<'_>) -> Option<String> {
    green_t_shirt(tx).await.description
}

#[tokio::test]
async fn persistence__test_update_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    let (updated, sql) = capture(
        item.change()
            .set(FcpClothing::description, "Lovely green t-shirt")
            .update()
            .on(&tx),
    )
    .await;
    updated.unwrap();
    constraint_checks(["L1684", "L1685"], &sql, 0);
    expect(
        "update",
        stored_description(&tx).await.as_deref(),
        Some("Lovely green t-shirt"),
    );
}

#[tokio::test]
async fn persistence__test_save_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    // `description = ..; save`: the changeset is the pending assignment.
    let (saved, sql) = capture(
        item.change()
            .set(FcpClothing::description, "Lovely green t-shirt")
            .update()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    constraint_checks(["L1692", "L1693"], &sql, 0);
    expect(
        "save",
        stored_description(&tx).await.as_deref(),
        Some("Lovely green t-shirt"),
    );
}

#[tokio::test]
async fn persistence__test_reload_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    let key = item.key();
    let (reloaded, sql) = capture(item.reload().on(&tx)).await;
    expect("reloaded key", reloaded.unwrap().key(), key);
    constraint_checks(["L1699", "L1700"], &sql, 0);
}

#[tokio::test]
async fn persistence__test_child_keeps_parents_query_constraints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_uses_query_constraints_on_reload`: the parent's reload, then the child's.
    let item = green_t_shirt(&tx).await;
    let key = item.key();
    let (reloaded, sql) = capture(item.reload().on(&tx)).await;
    expect("reloaded key", reloaded.unwrap().key(), key);
    check_match("L1786", &sql.statements[0], r"WHERE .*clothing_type");
    check_match("L1786#1", &sql.statements[0], r"WHERE .*color");
    let used = FcpUsedClothing::filter(FcpUsedClothing::id.eq(clothing_items::USED_BLUE_JEANS))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let key = used.key();
    let (reloaded, sql) = capture(used.reload().on(&tx)).await;
    expect("reloaded key", reloaded.unwrap().key(), key);
    check_match("L1786#2", &sql.statements[0], r"WHERE .*clothing_type");
    check_match("L1786#3", &sql.statements[0], r"WHERE .*color");
}

#[tokio::test]
async fn persistence__test_child_keeps_parents_query_constraints_derived_from_composite_pk() {
    let _cx = Cx::new(&[]).await;
    // `Cpk::BestSeller.query_constraints_list`: the child's list is the composite key's.
    check("L1778", &FcpBestSeller::query_constraints_list());
}

#[tokio::test]
async fn persistence__test_destroy_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    let (destroyed, sql) = capture(item.destroy().on(&tx)).await;
    destroyed.unwrap();
    constraint_checks(["L1706", "L1707"], &sql, 0);
    expect(
        "row after the delete",
        FcpClothing::filter(FcpClothing::id.eq(clothing_items::GREEN_T_SHIRT))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|c| c.id),
        None,
    );
}

#[tokio::test]
async fn persistence__test_delete_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    // `delete` skips callbacks and sends the one DELETE.
    let (deleted, sql) = capture(item.delete().on(&tx)).await;
    deleted.unwrap();
    constraint_checks(["L1713", "L1714"], &sql, 0);
    expect(
        "row after the delete",
        FcpClothing::filter(FcpClothing::id.eq(clothing_items::GREEN_T_SHIRT))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|c| c.id),
        None,
    );
}

#[tokio::test]
async fn persistence__test_update_attribute_uses_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    let (updated, sql) = capture(
        item.change()
            .set(FcpClothing::description, "Lovely green t-shirt")
            .skip_validation()
            .update()
            .on(&tx),
    )
    .await;
    updated.unwrap();
    constraint_checks(["L1720", "L1721"], &sql, 0);
    expect(
        "update_attribute",
        stored_description(&tx).await.as_deref(),
        Some("Lovely green t-shirt"),
    );
}

#[tokio::test]
async fn persistence__test_it_is_possible_to_update_parts_of_the_query_constraints_config() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = green_t_shirt(&tx).await;
    let (updated, sql) = capture(
        item.change()
            .set(FcpClothing::color, "blue")
            .set(FcpClothing::description, "Now it's a blue t-shirt")
            .update()
            .on(&tx),
    )
    .await;
    updated.unwrap();
    constraint_checks(["L1729", "L1730"], &sql, 0);
    expect(
        "update of parts",
        stored_description(&tx).await.as_deref(),
        Some("Now it's a blue t-shirt"),
    );
    let found = FcpClothing::filter(FcpClothing::id.eq(clothing_items::GREEN_T_SHIRT))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1732", &found.map(|c| c.color));
}

#[tokio::test]
async fn persistence__test_child_class_with_query_constraints_overrides_parents() {
    let _cx = Cx::new(FIXTURES).await;
    // `ClothingItem::Sized.query_constraints_list`: the subclass's own list, three columns.
    check(
        "L1800",
        &FcpSizedClothing::query_constraints_list().map(<[&str]>::to_vec),
    );
}

/// Whether a topic of this title is stored (`persisted?`).
async fn stored(title: &str, tx: &Transaction<'_>) -> bool {
    Topic::filter(Topic::title.eq(title))
        .exists()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn persistence__test_build_through_factory_with_block() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "New Topic")
        .set(Topic::author_name, "David");
    check("L652", &topic.attribute(Topic::title));
    check("L653", &topic.attribute(Topic::author_name));
    check("L654", &!stored("New Topic", &tx).await);
}

#[tokio::test]
async fn persistence__test_build_many_through_factory_with_block() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.build([{ "title" => "first" }, { "title" => "second" }]) { |t| t.author_name = "David" }`
    let rows = ["first", "second"].map(|title| {
        Topic::new()
            .set(Topic::title, title)
            .set(Topic::author_name, "David")
    });
    let topics = Topic::query().build_many(rows);
    check("L661", &topics.len());
    check("L662", &!stored("first", &tx).await);
    check("L662#1", &!stored("second", &tx).await);
    check("L664", &topics[0].get(Topic::title));
    check("L665", &topics[0].get(Topic::author_name));
    check("L666", &topics[1].get(Topic::title));
    check("L667", &topics[1].get(Topic::author_name));
}

#[tokio::test]
async fn persistence__test_populates_non_primary_key_autoincremented_column_for_a_cpk_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // Rails stamps `created_at` / `updated_at`; the unmanaged columns are given here.
    let now = tx.now().naive_utc();
    let order = FcpOrder::new()
        .set(FcpOrder::shop_id, 111_222)
        .set(FcpOrder::created_at, now)
        .set(FcpOrder::updated_at, now)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L63", &Some(order.id));
}

#[tokio::test]
async fn persistence__test_destroy_for_a_failed_to_destroy_cpk_record() {
    if known_gap(OracleDialect::Sqlite, "composite-key-destroy-bang")
        || known_gap(OracleDialect::Postgres, "composite-key-destroy-bang")
    {
        return;
    }
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `book.fail_destroy = true` makes `before_destroy` abort; `FcpFailBook` aborts every destroy.
    let book = FcpFailBook::find((550_090_038, 342_015_473))
        .on(&tx)
        .await
        .unwrap();
    let destroyed = book.destroy().on(&tx).await;
    check_err("L952#0", &destroyed);
    // `match: /Failed to destroy Cpk::Book with \["author_id", "id"\]=/`
    let message = destroyed.unwrap_err().to_string();
    check_held(
        "L952#0",
        &["assert_raises"],
        message.contains(r#"Failed to destroy FcpFailBook with ["author_id", "id"]="#),
    );
}

#[tokio::test]
async fn persistence__test_update_after_create() {
    let cx = Cx::new(FIXTURES_TOPICS).await;
    let tx = cx.tx().await;
    let created = FcpAfterCreateTopic::new()
        .set(FcpAfterCreateTopic::title, "Another New Topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Topic::find(Id::new(created.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L853", &reloaded.title);
    check("L854", &reloaded.author_name);
}

#[tokio::test]
async fn persistence__test_update_attribute_after_update() {
    let cx = Cx::new(FIXTURES_TOPICS).await;
    let tx = cx.tx().await;
    let created = FcpAfterUpdateTopic::new()
        .set(FcpAfterUpdateTopic::title, "New Topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    created
        .clone()
        .change()
        .set(FcpAfterUpdateTopic::title, "Another Topic")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Topic::find(Id::new(created.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L869", &reloaded.title);
    check("L870", &reloaded.author_name);
}

#[tokio::test]
async fn persistence__test_model_with_no_auto_populated_fields_still_returns_primary_key_after_insert(
) {
    // PostgreSQL only: the trigger fills `id`.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let record = FcpTriggerRecord::new().create().on(&tx).await.unwrap();
    check("L1738", &Some(record.id));
    check("L1739", &(record.id > 0));
}
