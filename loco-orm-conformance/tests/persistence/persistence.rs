//! `persistence_test.rb`.
//!
//! Worked examples for the write path. Rails' `topic.save` has no counterpart: a
//! row is created once (`Topic::new()….create`) and changed through a changeset
//! (`topic.change()….update`), and both return the stored row. So where Rails
//! mutates `topic` in place and reads it back, a port keeps the row `update`
//! returned, or `reload`s.

use loco_orm_conformance::ar::{Account, Minivan};
use loco_orm_conformance::fixtures::{accounts, minivans, topics};
use loco_orm_conformance::models::{Minimalistic, Topic};
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :companies, :developers, :accounts, ...` (`persistence_test.rb:33`).
const FIXTURES: &[&str] = &[
    "topics",
    "companies",
    "developers",
    "accounts",
    "minimalistics",
    "authors",
    "author_addresses",
    "posts",
    "minivans",
    "clothing_items",
    "cpk_books",
    "people",
    "cars",
];

/// `Topic.find(1)`.
async fn first_topic(tx: &Transaction<'_>) -> Result<Topic> {
    Topic::find(Id::new(topics::FIRST), tx).await
}

/// `Topic#approved?`: a NULL column is not approved.
fn approved(topic: &Topic) -> bool {
    topic.approved == Some(true)
}

#[tokio::test]
async fn persistence__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new; topic.title = ...; topic.save`: there is no unsaved record, so
    // the create shape takes the title and `create` is the save.
    let created = Topic::new().title("New Topic").create(&tx).await;
    let reloaded = match created {
        Ok(topic) => topic.reload(&tx).await.map(|t| t.title),
        Err(e) => Err(e),
    };
    check("L611", &reloaded);
}

#[tokio::test]
async fn persistence__test_save_valid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert topic.save!`: `create` returning a row is the `true`.
    let saved = Topic::new().title("New Topic").create(&tx).await.is_ok();
    check("L672", &saved);
}

#[tokio::test]
async fn persistence__test_create_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create([{..}, {..}])` is two creates.
    let first = Topic::new().title("first").create(&tx).await;
    let second = Topic::new().title("second").create(&tx).await;
    let topics: Result<Vec<Topic>> = first.and_then(|a| second.map(|b| vec![a, b]));
    let topics = topics.unwrap();
    check("L728", &topics.len());
    check("L729", &topics[0].title);
}

#[tokio::test]
async fn persistence__test_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (count, sql) = capture(Topic::query().count(&tx)).await;
    check("L286", &count.map(|n| n > 0));
    check_sql("L286", &sql);
    // `Topic.delete_all` is every row: loco-orm asks to be told so (`all_rows`).
    let (deleted, sql) = capture(async {
        let _count = Topic::query().count(&tx).await;
        Topic::query().all_rows().delete_all(&tx).await
    })
    .await;
    check("L288", &deleted);
    check_sql("L288", &sql);
}

#[tokio::test]
async fn persistence__test_delete_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.delete([1, 2])`.
    let ids = [topics::FIRST, topics::SECOND].map(Id::<Topic>::new);
    let deleted = Topic::filter(Topic::id.in_list(ids)).delete_all(&tx).await;
    let remaining = match deleted {
        Ok(_) => Topic::query().count(&tx).await,
        Err(e) => Err(e),
    };
    check("L560", &remaining);
}

#[tokio::test]
async fn persistence__test_update_all_with_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = first_topic(&tx).await;
    check("L983", &first.map(|t| t.last_read));
    // `update_all(content: .., last_read: nil)`: a nullable column takes `None`.
    // Rails binds `content` as YAML (`serialize :content`), so the SQL is not
    // compared: loco-orm has no serialized columns, the stored text is the value.
    let updated = Topic::query()
        .all_rows()
        .change()
        .content("bulk updated with hash!")
        .last_read(None)
        .update_all(&tx)
        .await;
    check("L984", &updated);
    for (line, id) in [("L985", topics::FIRST), ("L986", topics::SECOND)] {
        let topic = Topic::find(Id::new(id), &tx).await;
        check(line, &topic.map(|t| t.content));
    }
    for (line, id) in [("L987", topics::FIRST), ("L988", topics::SECOND)] {
        let topic = Topic::find(Id::new(id), &tx).await;
        check(line, &topic.map(|t| t.last_read));
    }
}

/// `increment!` and `decrement!` are `change().col(Col + n)`: one atomic
/// `SET credit_limit = credit_limit + n` on the row `update` gives back, not
/// Rails' `COALESCE(.., 0) + n` and a reload, so the statements are not compared.
async fn bump(tx: &Transaction<'_>, by: i32) -> Result<Account> {
    let account = Account::find(Id::new(accounts::SIGNALS37), tx).await?;
    account
        .change()
        .credit_limit(Account::credit_limit + by)
        .update(tx)
        .await
}

#[tokio::test]
async fn persistence__test_increment_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37), &tx).await;
    check("L292", &account.map(|a| a.credit_limit));
    check("L295", &bump(&tx, 1).await.map(|a| a.credit_limit));
    // `increment(:credit_limit).increment!(:credit_limit)`: two steps, +2.
    let _ = bump(&tx, 1).await;
    check("L298", &bump(&tx, 1).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_decrement_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37), &tx).await;
    check("L564", &account.map(|a| a.credit_limit));
    check("L567", &bump(&tx, -1).await.map(|a| a.credit_limit));
    let _ = bump(&tx, -1).await;
    check("L570", &bump(&tx, -1).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_columns`: no hooks, no validation, no `updated_at`; one UPDATE.
    let topic = first_topic(&tx).await;
    let topic = match topic {
        Ok(t) => {
            t.change()
                .approved(true)
                .title("Sebastian Topic")
                .update(&tx)
                .await
        }
        Err(e) => Err(e),
    };
    let topic = topic.unwrap();
    check("L1273", &approved(&topic));
    check("L1274", &topic.title);
    let topic = topic.reload(&tx).await.unwrap();
    check("L1276", &approved(&topic));
    check("L1277", &topic.title);
}

#[tokio::test]
async fn persistence__test_update_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let topic = topic.change().approved(true).update(&tx).await;
    let topic = topic.unwrap();
    check("L1160", &approved(&topic));
    let topic = topic.reload(&tx).await.unwrap();
    check("L1162", &approved(&topic));
    let topic = topic.change().approved(false).update(&tx).await.unwrap();
    check("L1165", &!approved(&topic));
    let topic = topic.reload(&tx).await.unwrap();
    check("L1167", &!approved(&topic));
}

#[tokio::test]
async fn persistence__test_update_columns_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    // `update_columns` answers `true`; `update` answers the row, `Ok` is the truth.
    let updated = topic.change().title("New title").update(&tx).await.is_ok();
    check("L1418", &updated);
}

#[tokio::test]
async fn persistence__test_update_column_with_model_having_primary_key_other_than_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::find(minivans::COOL_FIRST.to_owned(), &tx).await;
    let minivan = match minivan {
        Ok(m) => m.change().name("sebavan").update(&tx).await,
        Err(e) => Err(e),
    };
    check("L1223", &minivan.map(|m| m.name));
}

#[tokio::test]
async fn persistence__test_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    check("L1431", &!approved(&topic));
    check("L1432", &topic.title);

    let topic = topic
        .change()
        .approved(true)
        .title("The First Topic Updated")
        .update(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L1436", &approved(&topic));
    check("L1437", &topic.title);

    let topic = topic
        .change()
        .approved(false)
        .title("The First Topic")
        .update(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L1441", &!approved(&topic));
    check("L1442", &topic.title);
    // Left out: `topic.update(id: 3)` / `update(id: 1234)`. A key column has no
    // setter (SPEC §6.3), so changing the primary key is not expressible.
}

#[tokio::test]
async fn persistence__test_update_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written_on: NaiveDateTime = "2003-12-12T23:23:00".parse().unwrap();
    let created = Topic::new()
        .title("Another New Topic")
        .written_on(written_on)
        .create(&tx)
        .await;
    let reloaded = match created {
        Ok(t) => t.reload(&tx).await,
        Err(e) => Err(e),
    };
    let reloaded = reloaded.unwrap();
    check("L769", &reloaded.title);
    let updated = reloaded
        .change()
        .title("Updated topic")
        .update(&tx)
        .await
        .unwrap();
    let again = updated.reload(&tx).await;
    check("L776", &again.map(|t| t.title));
}

#[tokio::test]
async fn persistence__test_save_null_string_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The text "null" is stored as text, not as NULL.
    let topic = first_topic(&tx).await.unwrap();
    let topic = topic
        .change()
        .title("null")
        .author_name("null")
        .update(&tx)
        .await
        .unwrap();
    let topic = topic.reload(&tx).await.unwrap();
    check("L696", &topic.title);
    check("L697", &topic.author_name);
}

#[tokio::test]
async fn persistence__test_save_for_record_with_only_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Minimalistic.new.save`: a row with nothing set is `DEFAULT VALUES`.
    let saved = Minimalistic::new().create(&tx).await.is_ok();
    check("L710", &saved);
}

#[tokio::test]
async fn persistence__test_find_raises_record_not_found_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Topic::find(Id::new(99999), &tx).await;
    check_err("L958", &found);
}

#[tokio::test]
async fn persistence__test_destroy_raises_record_not_found_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.destroy(99999)` finds, then deletes: the class-level verb is `find` +
    // `delete`, and it is `find` that raises.
    let destroyed = match Topic::find(Id::new(99999), &tx).await {
        Ok(topic) => topic.delete(&tx).await,
        Err(e) => Err(e),
    };
    check_err("L966", &destroyed);
}

#[tokio::test]
async fn persistence__test_class_level_delete_with_invalid_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.delete(nil)` / `delete([])`: an empty id list is an empty `IN`, which
    // loco-orm sends as a statement; Rails sends none (`assert_no_queries`).
    let none: [Id<Topic>; 0] = [];
    let (deleted, sql) = capture(Topic::filter(Topic::id.in_list(none)).delete_all(&tx)).await;
    check("L1549", &sql.statements.len());
    let _ = deleted;
}
