//! Uuidx2 (XJ, D2903): uuid keys under a polymorphic reference, a through and batches.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUuidx2;

impl Change for CreateUuidx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.uuid_id();
            t.string("name").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("posts", |t| {
            t.uuid_id();
            t.uuid("account_id");
            t.string("title").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("accounts").column("account_id");
        });
        s.create_table("tags", |t| {
            t.uuid_id();
            t.string("label").limit(20);
        });
        s.create_table("post_tags", |t| {
            t.uuid_id();
            t.uuid("post_id");
            t.uuid("tag_id");
        });
        s.create_table("comments", |t| {
            t.uuid_id();
            t.string("subject_type").limit(20);
            t.uuid("subject_id");
            t.string("body").limit(20);
            t.index(["subject_type", "subject_id"]);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000003, "create_uuidx2", CreateUuidx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post, dependent = delete)]
#[has_many(comments: Comment, as = subject)]
pub struct Account {
    #[primary_key]
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(account: Account)]
#[has_many(comments: Comment, as = subject)]
#[has_many(post_tags: PostTag)]
#[has_many(tags: Tag, through = post_tags, source = tag)]
pub struct Post {
    #[primary_key]
    pub id: Uuid,
    pub account_id: Uuid,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(post_tags: PostTag)]
pub struct Tag {
    #[primary_key]
    pub id: Uuid,
    pub label: String,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct PostTag {
    #[primary_key]
    pub id: Uuid,
    pub post_id: Uuid,
    pub tag_id: Uuid,
}

#[model]
pub struct Comment {
    #[primary_key]
    pub id: Uuid,
    #[polymorphic(Post, Account, no_from)]
    pub subject: CommentSubject,
    pub body: String,
}

/// The accounts table ordered by `created_at` for `first` / `last` (Rails `implicit_order_column`).
#[model(table_name = "accounts", implicit_order_column = [created_at])]
pub struct DatedAccount {
    #[primary_key]
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
