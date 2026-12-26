//! `persistence_test.rb`, unit P3 (D177).
use chrono::Timelike;
use loco_orm::{Clock, FixedClock};
use loco_orm_conformance::ar::assoc::p3b::{
    Reply, StampedDeveloper, StampedParrot, StampedTopic, Topic,
};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Parrot;
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::oracle::{known_gap, Dialect};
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
        .set(Reply::title, "hello")
        .set(Reply::content, "--- world\n")
        .set(Reply::type_, "Reply")
        .set(Reply::author_email_address, "test@test.com")
        .set(Reply::approved, true)
        .set(Reply::written_on, march_31())
        .set(Reply::created_at, march_31())
        .set(Reply::updated_at, march_31())
        .set(Reply::parent_id, Id::new(topics::FIRST))
        .create()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn persistence__test_class_level_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    // `Topic.destroy(1)`: find, then destroy; the replies go with it (`dependent: :destroy`).
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    topic.destroy().on(&tx).await.unwrap();
    // `assert_predicate topic, :destroyed?`: the row is gone from the table.
    let exists = Topic::filter(Topic::id.eq(Id::new(topics::FIRST)))
        .exists()
        .on(&tx)
        .await;
    check("L1521", &exists.map(|e| !e));
    check_err("L1523", &Topic::find(Id::new(topics::FIRST)).on(&tx).await);
    check_err("L1524", &Reply::find(reply.id).on(&tx).await);
}

#[tokio::test]
async fn persistence__test_class_level_delete() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    // `Topic.delete(1)` is a delete by key: no callbacks, no dependents.
    Topic::filter(Topic::id.eq(Id::new(topics::FIRST)))
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    check_err("L1544", &Topic::find(Id::new(topics::FIRST)).on(&tx).await);
    check("L1545", &decoded(&Reply::find(reply.id).on(&tx).await));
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
        .first()
        .on(&tx)
        .await
        .required();
    // `Topic.destroy(1)`: a find in the scope, then the destroy.
    let destroyed = match scoped {
        Ok(topic) => topic.destroy().on(&tx).await,
        Err(error) => Err(error),
    };
    check_err("L1531", &destroyed);
    check(
        "L1535",
        &decoded(&Topic::find(Id::new(topics::FIRST)).on(&tx).await),
    );
    check("L1536", &decoded(&Reply::find(reply.id).on(&tx).await));
}

#[tokio::test]
async fn persistence__test_class_level_delete_is_affected_by_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = reply_of_first(&tx).await;
    let deleted = Topic::filter(Topic::id.is_null())
        .filter(Topic::id.eq(Id::new(topics::FIRST)))
        .delete_all()
        .on(&tx)
        .await;
    deleted.unwrap();
    check(
        "L1564",
        &decoded(&Topic::find(Id::new(topics::FIRST)).on(&tx).await),
    );
    check("L1565", &decoded(&Reply::find(reply.id).on(&tx).await));
}

// ---- `update_column(s)` -------------------------------------------------------------------

#[tokio::test]
async fn persistence__test_update_column_with_one_changed_and_one_updated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = Topic::query()
        .order(Topic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `t.author_name = "John"` stays pending on its changeset while `update_column(:title)`
    // writes the other column straight away; the pending changeset still holds its change
    // after the write, and the stored row has the title but not the name.
    let pending = t.clone().change().set(Topic::author_name, "John");
    let written = t
        .clone()
        .change()
        .set(Topic::title, "super_title")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1252", &pending.attribute(Topic::author_name));
    check("L1253", &written.title);
    check("L1254", &pending.has_changes_to_save());
    check("L1255", &pending.will_save_change_to(Topic::author_name));
    let reloaded = Topic::find(t.id).on(&tx).await.unwrap();
    check("L1258", &reloaded.author_name);
    check("L1259", &reloaded.title);
}

/// The instant five minutes ago, to the second.
fn five_minutes_ago(tx: &Transaction<'_>) -> NaiveDateTime {
    (tx.now() - chrono::Duration::minutes(5))
        .naive_utc()
        .with_nanosecond(0)
        .unwrap()
}

/// `Time.now.prev_month.change(usec: 0)`.
fn prev_month(tx: &Transaction<'_>) -> NaiveDateTime {
    tx.now()
        .naive_utc()
        .checked_sub_months(chrono::Months::new(1))
        .unwrap()
        .with_nanosecond(0)
        .unwrap()
}

/// `record.update_columns updated_at: 5.minutes.ago, written_on: 5.minutes.ago` on topic 1
/// (through the unmanaged `Topic`, so nothing restamps it).
async fn backdate(tx: &Transaction<'_>) -> NaiveDateTime {
    let then = five_minutes_ago(tx);
    Topic::filter(Topic::id.eq(Id::new(topics::FIRST)))
        .change()
        .set(Topic::updated_at, then)
        .set(Topic::written_on, then)
        .update_all()
        .on(tx)
        .await
        .unwrap();
    then
}

async fn stamped_topic(tx: &Transaction<'_>) -> StampedTopic {
    StampedTopic::find(Id::new(topics::FIRST))
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn persistence__test_update_column_touch_option() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let then = backdate(&tx).await;
    // `topic.update_column(:title, "super_title", touch: true)`
    let topic = stamped_topic(&tx)
        .await
        .change()
        .set(StampedTopic::title, "super_title")
        // `touch: true` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check_instants("L1173", Instants::Changed, then, topic.updated_at.unwrap());
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_updates_timestamps() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let then = backdate(&tx).await;
    // `topic.update_columns(title: "super_title", touch: true)`
    let topic = stamped_topic(&tx)
        .await
        .change()
        .set(StampedTopic::title, "super_title")
        // `touch: true` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check_instants("L1283", Instants::Changed, then, topic.updated_at.unwrap());
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_explicit_column_names() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let then = backdate(&tx).await;
    // `topic.update_columns(title: "super_title", touch: :written_on)`: `updated_at` and `written_on` both move.
    let topic = stamped_topic(&tx)
        .await
        .change()
        .set(StampedTopic::title, "super_title")
        // `touch: :written_on` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L1293#0",
        Instants::Changed,
        then,
        topic.updated_at.unwrap(),
    );
    check_instants(
        "L1293#0",
        Instants::Changed,
        then,
        topic.written_on.unwrap(),
    );
}

/// `Date.parse("2024-03-31 12:00:00")`: the day, at midnight.
fn march_31() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("2024-03-31 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
}

/// `assert_changes -> { topic.updated_at }, to: new_updated_at`: the instant before, the
/// instant read back from the table, and the recorded `to:` (the day).
fn changed_to(key: &str, before: Option<NaiveDateTime>, stored: Option<NaiveDateTime>) {
    check(key, &serde_json::json!({ "to": stored.map(|t| t.date()) }));
    check_instants(
        key,
        Instants::Changed,
        before.unwrap_or_default(),
        stored.unwrap(),
    );
}

#[tokio::test]
async fn persistence__test_update_column_touch_option_with_specific_time() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_column(:title, "super_title", touch: { time: t })`
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    let before = topic.updated_at;
    let topic = topic
        .change()
        .set(Topic::title, "super_title")
        // `touch: { time: t }` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    changed_to("L1184#0", before, topic.updated_at);
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_with_specific_time() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_columns(title:, touch: { time: t })`
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    let before = topic.updated_at;
    let topic = topic
        .change()
        .set(Topic::title, "super_title")
        // `touch: { time: t }` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    changed_to("L1322#0", before, topic.updated_at);
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_not_overwrite_explicit_attribute() {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_columns(title:, updated_at: t, touch: true)`: the stamp does not
    // overwrite the time given.
    let topic = stamped_topic(&tx).await;
    let before = topic.updated_at;
    let topic = topic
        .change()
        .set(StampedTopic::title, "super_title")
        .set(StampedTopic::updated_at, march_31())
        // `touch: true` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    changed_to("L1304#0", before, topic.updated_at);
}

/// `developer.update_attribute(:updated_at, prev_month)`, then `(:salary, 80001)`.
async fn updated_at_on(keys: [&str; 3], tx: &Transaction<'_>) {
    let prev = prev_month(tx);
    let dev = StampedDeveloper::find(Id::new(1)).on(tx).await.unwrap();
    let dev = dev
        .change()
        .set(StampedDeveloper::legacy_updated_at, prev)
        .update()
        .on(tx)
        .await
        .unwrap();
    check_instants(
        keys[0],
        Instants::Equal,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
    let dev = dev
        .change()
        .set(StampedDeveloper::salary, 80001)
        .update()
        .on(tx)
        .await
        .unwrap();
    check_instants(
        keys[1],
        Instants::NotEqual,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
    let dev = dev.reload().on(tx).await.unwrap();
    check_instants(
        keys[2],
        Instants::NotEqual,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
}

#[tokio::test]
async fn persistence__test_update_attribute_for_updated_at_on() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    updated_at_on(["L1085", "L1088", "L1091"], &tx).await;
}

#[tokio::test]
async fn persistence__test_update_attribute_for_updated_at_on_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_attribute!` is `update_attribute`: a changeset has no non-raising form.
    updated_at_on(["L1128", "L1131", "L1134"], &tx).await;
}

/// `update_column(s)(:updated_at, prev_month)` then `(:salary, ..)`: neither write restamps.
async fn no_restamp(keys: [&str; 3], salary_keys: Option<&str>, tx: &Transaction<'_>) {
    let prev = prev_month(tx);
    let dev = StampedDeveloper::find(Id::new(1)).on(tx).await.unwrap();
    let dev = dev
        .change()
        .set(StampedDeveloper::legacy_updated_at, prev)
        .no_touch()
        .update()
        .on(tx)
        .await
        .unwrap();
    check_instants(
        keys[0],
        Instants::Equal,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
    let dev = dev
        .change()
        .set(StampedDeveloper::salary, 80000)
        .no_touch()
        .update()
        .on(tx)
        .await
        .unwrap();
    check_instants(
        keys[1],
        Instants::Equal,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
    if let Some(key) = salary_keys {
        check(key, &dev.salary);
    }
    let dev = dev.reload().on(tx).await.unwrap();
    check_instants(
        keys[2],
        Instants::Equal,
        prev,
        dev.legacy_updated_at.unwrap(),
    );
}

#[tokio::test]
async fn persistence__test_update_column_should_not_modify_updated_at() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    no_restamp(["L1238", "L1241", "L1244"], None, &tx).await;
}

#[tokio::test]
async fn persistence__test_update_columns_should_not_modify_updated_at() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    no_restamp(["L1382", "L1385", "L1389"], Some("L1386"), &tx).await;
}

#[tokio::test]
async fn persistence__test_save_touch_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let day_ago = (tx.now() - chrono::Duration::days(1))
        .naive_utc()
        .with_nanosecond(0)
        .unwrap();
    // `Parrot.create!(name: "Bob", created_at: 1.day.ago, updated_at: 1.day.ago)`.
    let bob = Parrot::new()
        .set(Parrot::name, "Bob")
        .set(Parrot::created_at, day_ago)
        .set(Parrot::updated_at, day_ago)
        .create()
        .on(&tx)
        .await;
    let bob = bob.unwrap();
    // `parrot.name = "Barb"; parrot.save!(touch: false)`.
    let parrot = StampedParrot::find(Id::new(*bob.id.get()))
        .on(&tx)
        .await
        .unwrap();
    parrot
        .change()
        .set(StampedParrot::name, "Barb")
        .no_touch()
        .update()
        .on(&tx)
        .await
        .unwrap();
    let after = StampedParrot::find(Id::new(*bob.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check_instants("L1659", Instants::Equal, day_ago, after.created_at.unwrap());
    check_instants("L1660", Instants::Equal, day_ago, after.updated_at.unwrap());
}

// ---- timestamps given on create -------------------------------------------------------------

#[tokio::test]
async fn persistence__test_create_with_custom_timestamps() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `1.hour.ago.beginning_of_day`, from a pinned clock.
    let clock = FixedClock("2026-12-02T17:04:12Z".parse().unwrap());
    let at = (clock.now() - chrono::Duration::hours(1))
        .naive_utc()
        .date()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    // `LiveParrot.create(name: "colombian", attribute => custom)` for each timestamp column.
    let made = Parrot::new()
        .set(Parrot::name, "colombian")
        .set(Parrot::created_at, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let made = Parrot::find(made.id).on(&tx).await.unwrap();
    check_instants("L1573#0", Instants::Equal, at, made.created_at.unwrap());
    let made = Parrot::new()
        .set(Parrot::name, "colombian")
        .set(Parrot::created_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let made = Parrot::find(made.id).on(&tx).await.unwrap();
    check_instants("L1573#1", Instants::Equal, at, made.created_on.unwrap());
    let made = Parrot::new()
        .set(Parrot::name, "colombian")
        .set(Parrot::updated_at, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let made = Parrot::find(made.id).on(&tx).await.unwrap();
    check_instants("L1573#2", Instants::Equal, at, made.updated_at.unwrap());
    let made = Parrot::new()
        .set(Parrot::name, "colombian")
        .set(Parrot::updated_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let made = Parrot::find(made.id).on(&tx).await.unwrap();
    check_instants("L1573#3", Instants::Equal, at, made.updated_on.unwrap());
}

#[tokio::test]
async fn persistence__test_update_columns_touch_option_not_overwrite_explicit_attribute_with_string_key(
) {
    if known_gap(Dialect::Sqlite, "update-columns-touch")
        || known_gap(Dialect::Postgres, "update-columns-touch")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_columns(title:, "updated_at" => t, touch: true)`: the stamp does not
    // overwrite the time given.
    let topic = stamped_topic(&tx).await;
    let before = topic.updated_at;
    let topic = topic
        .change()
        .set(StampedTopic::title, "super_title")
        .set(StampedTopic::updated_at, march_31())
        // `touch: true` goes here: `update_columns` has no such option.
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    changed_to("L1313#0", before, topic.updated_at);
}
