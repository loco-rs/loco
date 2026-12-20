//! Unit DY (D240): the `test_rollback_dirty_changes*` rows of `transactions_test.rb`.
//!
//! Rails keeps `topic.changes` across a rollback because the record restores its dirty state.
//! A write here answers a `Saved` (what it changed); after the rollback `Saved::rolled_back`
//! is the changeset the record is dirty with again, over the row as it was, and `and_then`
//! takes two saves of one transaction together.

use loco_orm::Saved;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

/// `topic.changes["title"]`: `[was, now]`.
fn title_change(change: Option<(Option<String>, Option<String>)>) -> Vec<Option<String>> {
    change.map_or_else(Vec::new, |(was, now)| vec![was, now])
}

/// `topic.update(title: ..)`.
async fn update_title(topic: Topic, title: &str, db: &impl Primary) -> Result<Saved<Topic>> {
    topic
        .change()
        .set(Topic::title, Some(title.to_owned()))
        .update_saved()
        .on(db)
        .await
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIFTH)).on(&tx).await.unwrap();
    // `ActiveRecord::Base.transaction { topic.update(title: ..); raise ActiveRecord::Rollback }`.
    let saved = tx
        .transaction(async |sp| {
            let saved = update_title(topic.clone(), "Ruby on Rails", sp).await?;
            sp.set_rollback_only();
            Ok::<_, Error>(saved)
        })
        .await
        .unwrap();
    let dirty = saved.rolled_back(topic);
    check("L221", &title_change(dirty.attribute_change(Topic::title)));
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_multiple_saves() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIFTH)).on(&tx).await.unwrap();
    let saved = tx
        .transaction(async |sp| {
            let first = update_title(topic.clone(), "Ruby on Rails", sp).await?;
            let second = update_title(Clone::clone(&*first), "Another Title", sp).await?;
            sp.set_rollback_only();
            Ok::<_, Error>(first.and_then(second))
        })
        .await
        .unwrap();
    let dirty = saved.rolled_back(topic);
    check("L348", &title_change(dirty.attribute_change(Topic::title)));
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_then_retry_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIFTH)).on(&tx).await.unwrap();
    let saved = tx
        .transaction(async |sp| {
            let saved = update_title(topic.clone(), "Ruby on Rails", sp).await?;
            sp.set_rollback_only();
            Ok::<_, Error>(saved)
        })
        .await
        .unwrap();
    let dirty = saved.rolled_back(topic);
    check("L360", &title_change(dirty.attribute_change(Topic::title)));
    // `assert topic.save`.
    let retried = dirty.update_saved().on(&tx).await.unwrap();
    check("L362", &retried.has_saved_changes());
    check("L364", &title_change(retried.saved_change_to(Topic::title)));
    let reloaded = Topic::find(Id::new(topics::FIFTH)).on(&tx).await.unwrap();
    check("L365", &reloaded.title);
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_then_retry_save_on_new_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic = Topic.new(title: "Ruby on Rails")`: a create shape, still new after the rollback.
    let draft = || Topic::new().set(Topic::title, "Ruby on Rails");
    tx.transaction(async |sp| {
        draft().create().on(sp).await?;
        sp.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    check(
        "L377",
        &title_change(draft().attribute_change(Topic::title)),
    );
    // `assert topic.save`.
    let created = draft().create_saved().on(&tx).await.unwrap();
    check("L379", &created.has_saved_changes());
    check("L381", &title_change(created.saved_change_to(Topic::title)));
    let reloaded = Topic::find(created.id).on(&tx).await.unwrap();
    check("L382", &reloaded.title);
}

/// Every statement the pool sends from now on, transaction control included.
fn record_statements(db: &Db) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.sql().trim().to_owned());
    });
    seen
}

/// `assert_queries_match(pattern)`: Rails records `nil` when a statement matches.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole helper on purpose; test code"
)]
fn matched(seen: &std::sync::Mutex<Vec<String>>, patterns: &[&str]) -> Option<String> {
    let seen = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let hit = seen.iter().any(|s| {
        let s = s.to_lowercase();
        patterns.iter().any(|p| s.contains(&p.to_lowercase()))
    });
    (!hit).then(|| format!("no statement matched {patterns:?}: {seen:?}"))
}

#[tokio::test]
async fn transactions__test_accessing_raw_connection_materializes_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let seen = record_statements(cx.db());
    // `Topic.transaction { Topic.lease_connection.raw_connection }`.
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.raw_connection().await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L1557", &matched(&seen, &["BEGIN", "COMMIT"]));
}

#[tokio::test]
async fn transactions__test_accessing_raw_connection_disables_lazy_transactions() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.lease_connection.raw_connection`.
    let _ = cx.db().raw_connection();
    let seen = record_statements(cx.db());
    // `Topic.transaction { }`: an empty block, whose `BEGIN` is no longer put off.
    cx.db()
        .transaction::<_, _, Error>(async |_| Ok(()))
        .await
        .unwrap();
    check("L1565", &matched(&seen, &["BEGIN", "COMMIT"]));
}
