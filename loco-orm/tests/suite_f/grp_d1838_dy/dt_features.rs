//! Unit DT (D235): delegated types, typed instrumentation events and composite-link reflection.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §128 is `guide_delegated_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::load::RelationInfo;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, Operation};

#[model(table_name = "dt_messages")]
pub struct Message {
    pub id: Id<Message>,
    pub subject: String,
}

#[model(table_name = "dt_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}

#[model(table_name = "dt_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

/// `delegated_type :entryable, types: %w[Message Comment]` and, over the same columns,
/// `delegated_type :thing, types: %w[Post]`.
#[model(table_name = "dt_entries")]
#[delegated_type(entryable(Message, Comment))]
#[delegated_type(thing(Post), over = entryable)]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Comment, Post)]
    pub entryable: EntryEntryable,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE dt_messages (id INTEGER PRIMARY KEY AUTOINCREMENT, subject TEXT NOT NULL)",
    "CREATE TABLE dt_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)",
    "CREATE TABLE dt_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE dt_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     entryable_type TEXT NOT NULL, entryable_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS dt_entries",
    "DROP TABLE IF EXISTS dt_messages",
    "DROP TABLE IF EXISTS dt_comments",
    "DROP TABLE IF EXISTS dt_posts",
    "CREATE TABLE dt_messages (id bigserial PRIMARY KEY, subject text NOT NULL)",
    "CREATE TABLE dt_comments (id bigserial PRIMARY KEY, body text NOT NULL)",
    "CREATE TABLE dt_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE dt_entries (id bigserial PRIMARY KEY, \
     entryable_type text NOT NULL, entryable_id bigint NOT NULL)",
];

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn scope_sql() {
    // Rails `Entry.messages`: `WHERE entries.entryable_type = 'Message'`; the custom `thing` set
    // reads the same column.
    snap(
        "messages",
        |d| Entry::messages().select(Entry::id).to_sql(d),
        r#"SELECT "dt_entries"."id" FROM "dt_entries" WHERE "dt_entries"."entryable_type" = ?"#,
        r#"SELECT "dt_entries"."id" FROM "dt_entries" WHERE "dt_entries"."entryable_type" = $1"#,
    );
}

#[test]
fn reflection() {
    assert_eq!(
        Entry::DELEGATED
            .iter()
            .map(|d| (d.role, d.types))
            .collect::<Vec<_>>(),
        [
            ("entryable", &["Message", "Comment"][..]),
            ("thing", &["Post"][..])
        ]
    );
    assert_eq!(Entry::DELEGATED[0].foreign_type, "entryable_type");
    assert_eq!(Entry::DELEGATED[0].foreign_key, "entryable_id");
    assert_eq!(
        Entry::entryable_types()
            .iter()
            .map(|c| c.name())
            .collect::<Vec<_>>(),
        ["Message", "Comment"]
    );
    assert_eq!(
        Entry::thing_types()
            .iter()
            .map(|c| c.name())
            .collect::<Vec<_>>(),
        ["Post"]
    );
    assert_eq!(EntryEntryableClass::Message.singular(), "message");
    assert!(EntryEntryableClass::Comment.is_comment());
    assert!(!EntryEntryableClass::Comment.is_message());
    assert_eq!(
        EntryEntryableClass::from_stored("Post"),
        Some(EntryEntryableClass::Post)
    );
    assert_eq!(EntryEntryableClass::from_stored("Other"), None);
    assert_eq!(
        Entry::build_entryable(EntryEntryableClass::Comment).class(),
        EntryEntryableClass::Comment
    );
}

/// `Entry.create! entryable: Message.new(..)`, `Entry.create! thing: post`, the typed accessors.
async fn delegated_behaviour(db: &Db) -> Result<()> {
    let message = Message::new()
        .set(Message::subject, "Hello world!")
        .create()
        .on(db)
        .await?;
    let comment = Comment::new()
        .set(Comment::body, "a comment")
        .create()
        .on(db)
        .await?;
    let post = Post::new()
        .set(Post::title, "a post")
        .create()
        .on(db)
        .await?;
    let with_message = Entry::new()
        .set(Entry::entryable, message.id)
        .create()
        .on(db)
        .await?;
    let with_comment = Entry::new()
        .set(Entry::entryable, comment.id)
        .create()
        .on(db)
        .await?;
    let with_post = Entry::new()
        .set(Entry::entryable, post.id)
        .create()
        .on(db)
        .await?;

    // `entryable_class`, `entryable_name`, `thing_class`: the class of the stored type, whichever
    // declaration reads it.
    assert_eq!(with_message.entryable_class(), EntryEntryableClass::Message);
    assert_eq!(with_comment.entryable_name().singular(), "comment");
    assert_eq!(with_message.thing_class(), EntryEntryableClass::Message);
    assert_eq!(with_post.thing_class(), EntryEntryableClass::Post);

    // Predicates, per declaration.
    assert!(with_message.is_message() && !with_message.is_comment());
    assert!(with_post.is_post() && !with_message.is_post());

    // Scopes.
    let messages = Entry::messages().order(Entry::id).all().on(db).await?;
    assert_eq!(messages.len(), 1);
    assert!(messages[0].is_message());
    assert_eq!(Entry::comments().count().on(db).await?, 1);
    assert_eq!(Entry::posts().count().on(db).await?, 1);

    // The delegate's key, and the explicit load.
    assert_eq!(with_message.message_id(), Some(message.id));
    assert_eq!(with_message.comment_id(), None);
    assert_eq!(
        with_message.message().on(db).await?.map(|m| m.subject),
        Some("Hello world!".to_owned())
    );
    assert!(with_message.comment().on(db).await?.is_none());
    Ok(())
}

/// The guide page (§128): the same calls, run.
async fn guide_delegated_page(db: &Db) -> Result<()> {
    let message = Message::new()
        .set(Message::subject, "guide")
        .create()
        .on(db)
        .await?;
    let entry = Entry::new()
        .set(Entry::entryable, message.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(entry.entryable_class().singular(), "message");
    assert!(entry.is_message() && !entry.is_comment());
    let messages = Entry::messages().all().on(db).await?;
    assert!(messages.iter().any(|m| m.id == entry.id));
    let id: Option<Id<Message>> = entry.message_id();
    assert_eq!(id, Some(message.id));
    let delegate: Option<Message> = entry.message().on(db).await?;
    assert_eq!(delegate.map(|m| m.id), Some(message.id));
    let types: &[EntryEntryableClass] = Entry::entryable_types();
    assert_eq!(types.len(), 2);
    let built = Entry::build_entryable(EntryEntryableClass::Message);
    assert_eq!(built.class(), EntryEntryableClass::Message);
    Ok(())
}

/// `instantiation.active_record` and the statement event's `operation`, `is_async`, `lock_wait`.
async fn instrumentation(db: &Db) -> Result<()> {
    let statements: Arc<Mutex<Vec<(Operation, bool, bool)>>> = Arc::default();
    let sink = Arc::clone(&statements);
    db.on_statement(move |event| {
        sink.lock().unwrap().push((
            event.operation(),
            event.is_async(),
            event.lock_wait().is_some(),
        ));
    });
    let instantiated: Arc<Mutex<Vec<(String, usize)>>> = Arc::default();
    let sink = Arc::clone(&instantiated);
    db.on_instantiation(move |event| {
        sink.lock()
            .unwrap()
            .push((event.model().to_owned(), event.record_count()));
    });

    let rows = Message::query().all().on(db).await?;
    assert_eq!(
        instantiated.lock().unwrap().last(),
        Some(&("Message".to_owned(), rows.len()))
    );
    // A foreground read on the pool: a `Select`, not async, with a lock wait.
    assert_eq!(
        statements.lock().unwrap().last(),
        Some(&(Operation::Select, false, true))
    );
    // `load_async`: the same statement, flagged.
    let mut loading = Message::query().load_async().on(db).await.unwrap();
    loading.get().await?;
    assert_eq!(
        statements
            .lock()
            .unwrap()
            .last()
            .map(|(op, asynchronous, _)| (*op, *asynchronous)),
        Some((Operation::Select, true))
    );
    // A write is an `Insert`.
    Message::new()
        .set(Message::subject, "one more")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        statements.lock().unwrap().last().map(|s| s.0),
        Some(Operation::Insert)
    );
    Ok(())
}

/// A parent keyed on two columns, and a child over `(shop, parent_id)`.
#[model(table_name = "dt_parents", primary_key = (shop, id))]
pub struct Parent {
    pub shop: i32,
    pub id: i64,
}

#[model(table_name = "dt_kids")]
#[belongs_to(parent: Parent, foreign_key = (shop, parent_id))]
#[belongs_to(shop_row: Parent, foreign_key = shop, primary_key = shop)]
pub struct Kid {
    pub id: Id<Kid>,
    pub shop: i32,
    pub parent_id: i64,
}

#[test]
fn composite_link_columns() {
    // Rails `reflection.foreign_key` of `belongs_to :blog_post` over `[:blog_id, :blog_post_id]`.
    let columns = RelationInfo::foreign_key_columns(Kid::parent);
    assert_eq!(
        columns.iter().map(|c| c.name()).collect::<Vec<_>>(),
        ["shop", "parent_id"]
    );
    let one = RelationInfo::foreign_key_columns(Kid::shop_row);
    assert_eq!(one.iter().map(|c| c.name()).collect::<Vec<_>>(), ["shop"]);
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    delegated_behaviour(db).await?;
    guide_delegated_page(db).await?;
    instrumentation(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("dt_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE dt_entries",
        "DROP TABLE dt_messages",
        "DROP TABLE dt_comments",
        "DROP TABLE dt_posts",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
