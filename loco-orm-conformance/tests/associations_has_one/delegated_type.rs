//! `delegated_type_test.rb` (unit DT, D235): `#[delegated_type]`.
//!
//! `Entry.create! entryable: Message.new(subject: ..)` is the delegate created first and the
//! entry pointing at its key (`Entry::new().entryable(message.id)`): the macro's closed key enum
//! is what `entryable_type`/`entryable_id` hold. `entryable_class` is the typed
//! `EntryEntryableClass`, `entryable_name` the same value (its `singular()` is the name string
//! and `is_message()` the inquirer), `Entry.messages` is `Entry::messages()`, `message` is an
//! explicit `entry.message(&tx).await`.
#![allow(clippy::too_many_lines)]

use loco_orm_conformance::ar::dt::{
    DtAccount, DtUuidEntry, DtUuidEntryEntryable, Entry, EntryEntryableBuilt, EntryEntryableClass,
    Message, Recipient,
};
use loco_orm_conformance::models::{Comment, Post};
use loco_orm_conformance::oracle::{check_held, check_instants, rails_skipped, Instants};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::u::{UuidComment, UuidMessage};

/// `fixtures :comments, :accounts, :posts` (`delegated_type_test.rb:13`).
const FIXTURES: &[&str] = &["comments", "accounts", "posts"];

/// The class (Rails `record.class`) of a stored delegate, as the oracle records it.
struct ClassOf(&'static str);
impl loco_orm_conformance::ser::Ser for ClassOf {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

const fn class_of<M: loco_orm::Model>(_record: &M) -> ClassOf {
    ClassOf(M::NAME)
}

/// The three entries of `setup`.
struct Setup {
    message: Message,
    with_message: Entry,
    with_comment: Entry,
    with_post: Entry,
}

/// `setup do .. end` (`delegated_type_test.rb:15`): an entry of a new message, of the `greetings`
/// comment and, through `thing`, of the `welcome` post, all for the `signals37` account.
async fn setup(tx: &Transaction<'_>) -> Setup {
    let account = DtAccount::find(Id::new(1)).on(tx).await.unwrap();
    let message = Message::new()
        .set(Message::subject, "Hello world!")
        .create()
        .on(tx)
        .await
        .unwrap();
    let with_message = Entry::new()
        .set(Entry::entryable, message.id)
        .set(Entry::account_id, account.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let comment = Comment::find(Id::new(1)).on(tx).await.unwrap();
    let with_comment = Entry::new()
        .set(Entry::entryable, comment.id)
        .set(Entry::account_id, account.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let post = Post::find(Id::new(1)).on(tx).await.unwrap();
    let with_post = Entry::new()
        .set(Entry::entryable, post.id)
        .set(Entry::account_id, account.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    Setup {
        message,
        with_message,
        with_comment,
        with_post,
    }
}

#[tokio::test]
async fn delegated_type__test_delegated_types() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let names: Vec<&str> = Entry::entryable_types()
        .iter()
        .map(|class| class.name())
        .collect();
    check("L28", &names);
}

#[tokio::test]
async fn delegated_type__test_delegated_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check("L32", &s.with_message.entryable_class());
    check("L33", &s.with_comment.entryable_class());
}

#[tokio::test]
async fn delegated_type__test_delegated_class_with_custom_foreign_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check("L37", &s.with_message.thing_class());
    check("L38", &s.with_comment.thing_class());
    check("L39", &s.with_post.thing_class());
}

#[tokio::test]
async fn delegated_type__test_delegated_type_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    let name = s.with_message.entryable_name();
    check("L43", &name.singular());
    check("L44", &name.is_message());
    let name = s.with_comment.entryable_name();
    check("L46", &name.singular());
    check("L47", &name.is_comment());
}

#[tokio::test]
async fn delegated_type__test_delegated_type_predicates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check("L51", &s.with_message.is_message());
    check("L52", &s.with_message.is_comment());
    check("L54", &s.with_comment.is_comment());
    check("L55", &s.with_comment.is_message());
}

#[tokio::test]
async fn delegated_type__test_delegated_type_predicates_with_custom_foreign_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check("L59", &s.with_post.is_post());
    check("L60", &s.with_message.is_post());
    check("L61", &s.with_comment.is_post());
}

#[tokio::test]
async fn delegated_type__test_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let message = Entry::messages()
        .order(Entry::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L65", &message.map(|e| e.is_message()));
    let comment = Entry::comments()
        .order(Entry::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L66", &comment.map(|e| e.is_comment()));
}

#[tokio::test]
async fn delegated_type__test_scope_with_custom_foreign_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let post = Entry::posts()
        .order(Entry::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L70", &post.map(|e| e.is_post()));
}

#[tokio::test]
async fn delegated_type__test_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    let message = s.with_message.message().on(&tx).await.unwrap();
    check("L74", &message.map(|m| m.id == s.message.id));
    check("L75", &s.with_message.comment().on(&tx).await.unwrap());
    let comment = s.with_comment.comment().on(&tx).await.unwrap();
    check("L77", &comment.map(|c| c.id == Id::new(1)));
    check("L78", &s.with_comment.message().on(&tx).await.unwrap());
}

#[tokio::test]
async fn delegated_type__test_association_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check_held(
        "L82",
        &["assert_equal"],
        s.with_message.message_id() == Some(s.message.id),
    );
    check("L83", &s.with_message.comment_id());
    check("L85", &s.with_comment.comment_id());
    check("L86", &s.with_comment.message_id());
}

#[tokio::test]
async fn delegated_type__test_association_uuid() {
    // Rails skips it unless the adapter is PostgreSQL (`uuid_*` tables).
    // Rails guard: delegated_type_test.rb:90 `skip unless current_adapter?(:PostgreSQLAdapter)` (the uuid_* tables exist on PostgreSQL only); the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let message = UuidMessage::new()
        .set(UuidMessage::uuid, Uuid::new_v4())
        .set(UuidMessage::subject, "Hello world!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let with_message = DtUuidEntry::new()
        .set(DtUuidEntry::uuid, Uuid::new_v4())
        .set(
            DtUuidEntry::entryable,
            DtUuidEntryEntryable::UuidMessage(message.uuid),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = UuidComment::new()
        .set(UuidComment::uuid, Uuid::new_v4())
        .set(UuidComment::content, "comment")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let with_comment = DtUuidEntry::new()
        .set(DtUuidEntry::uuid, Uuid::new_v4())
        .set(
            DtUuidEntry::entryable,
            DtUuidEntryEntryable::UuidComment(comment.uuid),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L92",
        &["assert_equal"],
        with_message.uuid_message_id() == Some(message.uuid),
    );
    check("L93", &with_message.uuid_comment_id());
    check_held(
        "L95",
        &["assert_equal"],
        with_comment.uuid_comment_id() == Some(comment.uuid),
    );
    check("L96", &with_comment.uuid_message_id());
}

#[tokio::test]
async fn delegated_type__test_touch_account() {
    let cx = Cx::at(
        FIXTURES,
        loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default(),
    )
    .await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    // `previous_*_updated_at`: stamped before the clock moves. `travel 5.seconds` is stamps set
    // back by `update_all` (no touch), so the touch below is what moves them again.
    let before = chrono::DateTime::from_timestamp(1_800_000_000, 0)
        .unwrap_or_default()
        .naive_utc()
        - chrono::Duration::days(3);
    Message::filter(Message::id.eq(s.message.id))
        .change()
        .set(Message::updated_at, Some(before))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    Entry::filter(Entry::id.eq(s.with_message.id))
        .change()
        .set(Entry::updated_at, Some(before))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    DtAccount::filter(DtAccount::id.eq(Id::new(1)))
        .change()
        .set(DtAccount::updated_at, Some(before))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    Recipient::new()
        .set(Recipient::message_id, s.message.id)
        .set(Recipient::email_address, "test@test.com")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let entry = s.with_message.reload().on(&tx).await.unwrap();
    let account = entry.related(Entry::account).first().on(&tx).await;
    let account = account.unwrap().unwrap();
    let message = entry.message().on(&tx).await.unwrap().unwrap();
    check_instants(
        "L108",
        Instants::NotEqual,
        account.updated_at.unwrap_or_default(),
        before,
    );
    check_instants(
        "L109",
        Instants::NotEqual,
        entry.updated_at.unwrap_or_default(),
        before,
    );
    check_instants(
        "L110",
        Instants::NotEqual,
        message.updated_at.unwrap_or_default(),
        before,
    );
}

#[tokio::test]
async fn delegated_type__test_builder_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    // `assert_respond_to Entry.new, :build_entryable`: every type of the `entryable` declaration
    // has a builder, and the builder's delegate is that class.
    let buildable = Entry::DELEGATED
        .iter()
        .find(|d| d.role == "entryable")
        .map(|d| {
            d.types.iter().all(|stored| {
                EntryEntryableClass::from_stored(stored)
                    .is_some_and(|class| Entry::build_entryable(class).class().name() == *stored)
            })
        });
    check("L114", &buildable);
    // `Entry.new(entryable_type: "Message").build_entryable.class`: the delegate itself, created
    // from the built shape, is a `Message`.
    let class = match Entry::build_entryable(EntryEntryableClass::Message) {
        EntryEntryableBuilt::Message(shape) => class_of(&shape.create().on(&tx).await.unwrap()),
        EntryEntryableBuilt::Comment(shape) => class_of(
            &shape
                .set(Comment::body, "x")
                .set(Comment::post_id, 1)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        ),
        EntryEntryableBuilt::Post(shape) => class_of(
            &shape
                .set(Post::title, "x")
                .set(Post::body, "y")
                .create()
                .on(&tx)
                .await
                .unwrap(),
        ),
    };
    check("L115", &class);
}
