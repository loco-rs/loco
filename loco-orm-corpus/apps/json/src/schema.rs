//! Migrations and models for the `json` corpus app (serializable_hash / as_json / to_json, JSON
//! columns). Loco owns the schema; the PostgreSQL-only `post_docs` table holds a jsonb document.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateJson;

impl Change for CreateJson {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(64);
            t.string("email").limit(128).null();
            t.text("bio").null();
            t.boolean("active").default(true);
            t.integer("karma").default(0);
            t.timestamp("created_at");
            t.unique("name");
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id").null();
            t.string("title").limit(128);
            t.text("body").null();
            t.decimal("price", 8, 2).null();
            t.boolean("published").default(false);
            t.json("meta");
            t.timestamp("created_at");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("author_id").null();
            t.text("body");
            t.integer("score").null();
            t.foreign_key("post_id", "posts", "id");
            t.foreign_key("author_id", "authors", "id");
        });
        s.on(Dialect::Postgres, |s| {
            s.execute(
                "CREATE TABLE post_docs (post_id bigint PRIMARY KEY REFERENCES posts(id), \
                 doc jsonb NOT NULL)",
            );
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_json", CreateJson),
    )
    .up()
    .await
    .expect("migrate");
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[has_many(posts: Post)]
#[has_many(comments: Comment)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub email: Option<String>,
    pub bio: Option<String>,
    pub active: bool,
    pub karma: i32,
    #[serde(serialize_with = "loco_orm::serializable::timestamp")]
    pub created_at: Timestamp,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: Option<String>,
    #[serde(serialize_with = "loco_orm::serializable::decimal_opt")]
    pub price: Option<Decimal>,
    pub published: bool,
    pub meta: Json<serde_json::Value>,
    #[serde(serialize_with = "loco_orm::serializable::timestamp")]
    pub created_at: Timestamp,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model]
#[belongs_to(post: Post)]
#[belongs_to(author: Author)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub body: String,
    pub score: Option<i32>,
}

/// PostgreSQL only: one jsonb document per post.
#[derive(serde::Serialize)]
#[model(table_name = "post_docs")]
pub struct PostDoc {
    #[primary_key]
    pub post_id: Id<Post>,
    pub doc: Json<serde_json::Value>,
}
