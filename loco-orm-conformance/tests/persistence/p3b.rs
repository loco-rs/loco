//! `persistence_test.rb`, unit P3 (D177).
use loco_orm::{Clock, FixedClock};
use loco_orm_conformance::ar::assoc::p3b::{Reply, Topic};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Parrot;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "developers"];

/// A whole record as Rails records it: `serialize :content` hands back the text the YAML coder
/// holds, so the port unwraps the stored coder (as `persistence.rs` does for fixtures).
fn decoded<T: Ser>(record: &Result<T>) -> serde_json::Value {
    let mut v = record.as_ref().map(Ser::ser).unwrap();
    if let Some(c) = v["attributes"]["content"].as_str() {
        let plain = c
            .strip_prefix("--- ")
            .map_or(c, |r| r.trim_end_matches("\n...\n").trim_end_matches('\n'))
            .to_owned();
        v["attributes"]["content"] = plain.into();
    }
    v
}

/// `Reply.create("title" => "hello", "content" => "world")` under topic 1 (`replies <<`).
/// Rails serializes `content` as YAML (`serialize :content`), so the stored text is `--- world\n`.
async fn reply_of_first(tx: &Transaction<'_>) -> Reply {
    Reply::new()
        .title("hello")
        .content("--- world\n")
        .type_("Reply")
        .author_email_address("test@test.com")
        .approved(true)
        .written_on(march_31())
        .created_at(march_31())
        .updated_at(march_31())
        .parent_id(Id::new(topics::FIRST))
        .create(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn persistence__test_class_level_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    // `Topic.destroy(1)`: find, then destroy; the replies go with it (`dependent: :destroy`).
    let topic = Topic::find(Id::new(topics::FIRST), &tx).await.unwrap();
    let destroyed = topic.delete(&tx).await;
    check("L1521", &destroyed.is_ok());
    check_err("L1523", &Topic::find(Id::new(topics::FIRST), &tx).await);
    check_err("L1524", &Reply::find(reply.id, &tx).await);
}

#[tokio::test]
async fn persistence__test_class_level_delete() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    // `Topic.delete(1)` is a delete by key: no callbacks, no dependents.
    Topic::filter(Topic::id.eq(Id::new(topics::FIRST)))
        .delete_all(&tx)
        .await
        .unwrap();
    check_err("L1544", &Topic::find(Id::new(topics::FIRST), &tx).await);
    check("L1545", &decoded(&Reply::find(reply.id, &tx).await));
}

/// `Topic.where("1=0").scoping { .. }`: the scope is an explicit query; a key is never null,
/// so `id.is_null()` is `1=0`.
#[tokio::test]
async fn persistence__test_class_level_destroy_is_affected_by_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    let scoped = Topic::filter(Topic::id.is_null())
        .filter(Topic::id.eq(Id::new(topics::FIRST)))
        .first(&tx)
        .await
        .required();
    check_err("L1531", &scoped);
    check(
        "L1535",
        &decoded(&Topic::find(Id::new(topics::FIRST), &tx).await),
    );
    check("L1536", &decoded(&Reply::find(reply.id, &tx).await));
}

#[tokio::test]
async fn persistence__test_class_level_delete_is_affected_by_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    let deleted = Topic::filter(Topic::id.is_null())
        .filter(Topic::id.eq(Id::new(topics::FIRST)))
        .delete_all(&tx)
        .await;
    deleted.unwrap();
    check(
        "L1564",
        &decoded(&Topic::find(Id::new(topics::FIRST), &tx).await),
    );
    check("L1565", &decoded(&Reply::find(reply.id, &tx).await));
}

// ---- `update_column(s)` -------------------------------------------------------------------

#[tokio::test]
async fn persistence__test_update_column_with_one_changed_and_one_updated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = Topic::query()
        .order_by(Topic::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `t.author_name = "John"` stays pending on its changeset while `update_column(:title)`
    // writes the other column straight away.
    let pending = t.clone().change().author_name("John");
    let written = t
        .clone()
        .change()
        .title("super_title")
        .update(&tx)
        .await
        .unwrap();
    check("L1252", &pending.attribute(Topic::author_name));
    check("L1253", &written.title);
    check("L1254", &pending.is_changed());
    check("L1255", &pending.will_save_change_to(Topic::author_name));
    let reloaded = Topic::find(t.id, &tx).await.unwrap();
    check("L1258", &reloaded.author_name);
    check("L1259", &reloaded.title);
}

/// `Date.parse("2024-03-31 12:00:00")`: the day, at midnight.
fn march_31() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("2024-03-31 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
}

/// `topic.update_column(s)(title: "super_title", ..)` with `updated_at` given explicitly
/// (a `touch: { time: }` is that instant; `touch: true` never overwrites a given column).
async fn explicit_updated_at(tx: &Transaction<'_>, key: &str) {
    let topic = Topic::find(Id::new(topics::FIRST), tx).await.unwrap();
    let updated = topic
        .change()
        .updated_at(march_31())
        .title("super_title")
        .update(tx)
        .await;
    check(
        key,
        &serde_json::json!({ "to": updated.unwrap().updated_at.map(|t| t.date()) }),
    );
}

#[tokio::test]
async fn persistence__test_update_column_touch_option_with_specific_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    explicit_updated_at(&tx, "L1184").await;
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_with_specific_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    explicit_updated_at(&tx, "L1322").await;
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_not_overwrite_explicit_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    explicit_updated_at(&tx, "L1304").await;
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_not_overwrite_explicit_attribute_with_string_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    explicit_updated_at(&tx, "L1313").await;
}

// ---- timestamps given on create -------------------------------------------------------------

/// `1.hour.ago.beginning_of_day`, read from a clock fixed at the instant Rails ran.
fn custom_datetime() -> NaiveDateTime {
    // The instant each dialect's Rails run happened at.
    let ran = match Dialect::current() {
        Dialect::Postgres => "2026-12-05T17:04:12Z",
        _ => "2026-12-02T17:04:12Z",
    };
    let clock = FixedClock(ran.parse().unwrap());
    (clock.now() - std::time::Duration::from_secs(3600))
        .naive_utc()
        .date()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

#[tokio::test]
async fn persistence__test_create_with_custom_timestamps() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let at = custom_datetime();
    // `LiveParrot.create(name: "colombian", attribute => custom)` for each timestamp column.
    let created_at = Parrot::new()
        .name("colombian")
        .created_at(at)
        .create(&tx)
        .await
        .unwrap();
    check("L1573#0", &created_at.created_at);
    let created_on = Parrot::new()
        .name("colombian")
        .created_on(at)
        .create(&tx)
        .await
        .unwrap();
    check("L1573#1", &created_on.created_on);
    let updated_at = Parrot::new()
        .name("colombian")
        .updated_at(at)
        .create(&tx)
        .await
        .unwrap();
    check("L1573#2", &updated_at.updated_at);
    let updated_on = Parrot::new()
        .name("colombian")
        .updated_on(at)
        .create(&tx)
        .await
        .unwrap();
    check("L1573#3", &updated_on.updated_on);
}
