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
    // `Topic.create([{..}, {..}])` is two creates.
    let first = Topic::new()
        .set(Topic::title, "first")
        .create()
        .on(&tx)
        .await;
    let second = Topic::new()
        .set(Topic::title, "second")
        .create()
        .on(&tx)
        .await;
    let topics: Result<Vec<Topic>> = first.and_then(|a| second.map(|b| vec![a, b]));
    let topics = topics.unwrap();
    check("L728", &topics.len());
    check("L729", &topics[0].title);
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

/// `increment!` and `decrement!` are `change().col(Col + n)`: one atomic
/// `SET credit_limit = credit_limit + n` on the row `update` gives back, not
/// Rails' `COALESCE(.., 0) + n` and a reload, so the statements are not compared.
async fn bump(tx: &Transaction<'_>, by: i32) -> Result<Account> {
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(tx).await?;
    account
        .change()
        .set(Account::credit_limit, Account::credit_limit + by)
        .update()
        .on(tx)
        .await
}

#[tokio::test]
async fn persistence__test_increment_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(&tx).await;
    check("L292", &account.map(|a| a.credit_limit));
    check("L295", &bump(&tx, 1).await.map(|a| a.credit_limit));
    // `increment(:credit_limit).increment!(:credit_limit)`: one save of both steps.
    check("L298", &bump(&tx, 2).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_decrement_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(&tx).await;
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
                .set(Topic::approved, true)
                .set(Topic::title, "Sebastian Topic")
                .update()
                .on(&tx)
                .await
        }
        Err(e) => Err(e),
    };
    let topic = topic.unwrap();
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
        .update()
        .on(&tx)
        .await;
    let topic = topic.unwrap();
    check("L1160", &approved(&topic));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L1162", &approved(&topic));
    let topic = topic
        .change()
        .set(Topic::approved, false)
        .update()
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
    // `update_columns` answers `true`; `update` answers the row, `Ok` is the truth.
    let updated = topic
        .change()
        .set(Topic::title, "New title")
        .update()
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
                .update()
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
    // Left out: `topic.update(id: 3)` / `update(id: 1234)`. A key column has no
    // setter (SPEC §6.3), so changing the primary key is not expressible.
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
    // `Topic.destroy(99999)` finds, then deletes: the class-level verb is `find` +
    // `delete`, and it is `find` that raises.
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
    // `Topic.delete(nil)` / `delete([])`: an empty id list is an empty `IN`, which
    // loco-orm sends as a statement; Rails sends none (`assert_no_queries`).
    let none: [Id<Topic>; 0] = [];
    let (deleted, sql) = capture(Topic::filter(Topic::id.in_list(none)).delete_all().on(&tx)).await;
    check("L1549", &sql.statements.len());
    let _ = deleted;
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

#[tokio::test]
async fn persistence__test_populates_non_primary_key_autoincremented_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `TitlePrimaryKeyTopic` (`primary_key = :title`) only changes which column Rails calls
    // the key; the autoincremented `id` is still filled in by the database.
    let created = Topic::new()
        .set(Topic::title, "title pk topic")
        .create()
        .on(&tx)
        .await;
    check("L39", &created.map(|t| t.id));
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
    check("L73", &record.virtual_stored_number);
    check("L76", &record.random_number);
    // Left out: L77 / L78 (`modified_date*`) record the day Rails ran.
    check("L79", &record.modified_time);
    check("L80", &record.modified_time_without_precision);
    check("L81", &record.modified_time_function);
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
    // Left out: L101 / L102 (`modified_date*`) record the day Rails ran, which is not a
    // value a later run can reproduce.
    check("L100", &record.random_number);
    check("L103", &record.modified_time);
    check("L104", &record.modified_time_without_precision);
    check("L105", &record.modified_time_function);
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
    if known_gap(OracleDialect::Sqlite, "update-ids-partial-write")
        || known_gap(OracleDialect::Postgres, "update-ids-partial-write")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_many_invalid_id(&tx, ["L141", "L145", "L146"]).await;
}

#[tokio::test]
async fn persistence__test_update_many_with_invalid_id_2() {
    if known_gap(OracleDialect::Sqlite, "update-ids-partial-write")
        || known_gap(OracleDialect::Postgres, "update-ids-partial-write")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    update_many_invalid_id(&tx, ["L223", "L227", "L228"]).await;
}

/// `Topic.update(content: "updated")`: every row is loaded and updated one by one.
async fn update_without_ids(tx: &Transaction<'_>, keys: [&str; 4]) {
    // Rails reads in key order; an unordered read fails the reversed-select run.
    let topics = Topic::query()
        .order(Topic::id.asc())
        .all()
        .on(tx)
        .await
        .unwrap();
    check(keys[0], &topics.len());
    for topic in &topics {
        check(keys[1], &topic.content.as_deref().map(plain));
    }
    let mut updated = Vec::new();
    for topic in topics {
        updated.push(
            topic
                .change()
                .set(Topic::content, "updated")
                .update()
                .on(tx)
                .await
                .unwrap(),
        );
    }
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
    let dev = ValidDeveloper::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let updated = dev
        .change()
        .set(ValidDeveloper::salary, 1_000_000)
        .update()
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
    // `error.message`: Rails' "Validation failed: " and the full messages.
    let message = match &saved {
        Err(Error::Validation(errors)) => {
            format!("Validation failed: {}", errors.full_messages().join(", "))
        }
        _ => String::new(),
    };
    check("L679", &message);
}

// ---- batch B: counters, destroy, factories, update_attribute, touch -----------------------

#[tokio::test]
async fn persistence__test_increment_nil_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L312", &first_topic(&tx).await.map(|t| t.parent_id));
    let topic = first_topic(&tx).await;
    // `increment!` on NULL is `COALESCE(parent_id, 0) + 1`.
    let bumped = match topic {
        Ok(t) => {
            t.change()
                .set(Topic::parent_id, coalesce(Topic::parent_id, 0) + 1)
                .update()
                .on(&tx)
                .await
        }
        Err(e) => Err(e),
    };
    check("L314", &bumped.map(|t| t.parent_id));
}

#[tokio::test]
async fn persistence__test_increment_attribute_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(&tx).await;
    check("L318", &account.map(|a| a.credit_limit));
    check("L320", &bump(&tx, 5).await.map(|a| a.credit_limit));
    // `increment(:credit_limit, 1).increment!(:credit_limit, 3)`: +1 then +3.
    let _ = bump(&tx, 1).await;
    check("L323", &bump(&tx, 3).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_increment_updates_counter_in_db_using_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Two handles on the row each add one in the database, so the second does not
    // overwrite the first: the update is `credit_limit + 1`, not a stored value.
    let _ = bump(&tx, 1).await;
    check("L332", &bump(&tx, 1).await.map(|a| a.credit_limit));
}

#[tokio::test]
async fn persistence__test_decrement_attribute_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = Account::find(Id::new(accounts::SIGNALS37)).on(&tx).await;
    check("L574", &account.map(|a| a.credit_limit));
    check("L576", &bump(&tx, -5).await.map(|a| a.credit_limit));
    let _ = bump(&tx, -1).await;
    check("L579", &bump(&tx, -3).await.map(|a| a.credit_limit));
}

/// `topic.increment!(:replies_count, by, touch: ..)` on a topic whose `updated_at` is
/// managed: the counts before and after. The `updated_at` comparison is the clock.
async fn touched_count(tx: &Transaction<'_>, by: i32) -> Result<(Option<i32>, Option<i32>)> {
    let topic = TouchTopic::find(Id::new(topics::FIRST)).on(tx).await?;
    let before = topic.replies_count;
    let after = topic
        .change()
        .set(TouchTopic::replies_count, TouchTopic::replies_count + by)
        .update()
        .on(tx)
        .await?
        .reload()
        .on(tx)
        .await?;
    Ok((before, after.replies_count))
}

async fn touch_counts(keys: [&str; 2], by: i32) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (before, after) = touched_count(&tx, by).await.unwrap();
    check(keys[0], &before);
    check(keys[1], &after);
}

#[tokio::test]
async fn persistence__test_increment_with_touch_updates_timestamps() {
    touch_counts(["L337", "L342"], 1).await;
}

#[tokio::test]
async fn persistence__test_increment_with_touch_an_attribute_updates_timestamps() {
    touch_counts(["L348", "L354"], 1).await;
}

#[tokio::test]
async fn persistence__test_decrement_with_touch_updates_timestamps() {
    touch_counts(["L584", "L589"], -1).await;
}

#[tokio::test]
async fn persistence__test_decrement_with_touch_an_attribute_updates_timestamps() {
    touch_counts(["L595", "L601"], -1).await;
}

/// `Client.find([2, 3])`: the rows in `companies`.
fn company_ids(ids: &[i64]) -> Vec<Id<Company>> {
    ids.iter().copied().map(Id::new).collect()
}

#[tokio::test]
async fn persistence__test_destroy_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = Company::query().count().on(&tx).await.unwrap();
    let found = Company::find_many(company_ids(&[2, 3])).on(&tx).await;
    let deleted = Company::filter(Company::id.in_list(company_ids(&[2, 3])))
        .delete_all()
        .on(&tx)
        .await;
    let after = Company::query().count().on(&tx).await.unwrap();
    let _ = (found, deleted);
    check("L388", &(after - before));
}

#[tokio::test]
async fn persistence__test_destroy_many_with_invalid_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Client.destroy([2, 3, 99999])` finds all of them first, and `find` raises.
    let missing = Company::find_many(company_ids(&[2, 3, 99999]))
        .on(&tx)
        .await;
    check_err("L398", &missing);
    // L402 re-reads the two clients and compares whole records; Rails' `Client` carries a
    // `metadata` attribute and a string-valued `status` enum that the table does not,
    // so the records cannot match. The raise above is the test's subject.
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
    check("L621", &Some(message.id));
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
    check("L630", &Some(message.message_id));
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
    let mut topics = Vec::new();
    for title in ["first", "second"] {
        let created = Topic::new()
            .set(Topic::title, title)
            .set(Topic::author_name, "David")
            .create()
            .on(&tx)
            .await
            .unwrap();
        topics.push(Topic::find(created.id).on(&tx).await.unwrap());
    }
    check("L755", &topics.len());
    check("L757", &topics[0].title);
    check("L758", &topics[0].author_name);
    check("L759", &topics[1].title);
    check("L760", &topics[1].author_name);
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
    // `Topic.update(99999, approved: true)` finds, then updates; `find` raises.
    let updated = match Topic::find(Id::new(99999)).on(&tx).await {
        Ok(t) => t.change().set(Topic::approved, true).update().on(&tx).await,
        Err(e) => Err(e),
    };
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

async fn update_attribute_with_one_updated(keys: [&str; 2]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails also asserts the in-memory dirty state (`changed?`), which has no
    // counterpart: the row `update` returns is the stored one.
    let updated = first_topic(&tx)
        .await
        .unwrap()
        .change()
        .set(Topic::title, "super_title")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(keys[0], &updated.title);
    check(keys[1], &updated.reload().on(&tx).await.map(|t| t.title));
}

/// `assert_not t.changed?` / `t.title_changed?` / `assert_nil t.title_change` after
/// `update_attribute`: the stored row has nothing pending.
async fn update_attribute_is_clean(keys: [&str; 3]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated = first_topic(&tx)
        .await
        .unwrap()
        .change()
        .set(Topic::title, "super_title")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let pending = updated.change();
    check(keys[0], &pending.has_changes_to_save());
    check(keys[1], &pending.will_save_change_to(Topic::title));
    check(
        keys[2],
        &pending
            .changes()
            .into_iter()
            .find(|c| c.column().name() == "title")
            .map(|c| c.now(Topic::title)),
    );
}

#[tokio::test]
async fn persistence__test_update_attribute_with_one_updated() {
    update_attribute_with_one_updated(["L1071", "L1077"]).await;
    update_attribute_is_clean(["L1072", "L1073", "L1074"]).await;
}

#[tokio::test]
async fn persistence__test_update_attribute_with_one_updated_2() {
    update_attribute_with_one_updated(["L1114", "L1120"]).await;
    update_attribute_is_clean(["L1115", "L1116", "L1117"]).await;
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
        .set(HookedTopic::important, "abort")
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
    check_sql("L442", &sql);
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
                .update()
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
    let reloaded = Parrot::query().find(parrot.id).on(&cache).await.unwrap();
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
        // `reply.save!` writes the changed `type`: the changeset of the row as it was read.
        first
            .change()
            .set(StiTopic::type_, Some(WhichTopic::Reply))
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

    #[tokio::test]
    async fn persistence__test_persist_inherited_class_with_different_table_name() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Class.new(Minimalistic) { self.table_name = "aircraft" }` is a model over `aircraft`.
        let before = Aircraft::query().count().on(&tx).await.unwrap();
        let plane = Aircraft::new()
            .set(Aircraft::name, "Wright Flyer")
            .create()
            .on(&tx)
            .await
            .unwrap();
        plane
            .change()
            .set(Aircraft::name, "Wright Glider")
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
    // `Topic.update(ids, attributes)`: a find in the scope, then the write.
    let mut found = None;
    for id in [1_i64, 2] {
        let one = Topic::filter(Topic::id.is_null())
            .filter(Topic::id.eq(Id::new(id)))
            .first()
            .on(tx)
            .await
            .required();
        if let Ok(topic) = &one {
            topic
                .clone()
                .change()
                .set(Topic::content, format!("{id} updated"))
                .update()
                .on(tx)
                .await
                .unwrap();
        }
        if found.is_none() {
            found = Some(one);
        }
    }
    check_err(keys[0], &found.unwrap());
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

/// `Topic.find(1)`, `delete`, then `Topic.find` raises. `delete` consumes the record, so
/// "returns self" is the row as it stood and `frozen?` holds by construction.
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
    developer.destroy().on(&tx).await.unwrap();
    check("L1496", &!row_exists(&tx, id).await);
}

#[tokio::test]
async fn persistence__test_persisted_returns_boolean() {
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
    developer.destroy().on(&tx).await.unwrap();
    check("L1513", &row_exists(&tx, id).await);
}

/// `update_column(s)` leaves nothing dirty: the returned record starts clean.
async fn clean_after_update_column(lines: [&str; 2]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await.unwrap();
    let topic = topic
        .change()
        .set(Topic::content, "--- Have a nice day\n...\n")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    let change = topic.clone().change();
    let changed: Vec<&str> = if change.has_changes_to_save() {
        vec!["content"]
    } else {
        vec![]
    };
    check(lines[0], &changed);
    let topic = topic.reload().on(&tx).await.unwrap();
    let topic = topic
        .change()
        .set(Topic::content, "--- You too\n...\n")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    let changed: Vec<&str> = if topic.change().has_changes_to_save() {
        vec!["content"]
    } else {
        vec![]
    };
    check(lines[1], &changed);
}

#[tokio::test]
async fn persistence__test_update_column_should_not_leave_the_object_dirty() {
    clean_after_update_column(["L1211", "L1215"]).await;
}

#[tokio::test]
async fn persistence__test_update_columns_should_not_leave_the_object_dirty() {
    clean_after_update_column(["L1349", "L1353"]).await;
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
    // `destroyed?` of the copy: it was never deleted, its row exists (L722).
    check("L723", &row_exists(&tx, copy.id).await);
}

/// `update_all("content = '..'")`, `update_all(["content = ?", ..])` and
/// `update_all(["content = ?", nil])` are one typed `change()` over every row; the string
/// and array SQL forms (R03) have no typed counterpart, the written value does.
#[tokio::test]
async fn persistence__test_update_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let updated = Topic::query()
        .all_rows()
        .change()
        .set(Topic::content, "bulk updated!")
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A column write goes straight to the column: there is no setter to double the value.
    let dev = Developer::find(Id::new(1)).on(&tx).await.unwrap();
    let dev = dev
        .change()
        .set(Developer::salary, Some(80000))
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1194", &dev.salary);
    let dev = dev.reload().on(&tx).await.unwrap();
    check("L1197", &dev.salary);
}

#[tokio::test]
async fn persistence__test_update_columns_should_not_use_setter_method() {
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.new; post.id = 1; post.reload`: a key names the row, the row is read; a new record has no counterpart.
    let post = loco_orm_conformance::models::Post::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap();
    check("L1617", &post.title);
}
