//! `transaction_callbacks_test.rb` `test_set_callback_with_on` (`spec-gap:12.16`, queue 205, D2521). Rails mutates
//! the class's callback chain at run time (`skip_callback`, `set_callback(.., on: :update)`); `Db::set_callback` /
//! `skip_callback` are that chain for a pool. The two named callbacks of `TopicWithCallbacksOnUpdate` are
//! registered on the pool the way the class body declares them (`after_commit :one, on: :update` then
//! `after_update_commit :two`), and the history is the class-level `history`.
use std::sync::{Arc, Mutex};

use loco_orm::{CallbackPhase, Op};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

type History = Arc<Mutex<Vec<&'static str>>>;

fn declare(db: &loco_orm::Db, name: &'static str, history: &History) {
    let history = history.clone();
    db.set_callback::<Topic>(
        CallbackPhase::AfterCommit,
        name,
        Some(Op::Update),
        move |_, _| {
            history.lock().unwrap().push(name);
        },
    );
}

fn seen(history: &History) -> Vec<Sym> {
    history
        .lock()
        .unwrap()
        .iter()
        .map(|n| Sym::new(n))
        .collect()
}

#[tokio::test]
async fn transaction_callbacks__test_set_callback_with_on() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let history: History = Arc::default();
    declare(db, "after_commit_on_update_1", &history);
    declare(db, "after_commit_on_update_2", &history);

    let topic = Topic::new().title("New topic").create(db).await.unwrap();
    check("L1071", &seen(&history));

    topic
        .clone()
        .change()
        .title("Updated topic 1")
        .update(db)
        .await
        .unwrap();
    check("L1075", &seen(&history));

    db.skip_callback::<Topic>(CallbackPhase::AfterCommit, "after_commit_on_update_2");
    topic
        .change()
        .title("Updated topic 2")
        .update(db)
        .await
        .unwrap();
    check("L1080", &seen(&history));

    declare(db, "after_commit_on_update_2", &history);
    let topic = Topic::new().title("New topic").create(db).await.unwrap();
    topic
        .change()
        .title("Updated topic 3")
        .update(db)
        .await
        .unwrap();
    check("L1087", &seen(&history));
}
