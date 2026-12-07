//! `delegated_type_test.rb` (unit DT, D235): `#[delegated_type]`.
//!
//! `Entry.create! entryable: Message.new(subject: ..)` is the delegate created first and the
//! entry pointing at its key (`Entry::new().entryable(message.id)`): the macro's closed key enum
//! is what `entryable_type`/`entryable_id` hold. `entryable_class` is the typed
//! `EntryEntryableClass`, `entryable_name` the same value (its `singular()` is the name string
//! and `is_message()` the inquirer), `Entry.messages` is `Entry::messages()`, `message` is an
//! explicit `entry.message(&tx).await`.
#![allow(clippy::too_many_lines)]

use loco_orm_conformance::ar::dt::{DtAccount, Entry, EntryEntryableClass, Message, Recipient};
use loco_orm_conformance::models::{Comment, Post};
use loco_orm_conformance::oracle::{check_instants, rails_skipped, Instants};
use loco_orm_conformance::prelude::*;

/// `fixtures :comments, :accounts, :posts` (`delegated_type_test.rb:13`).
const FIXTURES: &[&str] = &["comments", "accounts", "posts"];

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
    let account = DtAccount::find(Id::new(1), tx).await.unwrap();
    let message = Message::new()
        .subject("Hello world!")
        .create(tx)
        .await
        .unwrap();
    let with_message = Entry::new()
        .entryable(message.id)
        .account_id(account.id)
        .create(tx)
        .await
        .unwrap();
    let comment = Comment::find(Id::new(1), tx).await.unwrap();
    let with_comment = Entry::new()
        .entryable(comment.id)
        .account_id(account.id)
        .create(tx)
        .await
        .unwrap();
    let post = Post::find(Id::new(1), tx).await.unwrap();
    let with_post = Entry::new()
        .entryable(post.id)
        .account_id(account.id)
        .create(tx)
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
    let message = Entry::messages().order_by(Entry::id).first(&tx).await.unwrap();
    check("L65", &message.map(|e| e.is_message()));
    let comment = Entry::comments().order_by(Entry::id).first(&tx).await.unwrap();
    check("L66", &comment.map(|e| e.is_comment()));
}

#[tokio::test]
async fn delegated_type__test_scope_with_custom_foreign_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let post = Entry::posts().order_by(Entry::id).first(&tx).await.unwrap();
    check("L70", &post.map(|e| e.is_post()));
}

#[tokio::test]
async fn delegated_type__test_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    let message = s.with_message.message(&tx).await.unwrap();
    check("L74", &message.map(|m| m.id == s.message.id));
    check("L75", &s.with_message.comment(&tx).await.unwrap());
    let comment = s.with_comment.comment(&tx).await.unwrap();
    check("L77", &comment.map(|c| c.id == Id::new(1)));
    check("L78", &s.with_comment.message(&tx).await.unwrap());
}

#[tokio::test]
async fn delegated_type__test_association_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let s = setup(&tx).await;
    check("L82", &s.with_message.message_id());
    check("L83", &s.with_message.comment_id());
    check("L85", &s.with_comment.comment_id());
    check("L86", &s.with_comment.message_id());
}

#[tokio::test]
async fn delegated_type__test_association_uuid() {
    // Rails skips it unless the adapter is PostgreSQL; its `UuidEntry` reads the key from
    // `entryable_uuid`, a column the morph field does not name (gap `delegated-type-custom-columns`).
    if rails_skipped() {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "delegated-type-custom-columns",
    ) {
        return;
    }
    unreachable!("known gap: delegated-type-custom-columns");
}

#[tokio::test]
async fn delegated_type__test_touch_account() {
    let cx = Cx::at(FIXTURES, loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()).await;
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
        .updated_at(Some(before))
        .update_all(&tx)
        .await
        .unwrap();
    Entry::filter(Entry::id.eq(s.with_message.id))
        .change()
        .updated_at(Some(before))
        .update_all(&tx)
        .await
        .unwrap();
    DtAccount::filter(DtAccount::id.eq(Id::new(1)))
        .change()
        .updated_at(Some(before))
        .update_all(&tx)
        .await
        .unwrap();
    Recipient::new()
        .message_id(s.message.id)
        .email_address("test@test.com")
        .create(&tx)
        .await
        .unwrap();
    let entry = s.with_message.reload(&tx).await.unwrap();
    let account = DtAccount::find(Id::new(1), &tx).await.unwrap();
    let message = Message::find(s.message.id, &tx).await.unwrap();
    check_instants("L108", Instants::NotEqual, account.updated_at.unwrap_or_default(), before);
    check_instants("L109", Instants::NotEqual, entry.updated_at.unwrap_or_default(), before);
    check_instants("L110", Instants::NotEqual, message.updated_at.unwrap_or_default(), before);
}

#[tokio::test]
async fn delegated_type__test_builder_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check(
        "L114",
        &Entry::DELEGATED.iter().any(|d| d.role == "entryable"),
    );
    check(
        "L115",
        &Entry::build_entryable(EntryEntryableClass::Message).class(),
    );
}
