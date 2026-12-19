//! `transaction_callbacks_test.rb`, rows the manifest marks `compile-fail` that are in fact
//! expressible at run time.
use loco_orm_conformance::ar::{take_events, TopicOnDestroyOrUpdate};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :owners, :pets` (`transaction_callbacks_test.rb:7`).
const FIXTURES: &[&str] = &["topics", "owners", "pets"];

/// `TopicWithCallbacksOnDestroy.history`: the commit-on-destroy events, as Rails names them.
fn commit_on_destroy(events: &[String]) -> Vec<Sym> {
    events
        .iter()
        .filter(|e| *e == "commit:destroy")
        .map(|_| Sym::new("commit_on_destroy"))
        .collect()
}

/// `topic.save` then `Topic.transaction { topic.destroy; topic.destroy }`: the second
/// delete in the same transaction finds no row and fires nothing, so one commit callback.
#[tokio::test]
async fn transaction_callbacks__test_trigger_once_on_multiple_deletions_in_a_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = TopicOnDestroyOrUpdate::new()
        .create()
        .on(cx.db())
        .await
        .unwrap();
    take_events();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let first = topic.clone().destroy().on(tx).await;
            let second = topic.destroy().on(tx).await;
            Ok((first.is_ok(), second.is_ok()))
        })
        .await
        .unwrap();
    check("L814", &commit_on_destroy(&take_events()));
}
