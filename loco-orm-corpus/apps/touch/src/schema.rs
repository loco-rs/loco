//! Touch (XF, D1874): authors, editors, posts (touch parents), comments, stamps (no record timestamps).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTouch;

impl Change for CreateTouch {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("editors", |t| {
            t.id();
            t.string("name").limit(20);
            t.timestamp("edited_at").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.big_integer("editor_id");
            t.string("title").limit(20);
            t.timestamp("seen_at").null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("author_id", "authors", "id");
            t.foreign_key("editor_id", "editors", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id");
            t.string("body").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("post_id", "posts", "id");
        });
        s.create_table("stamps", |t| {
            t.id();
            t.string("label").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000012, "create_touch", CreateTouch),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Editor {
    pub id: Id<Editor>,
    pub name: String,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(author: Author, touch)]
#[belongs_to(editor: Editor, touch = edited_at)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub editor_id: Id<Editor>,
    pub title: String,
    pub seen_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(post: Post, touch)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(record_timestamps = false)]
pub struct Stamp {
    pub id: Id<Stamp>,
    pub label: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "editors", cache_versioning, cache_timestamp_format = number)]
pub struct VEditor {
    pub id: Id<VEditor>,
    pub name: String,
    pub edited_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
