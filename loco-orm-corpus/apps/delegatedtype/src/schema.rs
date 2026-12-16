//! Migrations and models: entries delegate to messages and comments, and (a second declaration) to posts.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("messages", |t| {
            t.id();
            t.string("subject").limit(30);
        });
        s.create_table("comments", |t| {
            t.id();
            t.string("body").limit(30);
        });
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(30);
        });
        s.create_table("receipts", |t| {
            t.id();
            t.string("entryable_type").limit(20);
            t.big_integer("entryable_id");
        });
        s.create_table("entries", |t| {
            t.id();
            t.string("entryable_type").limit(20);
            t.big_integer("entryable_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_tables", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "messages")]
pub struct Message {
    pub id: Id<Message>,
    pub subject: String,
}

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "entries")]
#[delegated_type(entryable(Message, Comment))]
#[delegated_type(thing(Post), over = entryable)]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Comment, Post)]
    pub entryable: EntryEntryable,
}

/// `delegated_type :entryable, types: %w[Message Comment], dependent: :destroy`
#[model(table_name = "receipts")]
#[delegated_type(entryable(Message, Comment))]
pub struct Receipt {
    pub id: Id<Receipt>,
    #[polymorphic(Message, Comment, dependent = delete)]
    pub entryable: ReceiptEntryable,
}
