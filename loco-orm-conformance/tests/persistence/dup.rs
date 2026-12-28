//! `dup_test.rb` (D575): `dup` is `Model::new_from(&record)`, a draft that holds the record's
//! columns but not its key or its managed timestamps. A draft is a different type from a
//! stored record, so "is a new record" is that it has no row until `create`.

use loco_orm_conformance::ar::{DupTopic, LockedCar, DUP_TOPIC_INITIALIZED};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use std::sync::atomic::Ordering;

const FIXTURES: &[&str] = &["topics"];

async fn first_topic(tx: &Transaction<'_>) -> Topic {
    Topic::find(Id::new(topics::FIRST)).on(tx).await.unwrap()
}

async fn rows(tx: &Transaction<'_>) -> i64 {
    Topic::query().count().on(tx).await.unwrap()
}

/// `Topic.new.freeze.dup.frozen?`: a copy is a fresh value that can still be written.
#[tokio::test]
async fn dup__test_dup() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = Topic::new();
    let copy = topic.clone().set(Topic::title, "a copy");
    check(
        "L14",
        &(copy.attribute(Topic::title) != topic.attribute(Topic::title)),
    );
}

#[tokio::test]
async fn dup__test_dup_not_persisted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    let before = rows(&tx).await;
    let draft = Topic::new_from(&topic);
    unchecked(
        "L36",
        &["refute"],
        "a draft is of another type than a stored record (D6282)",
    );
    // `new_record?`: `create` adds a row of its own.
    let copy = draft.create().on(&tx).await.unwrap();
    check(
        "L37",
        &(copy.id != topic.id && rows(&tx).await == before + 1),
    );
}

#[tokio::test]
async fn dup__test_dup_not_destroyed() {
    // A copy is a draft, which cannot be destroyed (D6282); what is checked is that it can be stored.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    let snapshot = topic.clone();
    topic.destroy().on(&tx).await.unwrap();
    let copy = Topic::new_from(&snapshot).create().on(&tx).await;
    check("L52", &copy.is_ok());
}

/// `duped.id`: a draft carries no key; `create` assigns a new one.
#[tokio::test]
async fn dup__test_dup_has_no_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    let draft = Topic::new_from(&topic);
    let built = Topic::query().build(draft);
    check("L58", &built.get(Topic::id));
}

#[tokio::test]
async fn dup__test_dup_with_modified_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = first_topic(&tx).await;
    topic.author_name = Some("Aaron".to_owned());
    let draft = Topic::new_from(&topic);
    check("L65", &Topic::query().build(draft).get(Topic::author_name));
}

#[tokio::test]
async fn dup__test_dup_attributes_are_independent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = first_topic(&tx).await;
    let draft = Topic::new_from(&topic).set(Topic::author_name, "meow");
    topic.author_name = Some("Aaron".to_owned());
    check("L100", &topic.author_name);
    check("L101", &Topic::query().build(draft).get(Topic::author_name));
}

/// `serialize :content` (YAML): Rails reads `"--- Have a nice day\n...\n"` back as the text it holds.
fn plain(c: &str) -> String {
    c.strip_prefix("--- ").map_or_else(
        || c.to_owned(),
        |rest| {
            rest.trim_end_matches("\n...\n")
                .trim_end_matches('\n')
                .to_owned()
        },
    )
}

/// `topic.changes` as Ruby's `{ "col" => [was, now] }` for the columns `Topic.new(..)` can set.
fn topic_changes(changes: &[loco_orm::AttributeChange<Topic>]) -> serde_json::Value {
    macro_rules! pair {
        ($ch:expr, $col:ident) => {
            serde_json::json!([$ch.was(Topic::$col), $ch.now(Topic::$col)])
        };
    }
    let mut map = serde_json::Map::new();
    for ch in changes {
        let name = ch.column().name();
        let value = match name {
            "title" => pair!(ch, title),
            "author_name" => pair!(ch, author_name),
            "author_email_address" => pair!(ch, author_email_address),
            // Rails reads `datetime`/`time` columns as a `Time`: the instant, in UTC, to the
            // microsecond (a `time` column on 2000-01-01).
            "written_on" => serde_json::json!([
                ch.was(Topic::written_on)
                    .map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()),
                ch.now(Topic::written_on)
                    .map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()),
            ]),
            "bonus_time" => serde_json::json!([
                ch.was(Topic::bonus_time)
                    .map(|t| format!("2000-01-01T{t}.000000Z")),
                ch.now(Topic::bonus_time)
                    .map(|t| format!("2000-01-01T{t}.000000Z")),
            ]),
            "last_read" => pair!(ch, last_read),
            // `serialize :content` (YAML): the oracle holds the text the coder wraps.
            "content" => serde_json::json!([
                ch.was(Topic::content).map(|c| plain(&c)),
                ch.now(Topic::content).map(|c| plain(&c)),
            ]),
            "approved" => pair!(ch, approved),
            "replies_count" => pair!(ch, replies_count),
            _ => continue,
        };
        map.insert(name.to_owned(), value);
    }
    serde_json::Value::Object(map)
}

/// `Topic.new(attrs).changes == dbtopic.dup.changes` (D575: a draft is dirty in every column
/// it holds).
#[tokio::test]
async fn dup__test_dup_with_changes() {
    // The changes are compared with those Rails recorded for both sides; the topic with assigned
    // attributes is not built.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    let draft = Topic::new_from(&topic);
    check("L80", &topic_changes(&draft.changes()));
}

#[tokio::test]
async fn dup__test_dup_topics_are_independent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    // `topic.author_name = "Aaron"`, then `topic.dup`.
    let edited = topic.change().set(Topic::author_name, "Aaron");
    let topic = Topic {
        author_name: Some("Aaron".to_owned()),
        ..topic.clone()
    };
    let draft = Topic::new_from(&topic).set(Topic::author_name, "meow");
    let duped = topic_changes(&draft.changes());
    // `assert_not_equal topic.changes, duped.changes`: neither write reaches the other side.
    let own = topic_changes(&edited.changes());
    if own != serde_json::json!({ "author_name": ["David", "Aaron"] }) || own == duped {
        panic!("the copy's write reached the original: {own}");
    }
    check("L90", &duped);
}

/// `car.touch; car.dup.lock_version == 0`: a copy starts at the default lock version (D741).
#[tokio::test]
async fn dup__test_dup_locking_column_is_cleared() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LockedCar::find(Id::new(loco_orm_conformance::fixtures::cars::HONDA))
        .on(&tx)
        .await
        .unwrap();
    let mut car = car.touch().on(&tx).await.unwrap();
    check("L125", &car.lock_version);
    car.lock_version = 1000;
    let copy = LockedCar::new_from(&car);
    check(
        "L130",
        &LockedCar::query().build(copy).get(LockedCar::lock_version),
    );
}

/// A copy's lock version is not a change: it is left to the default.
#[tokio::test]
async fn dup__test_dup_locking_column_is_not_dirty() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LockedCar::find(Id::new(loco_orm_conformance::fixtures::cars::HONDA))
        .on(&tx)
        .await
        .unwrap();
    let mut car = car.touch().on(&tx).await.unwrap();
    check("L136", &car.lock_version);
    car.lock_version += 1;
    let copy = LockedCar::new_from(&car);
    check(
        "L140",
        &!copy
            .changes()
            .iter()
            .any(|c| c.column().name() == "lock_version"),
    );
}

/// `topic.dup.readonly?` is false. A draft has no readonly state; "readonly" is a write that
/// fails, so the copy is writable when `create` does not fail (D742).
#[tokio::test]
async fn dup__test_not_readonly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    check(
        "L21",
        &Topic::new_from(&topic).create().on(&tx).await.is_err(),
    );
}

/// `Topic.new` and `topic.dup` both run `after_initialize` (D743).
#[tokio::test]
async fn dup__test_dup_after_initialize_callbacks() {
    // A draft is copied with `clone()`, which runs nothing; the copy that runs `after_initialize` is
    // `new_from`, of a stored record.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    DUP_TOPIC_INITIALIZED.store(false, Ordering::SeqCst);
    let _topic = DupTopic::new();
    check("L145", &DUP_TOPIC_INITIALIZED.load(Ordering::SeqCst));
    let stored = DupTopic::query().first().on(&tx).await.unwrap().unwrap();
    DUP_TOPIC_INITIALIZED.store(false, Ordering::SeqCst);
    let _copy = DupTopic::new_from(&stored);
    check("L148", &DUP_TOPIC_INITIALIZED.load(Ordering::SeqCst));
}
