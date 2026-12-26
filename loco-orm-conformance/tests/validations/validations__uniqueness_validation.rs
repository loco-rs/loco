//! `validations/uniqueness_validation_test.rb` (unit V1, D102).
//!
//! `validates_uniqueness_of` is `#[validate(uniqueness)]` on a static model per variation
//! (`ar::assoc::v1`). `valid?` is `validate_with(&tx)` (the rule queries, so it needs the
//! executor); `save` / `create` run the same rule inside the write. Rails' STI `type`
//! condition is the `type_` scope of the models that need it. The statement text is not
//! compared: the conditions are the same, in another order.

use loco_orm::error::ErrorKey;
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::v1::*;
use loco_orm_conformance::ar::ql::*;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::{known_gap, rails_skipped, unchecked, Dialect};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "warehouse-things"];

/// `@connection.add_index(..)` of the Rails setup: DDL the test runs itself, on its own database.
async fn ddl(db: &Db, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `record.errors[:column]` of a failed write or `valid?`; empty when it succeeded.
fn msgs<T>(result: &Result<T>, column: impl ErrorKey) -> Vec<String> {
    match result {
        Err(Error::Validation(errors)) => errors.on(column).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

/// Rails' `errors` object: column to messages.
fn errors_of<T>(result: &Result<T>) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    if let Err(Error::Validation(errors)) = result {
        for (column, message) in errors.iter() {
            if let Some(list) = map
                .entry(column.to_owned())
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
            {
                list.push(serde_json::json!(message));
            }
        }
    }
    serde_json::json!({ "__errors": map })
}

/// `Topic.create("title" => title)`, the owner of the replies.
async fn replied(db: &impl loco_orm::Primary, title: &str) -> RepliedTopic {
    let topic = RepliedTopic::new().set(RepliedTopic::title, title);
    topic.create().on(db).await.unwrap()
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = "I'm uniqué!";
    let t = UniqTopic::new()
        .set(UniqTopic::title, title)
        .create()
        .on(&tx)
        .await;
    check("L95", &t.is_ok());
    let t = t.unwrap();
    // `t.content = ..; t.save`: the record does not collide with itself.
    let again = t
        .change()
        .set(UniqTopic::content, "Remaining unique")
        .update()
        .on(&tx)
        .await;
    check("L98", &again.is_ok());

    let invalid = UniqTopic::new()
        .set(UniqTopic::title, title)
        .validate_with()
        .on(&tx)
        .await;
    check("L101", &invalid.is_ok());
    let saved = UniqTopic::new()
        .set(UniqTopic::title, title)
        .create()
        .on(&tx)
        .await;
    check("L102", &saved.is_ok());
    check("L103", &msgs(&saved, UniqTopic::title));

    let renamed = UniqTopic::new()
        .set(UniqTopic::title, "Now I am really also unique")
        .create()
        .on(&tx)
        .await;
    check("L106", &renamed.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validates_uniqueness_with_nil_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `NULL` is a value: the second `nil` title is taken.
    let first = UniqTopic::new().create().on(&tx).await;
    check("L131", &first.is_ok());
    check(
        "L134",
        &UniqTopic::new().validate_with().on(&tx).await.is_ok(),
    );
    let saved = UniqTopic::new().create().on(&tx).await;
    check("L135", &saved.is_ok());
    check("L136", &msgs(&saved, UniqTopic::title));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validates_uniqueness_with_validates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    UniqTopic::new()
        .set(UniqTopic::title, "abc")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t2 = UniqTopic::new()
        .set(UniqTopic::title, "abc")
        .validate_with()
        .on(&tx)
        .await;
    check("L144", &t2.is_err());
    check("L145", &msgs(&t2, UniqTopic::title));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_when_integer_out_of_range() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let entry = BigIntTest::new()
        .set(BigIntTest::engines_count, 2_147_483_648)
        .create()
        .on(&tx)
        .await;
    check("L150", &msgs(&entry, BigIntTest::engines_count));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_when_integer_out_of_range_show_order_does_not_matter(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let entry = BigIntReverseTest::new()
        .set(BigIntReverseTest::engines_count, 2_147_483_648)
        .create()
        .on(&tx)
        .await;
    check("L155", &msgs(&entry, BigIntReverseTest::engines_count));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reply = |title: &str| {
        let r = UniqReply::new().set(UniqReply::title, title);
        r.set(UniqReply::content, "hello world")
    };
    let t = replied(&tx, "I'm unique!").await;
    let replies = t.assoc(RepliedTopic::replies);
    let r1 = replies.create(reply("r1")).on(&tx).await.unwrap();
    check("L171", &r1.valid().on(&tx).await.is_ok());
    let r2 = replies.create(reply("r2")).on(&tx).await;
    check("L174", &r2.is_ok());
    // `r2.content = "something else"`
    let r2 = reply("r2").set(UniqReply::content, "something else");
    let r2 = replies.create(r2).on(&tx).await;
    check("L177", &r2.is_ok());

    let t2 = replied(&tx, "I'm unique too!").await;
    let replies = t2.assoc(RepliedTopic::replies);
    let r3 = replies.create(reply("r3")).on(&tx).await.unwrap();
    check("L181", &r3.valid().on(&tx).await.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_object_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `scope: :topic` is the `parent_id` it is made of.
    let t = replied(&tx, "I'm unique!").await;
    let replies = t.assoc(RepliedTopic::replies);
    let reply = |title: &str| {
        let r = UniqReply::new().set(UniqReply::title, title);
        r.set(UniqReply::content, "hello world")
    };
    let r1 = replies.create(reply("r1")).on(&tx).await.unwrap();
    check("L216", &r1.valid().on(&tx).await.is_ok());
    let r2 = replies.create(reply("r2")).on(&tx).await;
    check("L219", &r2.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_polymorphic_object_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `scope: :writer` on a polymorphic belongs_to is `writer_id` and `writer_type`.
    let author = EssayAuthor::new()
        .set(EssayAuthor::name, "Sergey")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = loco_orm_conformance::ar::Person::new()
        .set(loco_orm_conformance::ar::Person::first_name, "Sergey")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let e1 = UniqEssay::new()
        .set(UniqEssay::name, "Essay")
        .set(UniqEssay::writer_id, author.id.get().to_string())
        .set(UniqEssay::writer_type, "Author")
        .create()
        .on(&tx)
        .await;
    check("L230", &e1.unwrap().valid().on(&tx).await.is_ok());
    let e2 = UniqEssay::new()
        .set(UniqEssay::name, "Essay")
        .set(UniqEssay::writer_id, person.id.get().to_string())
        .set(UniqEssay::writer_type, "Person")
        .create()
        .on(&tx)
        .await;
    check("L233", &e2.unwrap().valid().on(&tx).await.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_object_arg() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `validates_uniqueness_of(:topic)` is the foreign key `parent_id`.
    let t = replied(&tx, "I'm unique!").await;
    let replies = t.assoc(RepliedTopic::topic_replies);
    let reply = |title: &str| {
        let r = UniqReplyTopic::new().set(UniqReplyTopic::title, title);
        r.set(UniqReplyTopic::content, "hello world")
    };
    let r1 = replies.create(reply("r1")).on(&tx).await.unwrap();
    check("L251", &r1.valid().on(&tx).await.is_ok());
    let r2 = replies.create(reply("r2")).on(&tx).await;
    check("L254", &r2.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_scope_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = replied(&tx, "The earth is actually flat!").await;
    let replies = t.assoc(RepliedTopic::scoped_replies);
    let reply = |email: &str, name: &str, title: &str, content: &str| {
        let r = UniqReplyScoped::new()
            .set(UniqReplyScoped::author_name, name)
            .set(UniqReplyScoped::author_email_address, email)
            .set(UniqReplyScoped::title, title)
            .set(UniqReplyScoped::content, content);
        replies.create(r)
    };
    let joking = "You're joking!";
    let mail = "jeremy@rubyonrails.com";
    let alt = "jeremy_alt_email@rubyonrails.com";
    let r1 = reply(mail, "jeremy", joking, "Silly reply").on(&tx).await;
    check("L278", &r1.unwrap().valid().on(&tx).await.is_ok());
    let again = "Silly reply again...";
    let r2 = reply(mail, "jeremy", joking, again).on(&tx).await;
    check("L281", &r2.is_ok());
    // `r2.author_email_address = alt` then save.
    let r2 = reply(alt, "jeremy", joking, again).on(&tx).await;
    check("L284", &r2.is_ok());
    let (wrong, cubic) = ("You're wrong", "It's cubic");
    let r3 = reply(alt, "jeremy", wrong, cubic).on(&tx).await;
    check("L287", &r3.is_ok());
    // `r3.author_name = "jj"` then save, then back to `jeremy`: the stored row collides.
    let r3 = reply(alt, "jj", wrong, cubic).on(&tx).await;
    check("L290", &r3.is_ok());
    let back = r3
        .unwrap()
        .change()
        .set(UniqReplyScoped::author_name, "jeremy")
        .update()
        .on(&tx)
        .await;
    check("L293", &back.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_case_sensitive_uniqueness_with_special_sql_like_chars(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `%` and `_` are plain characters in an equality, not wildcards.
    for (key, title) in [
        ("L341", "I'm unique!"),
        ("L344", "I'm %"),
        ("L347", "I'm uniqu_!"),
    ] {
        let saved = UniqTopic::new()
            .set(UniqTopic::title, title)
            .create()
            .on(&tx)
            .await;
        check(key, &saved.is_ok());
    }
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_by_default_database_collation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = "david@loudthinking.com";
    let count = |email: &str| {
        Topic::query()
            .filter(Topic::author_email_address.eq(email))
            .count()
            .on(&tx)
    };
    check("L369", &count(david).await.unwrap());
    check(
        "L371",
        &UniqEmailTopic::new()
            .set(UniqEmailTopic::author_email_address, david)
            .validate_with()
            .on(&tx)
            .await
            .is_ok(),
    );
    let saved = UniqEmailTopic::new()
        .set(UniqEmailTopic::author_email_address, david)
        .create()
        .on(&tx)
        .await;
    check("L372", &saved.is_ok());
    // The default collation is case-sensitive here: `David@..` is another value.
    check(
        "L380",
        &UniqEmailTopic::new()
            .set(
                UniqEmailTopic::author_email_address,
                "David@loudthinking.com",
            )
            .validate_with()
            .on(&tx)
            .await
            .is_ok(),
    );
    let saved = UniqEmailTopic::new()
        .set(
            UniqEmailTopic::author_email_address,
            "David@loudthinking.com",
        )
        .create()
        .on(&tx)
        .await;
    check("L381", &saved.is_ok());
    check("L384", &count(david).await.unwrap());
    check("L385", &count("David@loudthinking.com").await.unwrap());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_case_sensitive_uniqueness() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = UniqTopicNullOk::new()
        .set(UniqTopicNullOk::title, "I'm unique!")
        .create()
        .on(&tx)
        .await;
    check("L392", &t.is_ok());
    let again = t
        .unwrap()
        .change()
        .set(UniqTopicNullOk::content, "Remaining unique")
        .update()
        .on(&tx)
        .await;
    check("L395", &again.is_ok());

    for (valid_key, save_key, title_key, parent_key, ne_key, title) in [
        ("L398", "L399", "L400", "L401", "L402", "I'M UNIQUE!"),
        ("L405", "L406", "L407", "L408", "L409", "I'M uNiQUe!"),
    ] {
        let valid = UniqTopicNullOk::new()
            .set(UniqTopicNullOk::title, title)
            .validate_with()
            .on(&tx)
            .await;
        check(valid_key, &valid.is_ok());
        let saved = UniqTopicNullOk::new()
            .set(UniqTopicNullOk::title, title)
            .create()
            .on(&tx)
            .await;
        check(save_key, &saved.is_ok());
        check(title_key, &msgs(&saved, UniqTopicNullOk::title));
        check(parent_key, &msgs(&saved, UniqTopicNullOk::parent_id));
        check(ne_key, &msgs(&saved, UniqTopicNullOk::title));
    }
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_non_standard_table_names(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The fixture row holds `value = 1000`.
    let i1 = UniqWarehouseThing::new()
        .set(UniqWarehouseThing::value, 1000)
        .create()
        .on(&tx)
        .await;
    check("L423", &i1.is_ok());
    check("L424", &!msgs(&i1, UniqWarehouseThing::value).is_empty());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_columns_which_are_sql_keywords(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `key` is quoted: validating a record on it raises nothing.
    let g = UniqGuid::new()
        .set(UniqGuid::key_, "foo")
        .validate_with()
        .on(&tx)
        .await;
    check("L443", &g.is_err());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Event.title has limit 5: SQLite does not truncate, Postgres raises `ValueTooLong`.
    match Dialect::current() {
        Dialect::Sqlite => {
            let e1 = UniqEvent::new()
                .set(UniqEvent::title, "abcdefgh")
                .create()
                .on(&tx)
                .await;
            check("L451", &e1.unwrap().valid().on(&tx).await.is_ok());
            let e2 = UniqEvent::new()
                .set(UniqEvent::title, "abcdefgh")
                .create()
                .on(&tx)
                .await;
            check("L454", &e2.is_ok());
        }
        Dialect::Postgres => {
            let e = UniqEvent::new()
                .set(UniqEvent::title, "abcdefgh")
                .create()
                .on(&tx)
                .await;
            check_err("L456", &e);
        }
    }
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_limit_and_utf8() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = "一二三四五六七八";
    match Dialect::current() {
        Dialect::Sqlite => {
            let e1 = UniqEvent::new()
                .set(UniqEvent::title, title)
                .create()
                .on(&tx)
                .await;
            check("L470", &e1.unwrap().valid().on(&tx).await.is_ok());
            let e2 = UniqEvent::new()
                .set(UniqEvent::title, title)
                .create()
                .on(&tx)
                .await;
            check("L473", &e2.is_ok());
        }
        Dialect::Postgres => {
            let e = UniqEvent::new()
                .set(UniqEvent::title, title)
                .create()
                .on(&tx)
                .await;
            check_err("L475", &e);
        }
    }
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_on_existing_relation() {
    if known_gap(OracleDialect::Sqlite, "uniqueness-sti-type")
        || known_gap(OracleDialect::Postgres, "uniqueness-sti-type")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `validates :event, uniqueness: true` is the rule of the `parent_id` key.
    let event = UniqEvent::new().create().on(&tx).await.unwrap();
    let topic = || UniqEventTopic::new().set(UniqEventTopic::event, &event);
    let first = topic().create().on(&tx).await.unwrap();
    check("L551", &first.valid().on(&tx).await.is_ok());
    let dup = topic().validate_with().on(&tx).await;
    check("L554", &dup.is_err());
    check("L555", &msgs(&dup, UniqEventTopic::parent_id));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_on_empty_relation() {
    if known_gap(OracleDialect::Sqlite, "uniqueness-sti-type")
        || known_gap(OracleDialect::Postgres, "uniqueness-sti-type")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = UniqEventTopic::new().validate_with().on(&tx).await;
    check("L560", &topic.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_after_create_performing_save(
) {
    if known_gap(OracleDialect::Sqlite, "after-create-record-in-hand")
        || known_gap(OracleDialect::Postgres, "after-create-record-in-hand")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The `after_create` saves again, naming the author after the title.
    let topic = UniqAfterCreateTopic::new()
        .set(UniqAfterCreateTopic::title, "Title1")
        .create()
        .on(&tx)
        .await;
    let named = topic.as_ref().is_ok_and(|t| {
        t.author_name
            .as_deref()
            .is_some_and(|a| a.starts_with("Title1"))
    });
    check("L618", &named);
    let topic2 = UniqAfterCreateTopic::new()
        .set(UniqAfterCreateTopic::title, "Title1")
        .validate_with()
        .on(&tx)
        .await;
    check("L621", &topic2.is_err());
    check("L622", &msgs(&topic2, UniqAfterCreateTopic::title));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_uuid() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let uuid = |n: u128| Uuid::from_u128(0x5eed_0000_0000_4000_8000_0000_0000_0000 + n);
    let item = UuidItem::new()
        .set(UuidItem::uuid, uuid(1))
        .set(UuidItem::title, "item1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let updated = item.change().set(UuidItem::title, "item1-title2").update();
    check("L629", &errors_of(&updated.on(&tx).await));
    // Updating a uuid-keyed record does not trip its own uniqueness rule.
    let item2 = UuidValidatingItem::new()
        .set(UuidValidatingItem::uuid, uuid(2))
        .set(UuidValidatingItem::title, "item2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let updated = item2
        .change()
        .set(UuidValidatingItem::title, "item2-title2")
        .update();
    check("L633", &errors_of(&updated.on(&tx).await));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_regular_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let item = CoolTopic::new().set(CoolTopic::title, "MyItem");
    let item = item.create().on(&tx).await;
    check("L638", &errors_of(&item));
    let item2 = CoolTopic::new()
        .set(CoolTopic::id, item.unwrap().id)
        .set(CoolTopic::title, "MyItem2")
        .validate_with()
        .on(&tx)
        .await;
    check("L641", &item2.is_err());
    check("L643", &msgs(&item2, CoolTopic::id));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_new_record() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let (_, sql) = Box::pin(capture(async {
        QlTopic::new()
            .set(QlTopic::title, "abc")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L667", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_changing_non_unique_attribute_and_unique_attribute_is_nil(
) {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let t = QlTopic::new().create().on(db).await.unwrap();
    check("L699", &t.title);
    // The unchanged `NULL` title is checked again: a unique index lets two `NULL`s through.
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::author_name, "John")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L701", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_uniqueness_on_custom_relation_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `validates_uniqueness_of :keyboard` is the key of the keyboard it names (`name`).
    let keyboard = LessonKeyboard::new()
        .set(LessonKeyboard::key_number, 1)
        .set(LessonKeyboard::name, "Keyboard #1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let lesson = LessonWithUniqKeyboard::new()
        .set(LessonWithUniqKeyboard::name, "Keyboard #1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The key of the relation is the keyboard's name, not its primary key.
    let named = lesson
        .related(LessonWithUniqKeyboard::keyboard)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    (named.key_number == keyboard.key_number)
        .then_some(())
        .expect("the lesson's keyboard");
    let another = LessonWithUniqKeyboard::new()
        .set(LessonWithUniqKeyboard::name, "Keyboard #1")
        .validate_with()
        .on(&tx)
        .await;
    check("L795", &another.is_err());
    check("L796", &msgs(&another, LessonWithUniqKeyboard::name));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_index_of_sublist_of_columns() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(
        db,
        "CREATE UNIQUE INDEX topics_index ON topics (author_name)",
    )
    .await;
    let t = QlTopicScoped::new()
        .set(QlTopicScoped::title, "abc")
        .set(QlTopicScoped::author_name, "John")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.clone()
            .change()
            .set(QlTopicScoped::content, "hello world")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L805", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopicScoped::author_name, "Amy")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L810", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_uniqueness_validation_for_model_with_composite_key(
) {
    use loco_orm_conformance::ar::mi::MiBookUniqueRevision as Book;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let one = Book::new()
        .set(Book::author_id, 1)
        .set(Book::id, 42)
        .set(Book::title, "Author 1's book")
        .set(Book::revision, 36)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let two = Book::new()
        .set(Book::author_id, 2)
        .set(Book::id, 42)
        .set(Book::title, "Author 2's book")
        .set(Book::revision, 37)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L850", &two.revision);
    let before = two.valid().on(&tx).await.is_ok();
    let taken = two
        .change()
        .set(Book::revision, one.revision)
        .validate_with()
        .on(&tx)
        .await;
    check(
        "L852",
        &serde_json::json!({ "from": before, "to": taken.is_ok() }),
    );
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validates_uniqueness_with_newline_chars() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = UniqTopicCi::new()
        .set(UniqTopicCi::title, "new\nline")
        .create()
        .on(&tx)
        .await;
    check("L162", &t.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_case_insensitive_uniqueness() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new = |title: Option<&str>, parent: Option<i32>| {
        let mut t = UniqTopicCiNullOk::new();
        if let Some(title) = title {
            t = t.set(UniqTopicCiNullOk::title, title);
        }
        if let Some(parent) = parent {
            t = t.set(UniqTopicCiNullOk::parent_id, parent);
        }
        t
    };
    let t = new(Some("I'm unique!"), Some(2)).create().on(&tx).await;
    check("L300", &t.is_ok());
    let again = t
        .unwrap()
        .change()
        .set(UniqTopicCiNullOk::content, "Remaining unique")
        .update()
        .on(&tx)
        .await;
    check("L303", &again.is_ok());

    let shout = Some("I'm UNIQUE!");
    check(
        "L306",
        &new(shout, Some(1)).validate_with().on(&tx).await.is_ok(),
    );
    let saved = new(shout, Some(1)).create().on(&tx).await;
    check("L307", &saved.is_ok());
    check("L308", &!msgs(&saved, UniqTopicCiNullOk::title).is_empty());
    check(
        "L309",
        &!msgs(&saved, UniqTopicCiNullOk::parent_id).is_empty(),
    );
    check("L310", &msgs(&saved, UniqTopicCiNullOk::title));

    let truly = Some("I'm truly UNIQUE!");
    check(
        "L313",
        &new(truly, Some(1)).validate_with().on(&tx).await.is_ok(),
    );
    let saved = new(truly, Some(1)).create().on(&tx).await;
    check("L314", &saved.is_ok());
    check("L315", &msgs(&saved, UniqTopicCiNullOk::title));
    check(
        "L316",
        &!msgs(&saved, UniqTopicCiNullOk::parent_id).is_empty(),
    );

    let t2 = new(truly, Some(4)).create().on(&tx).await;
    check("L319", &t2.is_ok());
    // `t2.parent_id = nil; t2.title = nil`: `allow_nil` skips them.
    let cleared = t2
        .unwrap()
        .change()
        .set(UniqTopicCiNullOk::parent_id, None)
        .set(UniqTopicCiNullOk::title, None);
    check("L323", &cleared.validate_with().on(&tx).await.is_ok());
    let cleared = cleared.update().on(&tx).await;
    check(
        "L324",
        &cleared.is_ok_and(|t| t.title.is_none() && t.parent_id.is_none()),
    );

    check(
        "L327",
        &new(Some("Я тоже уникальный!"), None)
            .create()
            .on(&tx)
            .await
            .is_ok(),
    );
    // Rails runs the next check only when the database lowers non-ASCII text: SQLite does
    // not, Postgres does.
    if Dialect::current() == Dialect::Postgres {
        let shout = Some("я тоже УНИКАЛЬНЫЙ!");
        check(
            "L332",
            &new(shout, None).validate_with().on(&tx).await.is_ok(),
        );
        check("L333", &new(shout, None).create().on(&tx).await.is_ok());
    }
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_case_insensitive_uniqueness_with_special_sql_like_chars(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for (key, title) in [
        ("L354", "I'm unique!"),
        ("L357", "I'm %"),
        ("L360", "I'm uniqu_!"),
    ] {
        let saved = UniqTopicCi::new()
            .set(UniqTopicCi::title, title)
            .create()
            .on(&tx)
            .await;
        check(key, &saved.is_ok());
    }
}

/// The class column of `topics`.
#[db_enum]
pub enum ReplyKind {
    #[stored("Reply")]
    Reply,
    #[stored("UniqueReply")]
    Unique,
    #[stored("SillyUniqueReply")]
    Silly,
}

/// `Topic` with its three lists of replies.
#[model(table_name = "topics")]
#[has_many(replies: PlainReply, foreign_key = parent_id)]
#[has_many(unique_replies: UniqueReply, foreign_key = parent_id)]
#[has_many(silly_unique_replies: SillyUniqueReply, foreign_key = parent_id)]
pub struct ReplyTopic {
    pub id: Id<ReplyTopic>,
    pub title: Option<String>,
}

/// `Reply < Topic`: no rule.
#[model(table_name = "topics", sti(column = type_, kinds = [ReplyKind::Reply, ReplyKind::Unique, ReplyKind::Silly]))]
pub struct PlainReply {
    pub id: Id<PlainReply>,
    #[column(name = "type")]
    pub type_: ReplyKind,
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<Id<ReplyTopic>>,
}

/// `UniqueReply < Reply`: `validates_uniqueness_of :content, scope: "parent_id"`.
#[model(table_name = "topics", sti(column = type_, kinds = [ReplyKind::Unique, ReplyKind::Silly], within = [PlainReply]))]
pub struct UniqueReply {
    pub id: Id<UniqueReply>,
    #[column(name = "type")]
    pub type_: ReplyKind,
    pub title: Option<String>,
    #[validate(uniqueness(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<Id<ReplyTopic>>,
}

/// `SillyUniqueReply < UniqueReply`: a struct names the rules of its parent again.
#[model(table_name = "topics", sti(column = type_, kinds = [ReplyKind::Silly], within = [PlainReply, UniqueReply]))]
pub struct SillyUniqueReply {
    pub id: Id<SillyUniqueReply>,
    #[column(name = "type")]
    pub type_: ReplyKind,
    pub title: Option<String>,
    #[validate(uniqueness(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<Id<ReplyTopic>>,
}

/// `validates_uniqueness_of` of a class holds for it and its descendants, each reply created through its topic's list: a
/// descendant collides with its parent's row, and a reply of a class without the rule does not.
#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_scoped_to_defining_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let content = "a barrel of fun";
    let t = ReplyTopic::new()
        .set(ReplyTopic::title, "What, me worry?")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let r1 = t
        .related(ReplyTopic::unique_replies)
        .create(
            UniqueReply::new()
                .set(UniqueReply::title, "r1")
                .set(UniqueReply::content, content),
        )
        .on(&tx)
        .await;
    check("L261", &r1.is_ok());
    let r2 = t
        .related(ReplyTopic::silly_unique_replies)
        .create(
            SillyUniqueReply::new()
                .set(SillyUniqueReply::title, "r2")
                .set(SillyUniqueReply::content, content),
        )
        .on(&tx)
        .await;
    check(
        "L264",
        &(msgs(&r2, SillyUniqueReply::content) != ["has already been taken"]),
    );
    // Only `UniqueReply` and its subclasses carry the rule.
    let r3 = t
        .related(ReplyTopic::replies)
        .create(
            PlainReply::new()
                .set(PlainReply::title, "r2")
                .set(PlainReply::content, content),
        )
        .on(&tx)
        .await;
    check("L269", &r3.is_ok_and(|r| r.type_ == ReplyKind::Reply));

    // Rails looks for the content among the unique replies (`type IN ('UniqueReply', 'SillyUniqueReply')`, recorded at
    // L261), so the plain reply `r2` of another topic does not take it from that topic's first unique reply.
    if known_gap(Dialect::Sqlite, "uniqueness-of-a-kind-sees-siblings")
        || known_gap(Dialect::Postgres, "uniqueness-of-a-kind-sees-siblings")
    {
        return;
    }
    let other = ReplyTopic::new()
        .set(ReplyTopic::title, "What, me worry?")
        .create()
        .on(&tx)
        .await
        .unwrap();
    other
        .related(ReplyTopic::replies)
        .create(
            PlainReply::new()
                .set(PlainReply::title, "r2")
                .set(PlainReply::content, content),
        )
        .on(&tx)
        .await
        .unwrap();
    let first = other
        .related(ReplyTopic::unique_replies)
        .create(
            UniqueReply::new()
                .set(UniqueReply::title, "r1")
                .set(UniqueReply::content, content),
        )
        .on(&tx)
        .await;
    check("L261#0", &first.is_ok());
}

/// The class column of `inept_wizards`.
#[db_enum]
pub enum WizardKind {
    #[stored("Conjurer")]
    Conjurer,
    #[stored("Thaumaturgist")]
    Thaumaturgist,
}

/// One class of the family: each names the rules of `Wizard` (`name`, an abstract class) and `IneptWizard` (`city`), which is
/// how a model has them here. A rule reads the rows of the whole family, whichever class it is declared on.
macro_rules! wizard {
    ($name:ident, [$($type_:tt)*], [$($sti:tt)*]) => {
        #[model(table_name = "inept_wizards", sti(column = type_ $($sti)*))]
        pub struct $name {
            pub id: Id<$name>,
            #[validate(uniqueness)]
            pub name: String,
            #[validate(uniqueness)]
            pub city: String,
            #[column(name = "type")]
            pub type_: $($type_)*,
        }
    };
}
wizard!(IneptWizard, [Option<WizardKind>], []);
wizard!(Conjurer, [WizardKind], [, kinds = [WizardKind::Conjurer], within = [IneptWizard]]);
wizard!(Thaumaturgist, [WizardKind], [, kinds = [WizardKind::Thaumaturgist], within = [IneptWizard]]);

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_straight_inheritance_uniqueness() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    /// `Class.new(name:, city:)`.
    macro_rules! wiz {
        ($class:ident, $name:literal, $city:literal) => {
            $class::new()
                .set($class::name, $name)
                .set($class::city, $city)
        };
    }
    let w1 = wiz!(IneptWizard, "Rincewind", "Ankh-Morpork")
        .create()
        .on(&tx)
        .await;
    check("L487", &w1.is_ok());

    // The rule of the base class.
    let w2 = wiz!(IneptWizard, "Rincewind", "Quirm")
        .validate_with()
        .on(&tx)
        .await;
    check("L491", &w2.is_ok());
    check("L492", &!msgs(&w2, IneptWizard::name).is_empty());
    check("L493", &msgs(&w2, IneptWizard::name));

    let w3 = wiz!(Conjurer, "Rincewind", "Quirm")
        .validate_with()
        .on(&tx)
        .await;
    check("L496", &w3.is_ok());
    check("L497", &!msgs(&w3, Conjurer::name).is_empty());
    check("L498", &msgs(&w3, Conjurer::name));

    let w4 = wiz!(Conjurer, "The Amazing Bonko", "Quirm")
        .create()
        .on(&tx)
        .await;
    check("L501", &w4.is_ok());

    let w5 = wiz!(Thaumaturgist, "The Amazing Bonko", "Lancre")
        .validate_with()
        .on(&tx)
        .await;
    check("L504", &w5.is_ok());
    check("L505", &!msgs(&w5, Thaumaturgist::name).is_empty());
    check("L506", &msgs(&w5, Thaumaturgist::name));

    let w6 = wiz!(Thaumaturgist, "Mustrum Ridcully", "Quirm")
        .validate_with()
        .on(&tx)
        .await;
    check("L509", &w6.is_ok());
    check("L510", &!msgs(&w6, Thaumaturgist::city).is_empty());
    check("L511", &msgs(&w6, Thaumaturgist::city));
}

/// `keyboards` with `validates_uniqueness_of :key_number`, its own primary key.
#[model(table_name = "keyboards")]
pub struct UniqueKeyboard {
    #[primary_key]
    #[validate(uniqueness)]
    pub key_number: i64,
    pub name: Option<String>,
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_of_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let create = async |key: i64| {
        UniqueKeyboard::new()
            .set(UniqueKeyboard::key_number, key)
            .create()
            .on(&tx)
            .await
            .unwrap()
    };
    create(10).await;
    let key2 = create(11).await;
    // `key2.key_number = 10`
    let moved = key2.change().rekey(10).validate_with().on(&tx).await;
    check(
        "L579",
        &(msgs(&moved, UniqueKeyboard::key_number) == ["has already been taken"]),
    );
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_ignores_itself_when_primary_key_changed(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t = UniqTopic::new()
        .set(UniqTopic::title, "This is a unique title")
        .create()
        .on(&tx)
        .await;
    check("L608", &t.is_ok());
    let t = t.unwrap();
    // `t.id += 1`: the rule leaves out the stored row, which still has the old id.
    let next = Id::new(t.id.get() + 1);
    let valid = t.clone().change().rekey(next).validate_with().on(&tx).await;
    check("L611", &valid.is_ok());
    let saved = t.change().rekey(next).update().on(&tx).await;
    check("L612", &saved.is_ok_and(|t| t.id == next));
}

/// `dashboards` with no primary key and `validates_uniqueness_of :dashboard_id`.
#[model(table_name = "dashboards", primary_key = none)]
pub struct KeylessDashboard {
    #[validate(uniqueness)]
    pub dashboard_id: String,
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_without_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new = |id: &str| KeylessDashboard::new().set(KeylessDashboard::dashboard_id, id);
    new("abc").create().on(&tx).await.unwrap();
    check("L592", &new("xyz").validate_with().on(&tx).await.is_ok());
    let taken = new("abc").validate_with().on(&tx).await;
    check(
        "L593",
        &(msgs(&taken, KeylessDashboard::dashboard_id) == ["has already been taken"]),
    );
    // `abc.dashboard_id = "def"; abc.save!`: a record without a key has no `change()`, so there is no save to refuse
    // (the compile error is `tests/ui/finder_find_without_primary_key`'s kind, not this row's).
    let why = "a keyless record has no `change()`: the save that raises does not compile";
    unchecked("L597", &["assert_raises"], why);
    unchecked("L600", &["assert_match"], why);
    unchecked("L601", &["assert_match"], why);
}

// ---- unit VA (D221): `conditions:` and the index-aware rows -------------------------------

use loco_orm_conformance::ar::va::{VaCondTopic, VaDayTopic};

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `conditions: -> { where(approved: true) }`: only approved topics count.
    VaCondTopic::new()
        .set(VaCondTopic::title, "I'm a topic")
        .set(VaCondTopic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    VaCondTopic::new()
        .set(VaCondTopic::title, "I'm an unapproved topic")
        .set(VaCondTopic::approved, false)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t3 = VaCondTopic::new()
        .set(VaCondTopic::title, "I'm a topic")
        .set(VaCondTopic::approved, true)
        .validate_with()
        .on(&tx)
        .await;
    check("L520", &t3.is_ok());
    let t4 = VaCondTopic::new()
        .set(VaCondTopic::title, "I'm an unapproved topic")
        .set(VaCondTopic::approved, false)
        .validate_with()
        .on(&tx)
        .await;
    check("L523", &t4.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validate_uniqueness_with_conditions_with_record_arg(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `conditions: ->(record) { where(written_on: the record's day) }`.
    let midday = chrono::NaiveDate::from_ymd_opt(2024, 5, 17)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let todays = VaDayTopic::new()
        .set(VaDayTopic::title, "Highlights of the Day")
        .set(VaDayTopic::written_on, midday)
        .create()
        .on(&tx)
        .await;
    check("L540", &todays.is_ok());
    let duplicate = VaDayTopic::new()
        .set(VaDayTopic::title, "Highlights of the Day")
        .set(
            VaDayTopic::written_on,
            midday + chrono::Duration::minutes(1),
        )
        .validate_with()
        .on(&tx)
        .await;
    check("L543", &duplicate.is_err());
    let tomorrows = VaDayTopic::new()
        .set(VaDayTopic::title, "Highlights of the Day")
        .set(VaDayTopic::written_on, midday + chrono::Duration::days(1))
        .validate_with()
        .on(&tx)
        .await;
    check("L546", &tomorrows.is_ok());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_changing_non_unique_attribute() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::author_name, "John")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L678", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_changing_unique_attribute() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::title, "abc v2")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L689", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_conditions() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let t = QlTopicConditions::new()
        .set(QlTopicConditions::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopicConditions::title, "abc v2")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L712", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_case_sensitive() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (title)").await;
    let t = QlTopicCaseSensitive::new()
        .set(QlTopicCaseSensitive::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopicCaseSensitive::title, "abc v2")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L723", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_partial_index() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(
        db,
        "CREATE UNIQUE INDEX topics_index ON topics (title) WHERE approved",
    )
    .await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::author_name, "John")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L736", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_non_unique_index() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE INDEX topics_index ON topics (title)").await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::author_name, "John")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L747", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_scope() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(
        db,
        "CREATE UNIQUE INDEX topics_index ON topics (author_name, title)",
    )
    .await;
    let t = QlTopicScoped::new()
        .set(QlTopicScoped::title, "abc")
        .set(QlTopicScoped::author_name, "John")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.clone()
            .change()
            .set(QlTopicScoped::content, "hello world")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L758", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopicScoped::author_name, "Amy")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L763", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_uniqueness_on_relation() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(db, "CREATE UNIQUE INDEX topics_index ON topics (parent_id)").await;
    let e1 = QlEvent::new()
        .set(QlEvent::title, "abc")
        .create()
        .on(db)
        .await
        .unwrap();
    let e2 = QlEvent::new()
        .set(QlEvent::title, "cde")
        .create()
        .on(db)
        .await
        .unwrap();
    let t = QlTopicWithEvent::new()
        .set(
            QlTopicWithEvent::parent_id,
            i32::try_from(*e1.id.get()).unwrap(),
        )
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.clone()
            .change()
            .set(QlTopicWithEvent::content, "hello world")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L777", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(
                QlTopicWithEvent::parent_id,
                i32::try_from(*e2.id.get()).unwrap(),
            )
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L782", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_index_of_columns_list_and_extra_columns() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(
        db,
        "CREATE UNIQUE INDEX topics_index ON topics (title, author_name)",
    )
    .await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .set(QlTopic::author_name, "John")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::content, "hello world")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L821", &sql.statements.len());
}

#[tokio::test]
async fn validations__uniqueness_validation__test_expression_index() {
    // Rails runs this row on PostgreSQL only.
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    ddl(
        db,
        "CREATE UNIQUE INDEX topics_index ON topics ((LOWER(title)))",
    )
    .await;
    let t = QlTopic::new()
        .set(QlTopic::title, "abc")
        .set(QlTopic::author_name, "John")
        .create()
        .on(db)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        t.change()
            .set(QlTopic::content, "hello world")
            .validate_with()
            .on(db)
            .await
    }))
    .await;
    check("L834", &sql.statements.len());
}

// A row that was `na(R04)` (unit XN, D3302): an integer given to a string column is its text.
#[tokio::test]
async fn validations__uniqueness_validation__test_validate_case_sensitive_uniqueness_with_attribute_passed_as_integer(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.create!("title" => 101)`: the title is `"101"`.
    let title = 101.to_string();
    UniqTopic::new()
        .set(UniqTopic::title, title.clone())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let second = UniqTopic::new()
        .set(UniqTopic::title, title)
        .validate_with()
        .on(&tx)
        .await;
    check("L417", &second.is_err());
    check("L418", &msgs(&second, UniqTopic::title));
}

#[tokio::test]
async fn validations__uniqueness_validation__test_validates_uniqueness_inside_scoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.where(author_name: "David").scoping { .. }`: the uniqueness check does not read the
    // scope, so the same title under another author is taken.
    let scope = UniqTopic::filter(UniqTopic::author_name.eq("David")).scoping();
    let titled = |author: &str| {
        let topic = UniqTopic::new().set(UniqTopic::title, "I'm unique!");
        scope.all().build(topic.set(UniqTopic::author_name, author))
    };
    let t1 = titled("Mary").create().on(&tx).await;
    check("L432", &t1.is_ok());
    let t2 = titled("David").create().on(&tx).await;
    check("L434", &t2.is_err());
}
