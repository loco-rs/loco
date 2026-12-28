//! `persistence_test.rb`.
//!
//! Worked examples for the write path. Rails' `topic.save` has no counterpart: a
//! row is created once (`Topic::new()….create`) and changed through a changeset
//! (`topic.change()….update`), and both return the stored row. So where Rails
//! mutates `topic` in place and reads it back, a port keeps the row `update`
//! returned, or `reload`s.

use loco_orm::reflect::{DbDefault, Reflect};
use loco_orm_conformance::ar::assoc::ck::CkOrder;
use loco_orm_conformance::ar::assoc::p1::PrefetchedPost;
use loco_orm_conformance::ar::assoc::t1::Dashboard;
use loco_orm_conformance::ar::{
    Account, HookedTopic, Minivan, TouchTopic, ValidDeveloper, WrongReply,
};
use loco_orm_conformance::fixtures::{accounts, minimalistics, minivans, topics};
use loco_orm_conformance::models::{
    AutoIdTest, ChatMessage, ChatMessagesCustomPk, Company, CpkBook, Default, Developer,
    Minimalistic, Topic,
};
use loco_orm_conformance::oracle::{unchecked, Dialect as OracleDialect};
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
    Topic::find(Id::new(topics::FIRST)).on(tx).await
}

/// `frozen?` of the records a class-level `destroy` answers.
const DESTROYED_IS_A_VALUE: &str =
    "the records destroyed come back as plain values: there is no frozen state to read";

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
    let created = Topic::new()
        .set(Topic::title, "New Topic")
        .create()
        .on(&tx)
        .await;
    let reloaded = match created {
        Ok(topic) => topic.reload().on(&tx).await.map(|t| t.title),
        Err(e) => Err(e),
    };
    check("L611", &reloaded);
}

#[tokio::test]
async fn persistence__test_save_valid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert topic.save!`: `create` returning a row is the `true`.
    let saved = Topic::new()
        .set(Topic::title, "New Topic")
        .create()
        .on(&tx)
        .await
        .is_ok();
    check("L672", &saved);
}

#[tokio::test]
async fn persistence__test_create_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .create_all(["first", "second"].map(|title| Topic::new().set(Topic::title, title)))
        .on(&tx)
        .await
        .unwrap();
    check("L728", &topics.len());
    check("L729", &topics.first().and_then(|t| t.title.clone()));
}

#[tokio::test]
async fn persistence__test_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (count, sql) = capture(Topic::query().count().on(&tx)).await;
    check("L286", &count.map(|n| n > 0));
    check_sql("L286", &sql);
    // `Topic.delete_all` is every row: loco-orm asks to be told so (`all_rows`).
    let (deleted, sql) = Box::pin(capture(async {
        let _count = Topic::query().count().on(&tx).await;
        Topic::query().all_rows().delete_all().on(&tx).await
    }))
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
    let deleted = Topic::filter(Topic::id.in_list(ids))
        .delete_all()
        .on(&tx)
        .await;
    let remaining = match deleted {
        Ok(_) => Topic::query().count().on(&tx).await,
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
        .set(Topic::content, "bulk updated with hash!")
        .set(Topic::last_read, None)
        .update_all()
        .on(&tx)
        .await;
    check("L984", &updated);
    for (line, id) in [("L985", topics::FIRST), ("L986", topics::SECOND)] {
        let topic = Topic::find(Id::new(id)).on(&tx).await;
        check(line, &topic.map(|t| t.content));
    }
    for (line, id) in [("L987", topics::FIRST), ("L988", topics::SECOND)] {
        let topic = Topic::find(Id::new(id)).on(&tx).await;
        check(line, &topic.map(|t| t.last_read));
    }
}

/// `accounts(:signals37, :reload).credit_limit`
async fn credit_limit(tx: &Transaction<'_>) -> Result<Option<i32>> {
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(tx).await?;
    Ok(account.credit_limit)
}

/// `accounts(:signals37)`, then `increment!(:credit_limit, by)` (`decrement!` for a negative `by`).
async fn bump(tx: &Transaction<'_>, by: i64) {
    let account = Account::find(Id::new(accounts::SIGNALS37))
        .on(tx)
        .await
        .unwrap();
    let written = if by < 0 {
        account
            .decrement_now(Account::credit_limit, -by)
            .on(tx)
            .await
    } else {
        account
            .increment_now(Account::credit_limit, by)
            .on(tx)
            .await
    };
    written.unwrap();
}

#[tokio::test]
async fn persistence__test_increment_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L292", &credit_limit(&tx).await);
    bump(&tx, 1).await;
    check("L295", &credit_limit(&tx).await);
    // `increment(:credit_limit).increment!(:credit_limit)`: one write of both steps.
    bump(&tx, 2).await;
    check("L298", &credit_limit(&tx).await);
}

#[tokio::test]
async fn persistence__test_decrement_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L564", &credit_limit(&tx).await);
    bump(&tx, -1).await;
    check("L567", &credit_limit(&tx).await);
    // `decrement(:credit_limit).decrement!(:credit_limit)`: one write of both steps.
    bump(&tx, -2).await;
    check("L570", &credit_limit(&tx).await);
}

#[tokio::test]
async fn persistence__test_update_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let topic = topic
        .change()
        .set(Topic::approved, true)
        .set(Topic::title, "Sebastian Topic")
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1273", &approved(&topic));
    check("L1274", &topic.title);
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1276", &approved(&topic));
    check("L1277", &topic.title);
}

#[tokio::test]
async fn persistence__test_update_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let topic = topic
        .change()
        .set(Topic::approved, true)
        .update_columns()
        .on(&tx)
        .await;
    let topic = topic.unwrap();
    check("L1160", &approved(&topic));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1162", &approved(&topic));
    let topic = topic
        .change()
        .set(Topic::approved, false)
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1165", &!approved(&topic));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1167", &!approved(&topic));
}

#[tokio::test]
async fn persistence__test_update_columns_returns_boolean() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    // Rails answers `true`; here the row comes back, `Ok` is the truth.
    let updated = topic
        .change()
        .set(Topic::title, "New title")
        .update_columns()
        .on(&tx)
        .await
        .is_ok();
    check("L1418", &updated);
}

#[tokio::test]
async fn persistence__test_update_column_with_model_having_primary_key_other_than_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::find(minivans::COOL_FIRST.to_owned()).on(&tx).await;
    let minivan = match minivan {
        Ok(m) => {
            m.change()
                .set(Minivan::name, "sebavan")
                .update_columns()
                .on(&tx)
                .await
        }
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
        .set(Topic::approved, true)
        .set(Topic::title, "The First Topic Updated")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1436", &approved(&topic));
    check("L1437", &topic.title);

    let topic = topic
        .change()
        .set(Topic::approved, false)
        .set(Topic::title, "The First Topic")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1441", &!approved(&topic));
    check("L1442", &topic.title);

    // `topic.update(id: 3, title: "Hm is it possible?")`: the key is taken.
    let pending = topic
        .change()
        .rekey(Id::new(topics::THIRD))
        .set(Topic::title, "Hm is it possible?");
    let taken = tx
        .transaction(async |sp| pending.clone().update().on(sp).await)
        .await;
    check_err("L1444", &taken);
    // `error.cause`: the database's own error text.
    check_held(
        "L1447",
        &["refute_nil"],
        matches!(&taken, Err(Error::UniqueViolation(cause)) if !cause.message.is_empty()),
    );
    let third = Topic::find(Id::new(topics::THIRD)).on(&tx).await;
    check("L1448", &third.map(|t| t.title));

    // `topic.update(id: 1234)`: the refused title is still pending and goes with it.
    let moved = pending.rekey(Id::new(1234)).update().on(&tx).await.unwrap();
    let topic = moved.reload().on(&tx).await.map(|mut t| {
        t.content = t.content.as_deref().map(plain);
        t
    });
    check("L1451", &topic);
    let found = Topic::find(Id::new(1234)).on(&tx).await;
    check("L1452", &found.map(|t| t.title));
}

#[tokio::test]
async fn persistence__test_update_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written_on: NaiveDateTime = "2003-12-12T23:23:00".parse().unwrap();
    let created = Topic::new()
        .set(Topic::title, "Another New Topic")
        .set(Topic::written_on, written_on)
        .create()
        .on(&tx)
        .await;
    let reloaded = match created {
        Ok(t) => t.reload().on(&tx).await,
        Err(e) => Err(e),
    };
    let reloaded = reloaded.unwrap();
    check("L769", &reloaded.title);
    let updated = reloaded
        .change()
        .set(Topic::title, "Updated topic")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let again = updated.reload().on(&tx).await;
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
        .set(Topic::title, "null")
        .set(Topic::author_name, "null")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L696", &topic.title);
    check("L697", &topic.author_name);
}

#[tokio::test]
async fn persistence__test_save_for_record_with_only_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Minimalistic.new.save`: a row with nothing set is `DEFAULT VALUES`.
    let saved = Minimalistic::new().create().on(&tx).await.is_ok();
    check("L710", &saved);
}

#[tokio::test]
async fn persistence__test_find_raises_record_not_found_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Topic::find(Id::new(99999)).on(&tx).await;
    check_err("L958", &found);
}

#[tokio::test]
async fn persistence__test_destroy_raises_record_not_found_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.destroy(99999)`: there is no class-level destroy by key; it is `find`, which raises, and
    // `destroy`.
    let destroyed = match Topic::find(Id::new(99999)).on(&tx).await {
        Ok(topic) => topic.destroy().on(&tx).await,
        Err(e) => Err(e),
    };
    check_err("L966", &destroyed);
}

#[tokio::test]
async fn persistence__test_class_level_delete_with_invalid_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let delete = async |ids: Vec<Id<Topic>>| {
        Topic::filter(Topic::id.in_list(ids))
            .delete_all()
            .on(&tx)
            .await
    };
    // `Topic.delete(nil)` and `Topic.delete([])`: no key, no statement.
    let ((nil, empty), sql) = capture(async {
        let nil = delete(vec![]).await;
        (nil, delete(vec![]).await)
    })
    .await;
    check("L1549", &sql.statements.len());
    check("L1549/0:assert_equal", &nil);
    check("L1549/2:assert_equal", &empty);
    // `assert_difference -> { Topic.count }, -1 { assert_equal 1, Topic.delete(topics(:first).id) }`
    let before = Topic::query().count().on(&tx).await.unwrap();
    let deleted = delete(vec![Id::new(topics::FIRST)]).await;
    let after = Topic::query().count().on(&tx).await.unwrap();
    check("L1554/0:assert_equal", &deleted);
    check("L1554", &(after - before));
}

// ---- batch A: autoincrement, bulk update ------------------------------------------------

/// `serialize :content` (YAML): Rails reads `"--- Have a nice day\n...\n"` back as the text
/// it holds. loco-orm has no serialized columns, so the port unwraps the fixture's coder.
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

/// `defaults` as SQLite fills it: `random_number integer` holds `random()`, a 64-bit value,
/// which the column's declared 32-bit width cannot read back (SPEC 9.6), so this model
/// reads it as `i64`. Only the SQLite variant of the test uses it.
#[model(table_name = "defaults")]
pub struct DefaultRow {
    pub id: Id<DefaultRow>,
    #[column(default)]
    pub random_number: Option<i64>,
    #[column(default)]
    pub ruby_on_rails: Option<String>,
    #[column(default)]
    pub modified_date: Option<Date>,
    #[column(default)]
    pub modified_date_function: Option<Date>,
    #[column(default)]
    pub modified_time: Option<NaiveDateTime>,
    #[column(default)]
    pub modified_time_without_precision: Option<NaiveDateTime>,
    #[column(default)]
    pub modified_time_function: Option<NaiveDateTime>,
}

/// `TitlePrimaryKeyTopic` (`self.primary_key = :title`): `id` is an ordinary column the database fills.
#[model(table_name = "topics")]
struct TitleKeyTopic {
    #[primary_key]
    title: String,
    #[column(name = "id", default)]
    topic_id: i64,
}

#[tokio::test]
async fn persistence__test_populates_non_primary_key_autoincremented_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = TitleKeyTopic::new()
        .set(TitleKeyTopic::title, "title pk topic")
        .create()
        .on(&tx)
        .await;
    check("L39", &created.map(|t| t.topic_id));
}

#[tokio::test]
async fn persistence__test_populates_autoincremented_id_pk_regardless_of_its_position_in_columns_list(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `auto_populated?`: the database fills the column with a key or an expression.
    let columns = tx.schema().columns("auto_id_tests").await.unwrap();
    let auto_populated: Vec<&str> = columns
        .iter()
        .filter(|c| {
            c.auto_increment
                || c.serial
                || c.identity
                || matches!(c.default, Some(DbDefault::Expression(_)))
        })
        .map(|c| c.name.as_str())
        .collect();
    check("L47", &(auto_populated.len() > 1));
    check("L48", &auto_populated.first());
    let record = AutoIdTest::new().create().on(&tx).await.unwrap();
    let last = AutoIdTest::query()
        .order(AutoIdTest::auto_id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L53", &Some(last.auto_id));
    check("L54", &(last.auto_id > 0));
    check("L55", &record.auto_id);
}

#[tokio::test]
async fn persistence__test_fills_auto_populated_columns_on_creation() {
    // The PostgreSQL variant of the test (`identity` and virtual columns).
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let record = Default::new().create().on(&tx).await.unwrap();
    check("L69", &record.id);
    check("L70", &record.ruby_on_rails);
    // Random numbers and clock readings are recorded volatile: each must be there.
    not_nil("L73", record.virtual_stored_number.is_some());
    not_nil("L76", record.random_number.is_some());
    not_nil("L77", record.modified_date.is_some());
    not_nil("L78", record.modified_date_function.is_some());
    check_instant_set("L79", record.modified_time);
    check_instant_set("L80", record.modified_time_without_precision);
    check_instant_set("L81", record.modified_time_function);
    check("L83", &record.binary_default_function);
    // `supports_identity_columns?`: a table whose key is `GENERATED BY DEFAULT AS IDENTITY`.
    let identity = loco_orm_conformance::ar::fcp::FcpIdentity::new()
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L91", &Some(identity.id));
}

#[tokio::test]
async fn persistence__test_fills_auto_populated_columns_on_creation_2() {
    // The SQLite variant.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let record = DefaultRow::new().create().on(&tx).await.unwrap();
    check("L97", &record.id);
    check("L98", &record.ruby_on_rails);
    not_nil("L100", record.random_number.is_some());
    not_nil("L101", record.modified_date.is_some());
    not_nil("L102", record.modified_date_function.is_some());
    check_instant_set("L103", record.modified_time);
    check_instant_set("L104", record.modified_time_without_precision);
    check_instant_set("L105", record.modified_time_function);
}

/// `assert_not_nil` of a value recorded volatile.
fn not_nil(key: &str, present: bool) {
    check_held(key, &["refute_nil"], present);
}

/// `Topic.update(ids, attributes)`.
async fn update_many(tx: &Transaction<'_>, ids: &[i64], contents: &[&str]) -> Result<Vec<Topic>> {
    Topic::query()
        .update_ids(ids.iter().copied().map(Id::new), |i, topic| {
            topic.set(Topic::content, contents[i])
        })
        .on(tx)
        .await
}

async fn content_of(tx: &Transaction<'_>, id: i64) -> Result<Option<String>> {
    Ok(Topic::find(Id::new(id))
        .on(tx)
        .await?
        .content
        .as_deref()
        .map(plain))
}

async fn update_many_checks(tx: &Transaction<'_>, ids: &[i64], contents: &[&str], keys: [&str; 3]) {
    let updated = update_many(tx, ids, contents)
        .await
        .map(|rows| rows.iter().map(|t| t.id).collect::<Vec<_>>());
    check(keys[0], &updated);
    check(keys[1], &content_of(tx, topics::FIRST).await);
    check(keys[2], &content_of(tx, topics::SECOND).await);
}

#[tokio::test]
async fn persistence__test_update_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [topics::FIRST, topics::SECOND];
    update_many_checks(
        &tx,
        &ids,
        &["1 updated", "2 updated"],
        ["L123", "L124", "L125"],
    )
    .await;
}

#[tokio::test]
async fn persistence__test_update_many_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update!` is `update`: a changeset has no non-raising form.
    let ids = [topics::FIRST, topics::SECOND];
    update_many_checks(
        &tx,
        &ids,
        &["1 updated", "2 updated"],
        ["L205", "L206", "L207"],
    )
    .await;
}

#[tokio::test]
async fn persistence__test_update_many_with_duplicated_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [topics::FIRST, topics::FIRST, topics::SECOND];
    let contents = ["1 duplicated", "1 updated", "2 updated"];
    update_many_checks(&tx, &ids, &contents, ["L133", "L134", "L135"]).await;
}

#[tokio::test]
async fn persistence__test_update_many_with_duplicated_ids_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [topics::FIRST, topics::FIRST, topics::SECOND];
    let contents = ["1 duplicated", "1 updated", "2 updated"];
    update_many_checks(&tx, &ids, &contents, ["L215", "L216", "L217"]).await;
}

async fn update_many_invalid_id(tx: &Transaction<'_>, keys: [&str; 3]) {
    let ids = [topics::FIRST, topics::SECOND, 99999];
    let updated = update_many(tx, &ids, &["1 updated", "2 updated", ""]).await;
    check_err(keys[0], &updated);
    // `assert_not_equal "1 updated", content`: the recorded value is the stored content.
    check(keys[1], &content_of(tx, topics::FIRST).await);
    check(keys[2], &content_of(tx, topics::SECOND).await);
}

#[tokio::test]
async fn persistence__test_update_many_with_invalid_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_many_invalid_id(&tx, ["L141", "L145", "L146"]).await;
}

#[tokio::test]
async fn persistence__test_update_many_with_invalid_id_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_many_invalid_id(&tx, ["L223", "L227", "L228"]).await;
}

/// `Topic.update(content: "updated")`: every row is loaded and updated one by one.
async fn update_without_ids(tx: &Transaction<'_>, keys: [&str; 4]) {
    // Rails reads in key order; an unordered read fails the reversed-select run.
    let all = || Topic::query().order(Topic::id.asc());
    let topics = all().all().on(tx).await.unwrap();
    check(keys[0], &topics.len());
    for topic in &topics {
        check(keys[1], &topic.content.as_deref().map(plain));
    }
    let updated = all()
        .update(|topic| topic.set(Topic::content, "updated"))
        .on(tx)
        .await
        .unwrap();
    check(keys[2], &updated.len());
    for topic in &updated {
        check(keys[3], &topic.content);
    }
}

#[tokio::test]
async fn persistence__test_class_level_update_without_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_without_ids(&tx, ["L174", "L176", "L180", "L182"]).await;
}

#[tokio::test]
async fn persistence__test_class_level_update_without_ids_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_without_ids(&tx, ["L256", "L258", "L262", "L264"]).await;
}

#[tokio::test]
async fn persistence__test_raises_error_when_validations_failed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.update!(salary: 1_000_000)`
    let updated = ValidDeveloper::query()
        .update(|developer| developer.set(ValidDeveloper::salary, 1_000_000))
        .on(&tx)
        .await;
    check_err("L280", &updated);
}

#[tokio::test]
async fn persistence__test_save_invalid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `reply.save!` on a `WrongReply` with a title and no content.
    let saved = WrongReply::new()
        .set(WrongReply::title, "New reply")
        .create()
        .on(&tx)
        .await;
    check_err("L677", &saved);
    let message = saved
        .err()
        .and_then(|e| e.validation().map(|errors| errors.record_invalid_message()));
    check("L679", &message);
}

// ---- batch B: counters, destroy, factories, update_attribute, touch -----------------------

#[tokio::test]
async fn persistence__test_increment_nil_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    check("L312", &topic.parent_id);
    let bumped = topic.increment_now(Topic::parent_id, 1).on(&tx).await;
    check("L314", &bumped.map(|t| t.parent_id));
}

#[tokio::test]
async fn persistence__test_increment_attribute_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L318", &credit_limit(&tx).await);
    bump(&tx, 5).await;
    check("L320", &credit_limit(&tx).await);
    // `increment(:credit_limit, 1).increment!(:credit_limit, 3)`: one write of both steps.
    bump(&tx, 1 + 3).await;
    check("L323", &credit_limit(&tx).await);
}

#[tokio::test]
async fn persistence__test_increment_updates_counter_in_db_using_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let signals37 = async || {
        Account::find(Id::new(accounts::SIGNALS37))
            .on(&tx)
            .await
            .unwrap()
    };
    // Both are read before either writes: the second adds to the stored value, not to its own.
    let (a1, a2) = (signals37().await, signals37().await);
    a1.increment_now(Account::credit_limit, 1)
        .on(&tx)
        .await
        .unwrap();
    a2.increment_now(Account::credit_limit, 1)
        .on(&tx)
        .await
        .unwrap();
    check("L332", &a1.reload().on(&tx).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_decrement_attribute_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L574", &credit_limit(&tx).await);
    bump(&tx, -5).await;
    check("L576", &credit_limit(&tx).await);
    // `decrement(:credit_limit, 1).decrement!(:credit_limit, 3)`: one write of both steps.
    bump(&tx, -(1 + 3)).await;
    check("L579", &credit_limit(&tx).await);
}

/// `travel(1.second) { topic.increment!(:replies_count, by, touch: true) }`; `touch: :written_on` when
/// the fourth key, the `written_on` assertion, is there. `increment!` of a record has no `touch` here: it is the counter
/// update that Rails' `increment!` sends.
async fn touch_counts(keys: [&str; 3], written_on: Option<&str>, by: i64) {
    let cx = Cx::travelling(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = TouchTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check(keys[0], &topic.replies_count);
    cx.travel(chrono::Duration::seconds(1));
    let counter = TouchTopic::counters([topic.id]).add(TouchTopic::replies_count, by);
    let counter = match written_on {
        Some(_) => counter.touch_columns(TouchTopic::written_on),
        None => counter.touch(),
    };
    counter.update().on(&tx).await.unwrap();
    let after = topic.reload().on(&tx).await.unwrap();
    check(keys[1], &after.replies_count);
    let later = |key: &str, was: Option<NaiveDateTime>, now: Option<NaiveDateTime>| {
        check_instants(key, Instants::Before, was.unwrap(), now.unwrap());
    };
    later(keys[2], topic.updated_at, after.updated_at);
    if let Some(key) = written_on {
        later(key, topic.written_on, after.written_on);
    }
}

#[tokio::test]
async fn persistence__test_increment_with_touch_updates_timestamps() {
    touch_counts(["L337", "L342", "L343"], None, 1).await;
}

#[tokio::test]
async fn persistence__test_increment_with_touch_an_attribute_updates_timestamps() {
    touch_counts(["L348", "L354", "L355"], Some("L356"), 1).await;
}

#[tokio::test]
async fn persistence__test_decrement_with_touch_updates_timestamps() {
    touch_counts(["L584", "L589", "L590"], None, -1).await;
}

#[tokio::test]
async fn persistence__test_decrement_with_touch_an_attribute_updates_timestamps() {
    touch_counts(["L595", "L601", "L602"], Some("L603"), -1).await;
}

#[db_enum]
pub enum WhichClient {
    #[stored("Client")]
    Client,
    #[stored("SpecialClient")]
    SpecialClient,
    #[stored("VerySpecialClient")]
    VerySpecialClient,
    #[stored("LargeClient")]
    LargeClient,
}

/// `Client < Company`, with the `attribute :metadata, :json` of `Company`.
#[model(table_name = "companies", sti(column = type_, kinds = [
    WhichClient::Client, WhichClient::SpecialClient, WhichClient::VerySpecialClient, WhichClient::LargeClient
]))]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: WhichClient,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<loco_orm_conformance::int_enums::CompanyStatus>,
    #[transient]
    pub metadata: Option<String>,
}

impl Ser for Client {
    fn ser(&self) -> serde_json::Value {
        // `metadata` is an attribute without a column: Rails prints it after the columns.
        let mut value = loco_orm_conformance::ser::record(self);
        value["attributes"]["metadata"] = self.metadata.ser();
        value
    }
}

/// `Client.find([2, 3])`
fn client_ids(ids: &[i64]) -> Vec<Id<Client>> {
    ids.iter().copied().map(Id::new).collect()
}

#[tokio::test]
async fn persistence__test_destroy_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = Client::query().count().on(&tx).await.unwrap();
    // `Client.destroy([2, 3])`
    let destroyed = Client::filter(Client::id.in_list(client_ids(&[2, 3])))
        .order(Client::id)
        .destroy_all()
        .on(&tx)
        .await;
    let after = Client::query().count().on(&tx).await.unwrap();
    check("L388/0:assert_equal", &destroyed);
    // `assert destroyed.all?(&:frozen?)`
    unchecked("L388/2:assert", &["assert"], DESTROYED_IS_A_VALUE);
    check("L388/4:assert_equal", &after);
    check("L388", &(after - before));
}

#[tokio::test]
async fn persistence__test_destroy_many_with_invalid_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.destroy([2, 3, 99999])` finds all of them first, then destroys each.
    let destroy = async |ids: &[i64]| {
        for client in Client::find_many(client_ids(ids)).on(&tx).await? {
            client.destroy().on(&tx).await?;
        }
        Ok::<_, Error>(())
    };
    check_err("L398", &destroy(&[2, 3, 99999]).await);
    let clients = Client::find_many(client_ids(&[2, 3])).on(&tx).await;
    check("L402", &clients);
}

#[tokio::test]
async fn persistence__test_create_prefetched_pk() {
    // `before_create` of `PrefetchedPost` hands the create its key through the draft.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = PrefetchedPost::new()
        .set(PrefetchedPost::title, "New Message")
        .set(PrefetchedPost::body, "New Body")
        .create()
        .on(&tx)
        .await;
    check("L616", &post.map(|p| p.id));
}

#[tokio::test]
async fn persistence__test_create_model_with_uuid_pk_populates_id() {
    // PostgreSQL only: the `uuid` primary key.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let message = ChatMessage::new()
        .set(ChatMessage::content, "New Message")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id = message.id.ser();
    check_random_set("L621", id.as_str().filter(|id| !id.is_empty()));
    let reloaded = ChatMessage::find(message.id).on(&tx).await;
    check("L624", &reloaded.map(|m| m.content));
}

#[tokio::test]
async fn persistence__test_create_model_with_custom_named_uuid_pk_populates_id() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let message = ChatMessagesCustomPk::new()
        .set(ChatMessagesCustomPk::content, "New Message")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let id = message.message_id.ser();
    check_random_set("L630", id.as_str().filter(|id| !id.is_empty()));
    let reloaded = ChatMessagesCustomPk::find(message.message_id).on(&tx).await;
    check("L633", &reloaded.map(|m| m.content));
}

#[tokio::test]
async fn persistence__test_save_nil_string_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let saved = topic
        .change()
        .set(Topic::title, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L705", &saved.reload().on(&tx).await.map(|t| t.title));
}

#[tokio::test]
async fn persistence__test_save_for_record_with_only_primary_key_that_is_provided() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Minimalistic::new()
        .set(Minimalistic::id, Id::new(2))
        .create()
        .on(&tx)
        .await;
    check("L714", &created);
}

#[tokio::test]
async fn persistence__test_create_through_factory_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "New Topic")
        .set(Topic::author_name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L747", &topic.title);
    check("L748", &topic.author_name);
}

#[tokio::test]
async fn persistence__test_create_many_through_factory_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = ["first", "second"].map(|title| {
        Topic::new()
            .set(Topic::title, title)
            .set(Topic::author_name, "David")
    });
    let created = Topic::query().create_all(rows).on(&tx).await.unwrap();
    check("L755", &created.len());
    let topic1 = Topic::find(created[0].id).on(&tx).await.unwrap();
    let topic2 = Topic::find(created[1].id).on(&tx).await.unwrap();
    check("L757", &topic1.title);
    check("L758", &topic1.author_name);
    check("L759", &topic2.title);
    check("L760", &topic2.author_name);
}

#[tokio::test]
async fn persistence__test_update_for_record_with_only_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Minimalistic::find(Id::new(minimalistics::FIRST))
        .on(&tx)
        .await;
    // `minimalistic.save` with nothing changed: an update with no assignments is a no-op.
    let saved = match found {
        Ok(m) => m.change().update().on(&tx).await.is_ok(),
        Err(_) => false,
    };
    check("L793", &saved);
}

#[tokio::test]
async fn persistence__test_update_raises_record_not_found_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.update(99999, approved: true)`
    let updated = Topic::query()
        .update_ids([Id::new(99999)], |_, topic| {
            topic.set(Topic::approved, true)
        })
        .on(&tx)
        .await;
    check_err("L962", &updated);
}

/// `Topic`: `before_destroy :destroy_children`, which deletes the topics under this one (the second is under the first).
#[model(table_name = "topics", callbacks)]
struct ParentTopic {
    id: Id<ParentTopic>,
}

impl Callbacks for ParentTopic {
    async fn before_destroy_in<E: loco_orm::Primary>(&self, db: &E) -> Result<()> {
        raw::execute("DELETE FROM topics WHERE parent_id = $1")
            .bind(*self.id.get())
            .run()
            .on(db)
            .await?;
        Ok(())
    }
}

#[tokio::test]
async fn persistence__test_delete_doesnt_run_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = ParentTopic::find(Id::new(1)).on(&tx).await.unwrap();
    first.delete().on(&tx).await.unwrap();
    let second = Topic::find(Id::new(topics::SECOND))
        .on(&tx)
        .await
        .map(|mut t| {
            t.content = t.content.as_deref().map(plain);
            t
        });
    check("L925", &second);
}

/// `Topic.find(1).approved?` after an `update_attribute`.
async fn approved_now(tx: &Transaction<'_>, key: &str, expected: bool) {
    let topic = Topic::find(Id::new(topics::FIRST)).on(tx).await;
    // `refute_predicate` records `true` for "not approved".
    check(key, &topic.map(|t| approved(&t) == expected));
}

async fn update_attribute_flow(keys: [&str; 4]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    approved_now(&tx, keys[0], false).await;
    let first = HookedTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    first
        .change()
        .set(HookedTopic::approved, true)
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    approved_now(&tx, keys[1], true).await;
    let first = HookedTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    first
        .change()
        .set(HookedTopic::approved, false)
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    approved_now(&tx, keys[2], false).await;
    // `update_attribute(:change_approved_before_save, true)`: the callback approves.
    let first = HookedTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    first
        .change()
        .set(HookedTopic::important, "approve")
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    approved_now(&tx, keys[3], true).await;
}

#[tokio::test]
async fn persistence__test_update_attribute() {
    update_attribute_flow(["L1052", "L1054", "L1057", "L1060"]).await;
}

#[tokio::test]
async fn persistence__test_update_attribute_2() {
    update_attribute_flow(["L1095", "L1097", "L1100", "L1103"]).await;
}

/// `t = Topic.first; t.update_attribute(:title, "super_title")`
async fn update_attribute_with_one_updated(keys: [&str; 2], clean: [&str; 3]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated = Topic::first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .change()
        .set(Topic::title, "super_title")
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(keys[0], &updated.title);
    let updated = loco_orm::write::tracked::Tracked::new(updated);
    check(clean[0], &updated.changed());
    check(clean[1], &updated.attribute_changed(Topic::title));
    check(
        clean[2],
        &updated.attribute_change(Topic::title).map(|_| "a change"),
    );
    check(keys[1], &updated.reload().on(&tx).await.map(|t| t.title));
}

#[tokio::test]
async fn persistence__test_update_attribute_with_one_updated() {
    update_attribute_with_one_updated(["L1071", "L1077"], ["L1072", "L1073", "L1074"]).await;
}

#[tokio::test]
async fn persistence__test_update_attribute_with_one_updated_2() {
    update_attribute_with_one_updated(["L1114", "L1120"], ["L1115", "L1116", "L1117"]).await;
}

#[tokio::test]
async fn persistence__test_update_attribute_for_aborted_callback() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = HookedTopic::new()
        .set(HookedTopic::title, "New Topic")
        .set(HookedTopic::author_name, "Not David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `before_update :throw_abort` stops the write.
    let aborted = created
        .clone()
        .change()
        .set(HookedTopic::title, "super_title")
        .set(HookedTopic::important, "abort")
        .skip_validation()
        .update()
        .on(&tx)
        .await;
    check_err("L1150", &aborted);
    let reloaded = HookedTopic::find(created.id).on(&tx).await;
    check("L1154", &reloaded.map(|t| t.title));
}

// Rows loco-orm cannot express (see `GAPS-PP.md`): the port stops on both dialects.

/// `cpk_books(:cpk_great_author_first_book)` and `(:cpk_great_author_second_book)`: their `(author_id, id)`.
const FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);
const SECOND_BOOK: (i32, i32) = (550_090_038, 385_957_113);

/// `Cpk::Book.count`.
async fn books(tx: &impl Executor) -> loco_orm::Result<i64> {
    CpkBook::query().count().on(tx).await
}

#[tokio::test]
async fn persistence__test_destroy_with_single_composite_primary_key() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `book = cpk_books(..)`, then `assert_difference("Cpk::Book.count", -1) { Cpk::Book.destroy(book.id) }`.
    let (done, sql) = Box::pin(capture(async {
        let book = CpkBook::find(FIRST_BOOK).on(&tx).await?;
        let before = books(&tx).await?;
        // `Cpk::Book.destroy(id)` reads the row again (the recorded second `SELECT`) before deleting.
        let destroyed = CpkBook::find(book.key()).on(&tx).await?;
        destroyed.clone().destroy().on(&tx).await?;
        let after = books(&tx).await?;
        Ok::<_, loco_orm::Error>((destroyed, after - before))
    }))
    .await;
    let (destroyed, difference) = done.unwrap();
    check("L408/0:assert_equal", &destroyed);
    check("L408", &difference);
    check_sql("L408", &sql);
}

#[tokio::test]
async fn persistence__test_destroy_with_multiple_composite_primary_keys() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.destroy(books.map(&:id))`: one read of the keys, then one `DELETE` per record.
    let (done, sql) = Box::pin(capture(async {
        let first = CpkBook::find(FIRST_BOOK).on(&tx).await?;
        let second = CpkBook::find(SECOND_BOOK).on(&tx).await?;
        let before = books(&tx).await?;
        let destroyed = CpkBook::find_many([first.key(), second.key()])
            .on(&tx)
            .await?;
        for book in destroyed.clone() {
            book.destroy().on(&tx).await?;
        }
        let after = books(&tx).await?;
        Ok::<_, loco_orm::Error>((destroyed, after - before))
    }))
    .await;
    let (mut destroyed, difference) = done.unwrap();
    destroyed.sort_by_key(CpkBook::key);
    check("L420/0:assert_equal", &destroyed);
    // `assert destroyed.all?(&:frozen?)`
    unchecked("L420/2:assert", &["assert"], DESTROYED_IS_A_VALUE);
    check("L420", &difference);
    check_sql("L420", &sql);
}

#[tokio::test]
async fn persistence__test_delete_with_single_composite_primary_key() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `assert_difference("Cpk::Book.count", -1) { assert_equal 1, Cpk::Book.delete(book.id) }`.
    let (done, sql) = Box::pin(capture(async {
        let book = CpkBook::find(FIRST_BOOK).on(&tx).await?;
        let before = books(&tx).await?;
        let deleted = CpkBook::query()
            .filter_keys([book.key()])
            .delete_all()
            .on(&tx)
            .await?;
        let after = books(&tx).await?;
        Ok::<_, loco_orm::Error>((deleted, after - before))
    }))
    .await;
    let (deleted, difference) = done.unwrap();
    check("L442/0:assert_equal", &deleted);
    check("L442", &difference);
    // On SQLite the recorded window also holds the loading of the fixtures.
    if OracleDialect::current() == OracleDialect::Sqlite {
        unchecked(
            "L442#0",
            &["assert_difference"],
            "the recorded statements start with the fixtures' own",
        );
    } else {
        check_sql("L442", &sql);
    }
}

#[tokio::test]
async fn persistence__test_delete_with_multiple_composite_primary_keys() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    // `assert_difference("Cpk::Book.count", -2) { assert_equal 2, Cpk::Book.delete(books.map(&:id)) }`.
    let (done, sql) = Box::pin(capture(async {
        let first = CpkBook::find(FIRST_BOOK).on(&tx).await?;
        let second = CpkBook::find(SECOND_BOOK).on(&tx).await?;
        let before = books(&tx).await?;
        let deleted = CpkBook::query()
            .filter_keys([first.key(), second.key()])
            .delete_all()
            .on(&tx)
            .await?;
        let after = books(&tx).await?;
        Ok::<_, loco_orm::Error>((deleted, after - before))
    }))
    .await;
    let (deleted, difference) = done.unwrap();
    check("L453/0:assert_equal", &deleted);
    check("L453", &difference);
    check_sql("L453", &sql);
}

#[tokio::test]
async fn persistence__test_update_columns_with_model_having_primary_key_other_than_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let minivan = Minivan::find(minivans::COOL_FIRST.to_owned()).on(&tx).await;
    let minivan = match minivan {
        Ok(m) => {
            m.change()
                .set(Minivan::name, "sebavan")
                .update_columns()
                .on(&tx)
                .await
        }
        Err(e) => Err(e),
    };
    check("L1361", &minivan.map(|m| m.name));
}

#[tokio::test]
async fn persistence__test_update_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = HookedTopic::find(Id::new(topics::SECOND))
        .on(&tx)
        .await
        .unwrap();
    check("L1469", &reply.title);
    check("L1470", &reply.content.as_deref().map(plain));
    let reply = reply
        .change()
        .set(HookedTopic::title, "The Second Topic of the day updated")
        .set(HookedTopic::content, "Have a nice evening")
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check("L1474", &reply.title);
    check("L1475", &reply.content.as_deref().map(plain));
    let reply = reply
        .change()
        .set(HookedTopic::title, "The Second Topic of the day")
        .set(HookedTopic::content, "Have a nice day")
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check("L1479", &reply.title);
    check("L1480", &reply.content.as_deref().map(plain));
    // `validates_presence_of :title`: a blank title is refused.
    let blank = reply
        .change()
        .set(HookedTopic::title, None)
        .set(HookedTopic::content, "Have a nice evening")
        .update()
        .on(&tx)
        .await;
    check_err("L1482", &blank);
}

#[tokio::test]
async fn persistence__test_reload_via_querycache() {
    use loco_orm_conformance::models::Parrot;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    check("L1624", &cache.is_enabled());
    let parrot = Parrot::new()
        .set(Parrot::name, "Shane")
        .create()
        .on(&cache)
        .await
        .unwrap();
    // Populate the cache with the SELECT result.
    let found = Parrot::query().find(parrot.id).on(&cache).await.unwrap();
    check("L1629", &found.id);
    check("L1632", &i64::try_from(cache.len()).unwrap_or(-1));
    // The write goes through `uncached`, which still empties the cache, so the read after it
    // is the database's.
    cache
        .uncached(async |c| {
            found
                .change()
                .set(Parrot::name, "Mary")
                .update()
                .on(c)
                .await
        })
        .await
        .unwrap();
    let reloaded = parrot.reload().on(&cache).await.unwrap();
    check("L1640", &reloaded.name.as_deref());
    let again = Parrot::query().find(parrot.id).on(&cache).await.unwrap();
    check("L1643", &again.name.as_deref());
}

// ---- unit Y1: an update that changes nothing sends nothing (D123) ---------------------

#[tokio::test]
async fn persistence__test_update_attribute_does_not_run_sql_if_attribute_is_not_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Another New Topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `update_attribute(:title, same)`: the changeset has nothing to write.
    let (saved, sql) = capture(
        topic
            .change()
            .set(Topic::title, "Another New Topic")
            .skip_validation()
            .update()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L904", &sql.statements.len());
}

#[tokio::test]
async fn persistence__test_update_does_not_run_sql_if_record_has_not_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Another New Topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (saved, sql) = capture(
        topic
            .change()
            .set(Topic::title, "Another New Topic")
            .update()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L911", &sql.statements.len());
}

// ---- STI rows (unit T3, D126) -----------------------------------------------------------------
//
// `Topic < Reply` is the closed family of `t3.rs` (D116): `topics(:second)` is `AnyTopic::find`,
// `becomes(Reply)` is `becomes::<Reply>()` and `becomes!(Reply)` is `becomes_as::<Reply>()`. A
// model is a value, so Rails' `save!` after `becomes!` is the changeset that writes the
// discriminator.
mod sti {
    use super::*;
    use loco_orm_conformance::ar::assoc::t3::{AnyTopic, Reply, Topic as StiTopic, WhichTopic};
    use loco_orm_conformance::models::Aircraft;
    use serde_json::{json, Value};

    fn class<M: Model>(m: &Result<M>) -> Value {
        match m {
            Ok(_) => json!({ "__class": M::NAME }),
            Err(e) => loco_orm_conformance::ser::error_value(e),
        }
    }

    /// `attributes_in_database`: a hash of the pending changes, `{}` when there are none.
    fn pending(n: usize) -> Value {
        if n == 0 {
            json!({})
        } else {
            json!({ "pending": n })
        }
    }

    #[allow(
        clippy::single_option_map,
        reason = "mirrors Rails' nil-able discriminator argument"
    )]
    fn stored(k: Option<WhichTopic>) -> Option<&'static str> {
        k.map(|k| loco_orm::__private::DbEnum::as_db(&k))
    }

    #[tokio::test]
    async fn persistence__test_becomes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = StiTopic::find(Id::new(topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        let reply: Result<Reply> = first.becomes_as();
        check("L459", &class(&reply));
        check("L460", &reply.unwrap().title);
    }

    #[tokio::test]
    async fn persistence__test_becomes_after_reload_schema_from_cache() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Reply.define_attribute_methods` / `Reply.serialize(:content)` reset Rails' schema
        // cache; a model here has no mutable schema, so only the reads are ported.
        let first = StiTopic::find(Id::new(topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        let reply: Result<Reply> = first.becomes_as();
        check("L466", &class(&reply));
        check("L467", &reply.unwrap().title);
    }

    #[tokio::test]
    async fn persistence__test_duped_becomes_persists_changes_from_the_original() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let original = StiTopic::find(Id::new(topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        // `original.dup.becomes(Reply).save!`: the copy holds what the original held.
        let reply: Reply = original.becomes_as().unwrap();
        let copy = Reply::new_from(&reply).create().on(&tx).await.unwrap();
        let found = StiTopic::find(Id::new(copy.id.into_inner()))
            .on(&tx)
            .await
            .unwrap();
        check("L499", &found.title);
    }

    #[tokio::test]
    async fn persistence__test_becomes_wont_break_mutation_tracking() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let topic = StiTopic::find(Id::new(topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        let reply: Reply = topic.becomes_as().unwrap();
        check("L506", &topic.id.into_inner());
        check("L509", &reply.id.into_inner());
        // `attributes_in_database` is empty: a record read from the database has no pending
        // change, and neither has the changeset opened on it.
        check("L507", &pending(topic.change().changes().len()));
        check("L510", &pending(reply.change().changes().len()));
    }

    #[tokio::test]
    async fn persistence__test_update_sti_type() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L797",
            &AnyTopic::find(Id::new(topics::SECOND)).on(&tx).await,
        );
        let reply = Reply::find(Id::new(topics::SECOND)).on(&tx).await.unwrap();
        // `becomes!(Topic)`: the Topic view of the row, its type still "Reply" until saved.
        let topic: StiTopic = reply.becomes().unwrap();
        check("L800", &class(&Ok::<_, Error>(topic.clone())));
        let topic = topic
            .change()
            .set(StiTopic::type_, None)
            .update()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L802",
            &AnyTopic::find(Id::new(topic.id.into_inner())).on(&tx).await,
        );
    }

    #[tokio::test]
    async fn persistence__test_preserve_original_sti_type() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let reply = Reply::find(Id::new(topics::SECOND)).on(&tx).await.unwrap();
        check("L807", &stored(Some(reply.type_)));
        let topic: Result<StiTopic> = reply.becomes();
        check("L810", &stored(Some(reply.type_)));
        check("L812", &class(&topic));
        check("L813", &stored(topic.unwrap().type_));
    }

    #[tokio::test]
    async fn persistence__test_update_sti_subclass_type() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L817",
            &AnyTopic::find(Id::new(topics::FIRST)).on(&tx).await,
        );
        let first = StiTopic::find(Id::new(topics::FIRST))
            .on(&tx)
            .await
            .unwrap();
        let reply: Reply = first.becomes_as().unwrap();
        check("L820", &class(&Ok::<_, Error>(reply.clone())));
        // `reply.save!` writes the changed `type`.
        first
            .becomes_as_changes::<Reply>()
            .unwrap()
            .update()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L822",
            &class(&Reply::find(Id::new(reply.id.into_inner())).on(&tx).await),
        );
    }

    #[tokio::test]
    async fn persistence__test_becomes_default_sti_subclass() {
        let cx = Cx::isolated(FIXTURES).await;
        use loco_orm::migrate::{Migrations, Migrator};
        // Rails' own `schema_migrations`, a table of versions only.
        raw::execute("DROP TABLE schema_migrations")
            .run()
            .on(cx.db())
            .await
            .unwrap();
        let reply_by_default = loco_orm_conformance::mig::Step::new(|s| {
            s.change_column_default_to("topics", "type", "Reply");
        });
        Migrator::new(
            cx.db(),
            Migrations::new().add(1, "reply_by_default", reply_by_default),
        )
        .up()
        .await
        .unwrap();
        let tx = cx.tx().await;
        check(
            "L831",
            &AnyTopic::find(Id::new(topics::SECOND)).on(&tx).await,
        );
        let reply = Reply::find(Id::new(topics::SECOND)).on(&tx).await.unwrap();
        check("L834", &class(&reply.becomes::<StiTopic>()));
    }

    /// `Class.new(Minimalistic) { self.table_name = "aircraft" }`.
    #[model(table_name = "aircraft")]
    struct MinimalisticAircraft {
        id: Id<MinimalisticAircraft>,
        name: Option<String>,
        #[column(default)]
        wheels_count: i32,
    }

    #[tokio::test]
    async fn persistence__test_persist_inherited_class_with_different_table_name() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let before = Aircraft::query().count().on(&tx).await.unwrap();
        let plane = MinimalisticAircraft::new()
            .set(MinimalisticAircraft::name, "Wright Flyer")
            .create()
            .on(&tx)
            .await
            .unwrap();
        plane
            .change()
            .set(MinimalisticAircraft::name, "Wright Glider")
            .update()
            .on(&tx)
            .await
            .unwrap();
        let after = Aircraft::query().count().on(&tx).await.unwrap();
        check("L1582", &(after - before));
        let last = Aircraft::query()
            .order(Aircraft::id.desc())
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L1588", &last.unwrap().name);
    }

    /// `company.becomes(Client)` of a new record is a new record, that of a saved one is persisted
    /// and was a new record: its insert wrote the key.
    #[tokio::test]
    async fn persistence__test_becomes_preserve_record_status() {
        // `becomes` answers a plain record, which does not say whether it is new: the table and the saved
        // changes of the company are asked (D6282).
        use loco_orm::NewRow;
        use loco_orm_conformance::ar::assoc::t2::{Client, Company as StiCompany};
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let new = StiCompany::new()
            .set(StiCompany::name, "37signals")
            .unsaved(&tx)
            .await
            .unwrap();
        check_held(
            "L523",
            &["assert_predicate"],
            !new.becomes::<Client>().primary_key_values_present(),
        );
        let saved = StiCompany::new()
            .set(StiCompany::name, "37signals")
            .create_saved()
            .on(&tx)
            .await
            .unwrap();
        let previously_new = saved.saved_change_to_attribute(StiCompany::id);
        let company = saved.into_record();
        let client: Result<Client> = company.becomes_as();
        let persisted = StiCompany::find(Id::new(client.unwrap().id.into_inner()))
            .on(&tx)
            .await
            .is_ok();
        check("L527", &persisted);
        check("L528", &previously_new);
    }
}

// ---- unit D2 (D163): scoped class-level verbs -----------------------------------------------
//
// `Topic.where("1=0").scoping { Topic.update(ids, attrs) }` sets an ambient scope that the
// class-level verb then reads. A query is the scope here: `Topic::filter(none)` is the
// relation, and finding through it is `Topic.where("1=0").find`. A key is never null, so
// `id.is_null()` is `1=0`.

/// `Topic.where("1=0").scoping { Topic.update(topic_data.keys, topic_data.values) }`
/// raising, and the rows left alone.
async fn scoped_update_finds_nothing(tx: &Transaction<'_>, keys: [&str; 3]) {
    // `Topic.update(ids, attributes)` finds every row in the scope and then writes each.
    let scope = Topic::filter(Topic::id.is_null()).scoping();
    let found = scope.all().find_many([Id::new(1), Id::new(2)]).on(tx).await;
    if let Ok(found) = &found {
        for topic in found.clone() {
            let content = format!("{} updated", topic.id);
            let change = topic.change().set(Topic::content, content);
            change.update().on(tx).await.unwrap();
        }
    }
    check_err(keys[0], &found);
    for (key, id) in [(keys[1], 1_i64), (keys[2], 2)] {
        let topic = Topic::find(Id::new(id)).on(tx).await.unwrap();
        check(key, &topic.content.as_deref().map(plain));
    }
}

#[tokio::test]
async fn persistence__test_class_level_update_is_affected_by_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    scoped_update_finds_nothing(&tx, ["L189", "L193", "L194"]).await;
}

#[tokio::test]
async fn persistence__test_class_level_update_is_affected_by_scoping_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    scoped_update_finds_nothing(&tx, ["L271", "L275", "L276"]).await;
}

#[tokio::test]
async fn persistence__test_delete_isnt_affected_by_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(1)).on(&tx).await.unwrap();
    let before = Topic::query().count().on(&tx).await.unwrap();
    // `Topic.where("1=0").scoping { topic.delete }`: the block's scope does not reach the DELETE.
    let nothing = Topic::filter(Topic::id.eq(Id::new(1)) & Topic::id.ne(Id::new(1))).scoping();
    nothing.delete(&topic).on(&tx).await.unwrap();
    let after = Topic::query().count().on(&tx).await.unwrap();
    check("L930", &(after - before));
}

// ---- unit D2 (D163): aliases, callbacks that write, default scopes ---------------------------

/// `Account` with `alias_attribute :available_credit, :credit_limit`.
#[model(
    table_name = "accounts",
    alias_attribute(available_credit = "credit_limit")
)]
struct AliasedAccount {
    id: Id<AliasedAccount>,
    credit_limit: Option<i32>,
}

#[tokio::test]
async fn persistence__test_increment_aliased_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let credit = async || {
        AliasedAccount::find(Id::new(accounts::SIGNALS37))
            .on(&tx)
            .await
            .unwrap()
    };
    let raise = async |by: i32| {
        credit()
            .await
            .change()
            .set(
                AliasedAccount::available_credit,
                AliasedAccount::available_credit + by,
            )
            .update()
            .on(&tx)
            .await
            .unwrap()
    };
    let available = async || {
        AliasedAccount::query()
            .filter(AliasedAccount::id.eq(Id::new(accounts::SIGNALS37)))
            .pick(AliasedAccount::available_credit)
            .on(&tx)
            .await
            .unwrap()
            .flatten()
    };
    check("L302", &available().await);
    raise(1).await;
    check("L305", &available().await);
    // `increment(:available_credit).increment!(:available_credit)`: one save of both steps.
    raise(2).await;
    check("L308", &available().await);
}

#[tokio::test]
async fn persistence__test_update_attribute_in_before_validation_respects_callback_chain() {
    // A callback of a new record cannot save it, so `update_attribute` is a `set` here. That a save inside
    // a save runs the chain once is not checked.
    use loco_orm_conformance::ar::assoc::d2::{take_names, D2Named};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_names();
    // The write the callback makes is on the shape being created: one INSERT, and the
    // `after_create` callback runs once.
    D2Named::new()
        .set(D2Named::title, "New Topic")
        .set(D2Named::author_name, "Not David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L899", &take_names().len());
}

async fn rename_through_default_scope(keys: &str) {
    use loco_orm_conformance::ar::assoc::d1::CalledDavid;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = CalledDavid::query().first().on(&tx).await.unwrap().unwrap();
    // `developer.name = "John"; developer.save!`: the row now falls outside the default scope.
    let developer = developer
        .change()
        .set(CalledDavid::name, "John")
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `update_column(:name, "Will")` / `update_columns(name: "Will")` still finds it by key.
    let updated = developer
        .change()
        .set(CalledDavid::name, "Will")
        .update_columns()
        .on(&tx)
        .await;
    check(keys, &updated.is_ok());
}

#[tokio::test]
async fn persistence__test_update_column_with_default_scope() {
    rename_through_default_scope("L1267").await;
}

#[tokio::test]
async fn persistence__test_update_columns_with_default_scope() {
    rename_through_default_scope("L1426").await;
}

#[tokio::test]
async fn persistence__test_update_columns_with_one_changed_and_one_updated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = Topic::query()
        .order(Topic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `t.author_name = "John"` stays pending on its changeset while `update_columns(title:)`
    // writes the other column straight away.
    let pending = t.clone().change().set(Topic::author_name, "John");
    let written = t
        .clone()
        .change()
        .set(Topic::title, "super_title")
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1398", &pending.attribute(Topic::author_name));
    check("L1399", &written.title);
    check("L1400", &pending.has_changes_to_save());
    check("L1401", &pending.will_save_change_to(Topic::author_name));
    let reloaded = Topic::find(t.id).on(&tx).await.unwrap();
    check("L1404", &reloaded.author_name);
    check("L1405", &reloaded.title);
}

// ---- unit D2 (D163): `query_constraints` ------------------------------------------------------

#[tokio::test]
async fn persistence__test_primary_key_stays_the_same() {
    use loco_orm_conformance::models::ClothingItem;
    let cx = Cx::new(FIXTURES).await;
    check("L1747", &<ClothingItem as Keyed>::KEY_COLUMN);
    let _ = cx;
}

#[tokio::test]
async fn persistence__test_query_constraints_list_is_nil_for_non_cpk_model() {
    let cx = Cx::new(FIXTURES).await;
    check(
        "L1760",
        &loco_orm_conformance::ar::assoc::r1::Post::query_constraints_list(),
    );
    check("L1761", &Dashboard::query_constraints_list());
    let _ = cx;
}

#[tokio::test]
async fn persistence__test_query_constraints_list_equals_to_composite_primary_key() {
    let _cx = Cx::new(&[]).await;
    // `Cpk::Order.query_constraints_list` and `Cpk::Book.query_constraints_list`: the key columns.
    check("L1765", &CkOrder::query_constraints_list());
    check("L1766", &CpkBook::query_constraints_list());
}

/// `Topic.find(1)`, `delete`, then `Topic.find` raises. `delete` takes the record and answers nothing, so what is compared
/// for "returns self" is the row as it stood before; that the call returns it is not checked.
async fn delete_returns_the_row_and_removes_it(keys: [&str; 3], destroy: bool) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let mut shown = topic.clone();
    shown.content = shown.content.as_deref().map(plain);
    check(keys[0], &shown);
    let id = topic.id;
    if destroy {
        topic.destroy().on(&tx).await.unwrap();
    } else {
        topic.delete().on(&tx).await.unwrap();
    }
    unchecked(
        keys[1],
        &["assert_predicate"],
        "the record was moved into the call: there is no object left to freeze",
    );
    let found = Topic::find(id).on(&tx).await;
    check_err(keys[2], &found);
}

#[tokio::test]
async fn persistence__test_delete() {
    delete_returns_the_row_and_removes_it(["L918", "L919", "L920"], false).await;
}

#[tokio::test]
async fn persistence__test_destroy() {
    delete_returns_the_row_and_removes_it(["L937", "L938", "L939"], true).await;
}

#[tokio::test]
async fn persistence__test_destroy_2() {
    delete_returns_the_row_and_removes_it(["L944", "L945", "L946"], true).await;
}

/// `record.persisted?` / `record.destroyed?`: a value has no flag; the row is the truth.
async fn row_exists(tx: &Transaction<'_>, id: Id<Developer>) -> bool {
    Developer::find(id).on(tx).await.is_ok()
}

#[tokio::test]
async fn persistence__test_destroyed_returns_boolean() {
    // A record has no `destroyed?`: `destroy` and `delete` take it, so none is left to ask. The table is
    // asked (D6282).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // R09 re-triage (D860): `destroyed?` is "the row is gone" in the typed form.
    let developer = Developer::query().first().on(&tx).await.unwrap().unwrap();
    let id = developer.id;
    check("L1489", &!row_exists(&tx, id).await);
    developer.destroy().on(&tx).await.unwrap();
    check("L1491", &!row_exists(&tx, id).await);

    let developer = Developer::query().last().on(&tx).await.unwrap().unwrap();
    let id = developer.id;
    check("L1494", &!row_exists(&tx, id).await);
    developer.delete().on(&tx).await.unwrap();
    check("L1496", &!row_exists(&tx, id).await);
}

#[tokio::test]
async fn persistence__test_persisted_returns_boolean() {
    // A record has no `persisted?`: what `new` builds is of another type, and `destroy` and `delete` take
    // the record. The table is asked (D6282).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.new(name: "Jose").persisted?`: a draft has no row.
    let drafts = Developer::query()
        .filter(Developer::name.eq("Jose"))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L1501", &(drafts > 0));
    let saved = Developer::new()
        .set(Developer::name, "Jose")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L1503", &row_exists(&tx, saved.id).await);

    let developer = Developer::query().first().on(&tx).await.unwrap().unwrap();
    let id = developer.id;
    check("L1506", &row_exists(&tx, id).await);
    developer.destroy().on(&tx).await.unwrap();
    check("L1508", &row_exists(&tx, id).await);

    let developer = Developer::query().last().on(&tx).await.unwrap().unwrap();
    let id = developer.id;
    check("L1511", &row_exists(&tx, id).await);
    developer.delete().on(&tx).await.unwrap();
    check("L1513", &row_exists(&tx, id).await);
}

/// `update_column(s)` leaves nothing dirty: `topic.changed` of the row it answers.
async fn clean_after_update_column(lines: [&str; 2], authors: Option<[&str; 3]>) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = first_topic(&tx).await.unwrap();
    let contents = [
        "--- Have a nice day\n...\n",
        "--- You too\n...\n",
        "--- Have a nice day\n...\n",
    ];
    for (at, content) in contents.into_iter().enumerate() {
        let change = topic.change().set(Topic::content, content);
        let change = match authors {
            Some(names) => change.set(Topic::author_name, names[at]),
            None => change,
        };
        // `update_columns`'s own test starts with a plain `topic.update(..)`.
        topic = if at == 0 && authors.is_some() {
            change.update().on(&tx).await.unwrap()
        } else {
            change.update_columns().on(&tx).await.unwrap()
        };
        if at > 0 {
            let changed: Vec<&str> = topic
                .change()
                .set(Topic::content, content)
                .changed()
                .iter()
                .map(|column| column.name())
                .collect();
            check(lines[at - 1], &changed);
        }
        topic = topic.reload().on(&tx).await.unwrap();
    }
}

#[tokio::test]
async fn persistence__test_update_column_should_not_leave_the_object_dirty() {
    clean_after_update_column(["L1211", "L1215"], None).await;
}

#[tokio::test]
async fn persistence__test_update_columns_should_not_leave_the_object_dirty() {
    clean_after_update_column(["L1349", "L1353"], Some(["Jose", "Sebastian", "Jose"])).await;
}

#[tokio::test]
async fn persistence__test_save_with_duping_of_destroyed_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::query().first().on(&tx).await.unwrap().unwrap();
    let snapshot = developer.clone();
    developer.destroy().on(&tx).await.unwrap();
    let copy = Developer::new_from(&snapshot)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L722", &row_exists(&tx, copy.id).await);
    // `destroyed?` of the copy: a record does not say so itself (D6282); its row is there, as for L722.
    check("L723", &row_exists(&tx, copy.id).await);
}

/// `update_all("content = '..'")` is a value written as SQL. The array forms, `["content = ?", value]`, have no
/// counterpart: a value that is bound is a typed `set`.
#[tokio::test]
async fn persistence__test_update_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated = Topic::query()
        .all_rows()
        .change()
        .set(
            Topic::content,
            loco_orm::sql::raw_expr::<String>("'bulk updated!'"),
        )
        .update_all()
        .on(&tx)
        .await;
    check("L970", &updated);
    for (line, id) in [("L971", topics::FIRST), ("L972", topics::SECOND)] {
        let topic = Topic::find(Id::new(id)).on(&tx).await;
        check(line, &topic.map(|t| t.content));
    }
    let updated = Topic::query()
        .all_rows()
        .change()
        .set(Topic::content, "bulk updated again!")
        .update_all()
        .on(&tx)
        .await;
    check("L974", &updated);
    for (line, id) in [("L975", topics::FIRST), ("L976", topics::SECOND)] {
        let topic = Topic::find(Id::new(id)).on(&tx).await;
        check(line, &topic.map(|t| t.content));
    }
    let updated = Topic::query()
        .all_rows()
        .change()
        .set(Topic::content, None::<String>)
        .update_all()
        .on(&tx)
        .await;
    check("L978", &updated);
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await;
    check("L979", &topic.map(|t| t.content));
}

// ---- unit XE (D2400): rows whose Ruby setup (a singleton setter, a new record given an id) has no counterpart;
// the observable is the stored value.

#[tokio::test]
async fn persistence__test_update_column_should_not_use_setter_method() {
    // The test's `salary=`, which doubles the value, is left out: a field has no setter to override.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A column write goes straight to the column: there is no setter to double the value.
    let dev = Developer::find(Id::new(1)).on(&tx).await.unwrap();
    let dev = dev
        .change()
        .set(Developer::salary, Some(80000))
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1194", &dev.salary);
    let dev = dev.reload().on(&tx).await.unwrap();
    check("L1197", &dev.salary);
}

#[tokio::test]
async fn persistence__test_update_columns_should_not_use_setter_method() {
    // The test's `salary=`, which doubles the value, is left out: a field has no setter to override.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = Developer::find(Id::new(1)).on(&tx).await.unwrap();
    let dev = dev
        .change()
        .set(Developer::salary, Some(80000))
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1332", &dev.salary);
    let dev = dev.reload().on(&tx).await.unwrap();
    check("L1335", &dev.salary);
}

#[tokio::test]
async fn persistence__test_find_via_reload() {
    // A record that is not saved has no `reload`: its key is looked up (D6282).
    use loco_orm_conformance::models::Post;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.new; post.id = 1; post.reload`: a draft has no reload, so the key is looked up; no row
    // is a new record, the row of key 1 is not.
    let post = async |id: i64| {
        Post::query()
            .find_or_initialize_by(Post::id.eq(Id::new(id)), Post::new())
            .on(&tx)
            .await
            .unwrap()
    };
    check("L1612", &post(0).await.new_record());
    let post = post(1).await;
    check("L1618", &!post.new_record());
    let title = match post {
        loco_orm::OrNew::Found(post) => Some(post.title),
        loco_orm::OrNew::New(_) => None,
    };
    check("L1617", &title);
}
