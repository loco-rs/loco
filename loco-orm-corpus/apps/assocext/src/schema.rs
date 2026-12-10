//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAssocext;

impl Change for CreateAssocext {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(16);
            t.integer("threshold").default(0);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(16);
            t.string("status").limit(16).default("draft");
            t.integer("views").default(0);
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_assocext", CreateAssocext),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(big_posts: Post, foreign_key = author_id,
    scope_with = |q, author| q.filter(raw::condition("views > ?").bind(author.threshold)))]
#[has_many(published_posts: Post, foreign_key = author_id,
    scope = |q| q.filter(Post::status.eq("published")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    #[column(default)]
    pub threshold: i32,
}

#[model]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    #[column(default)]
    pub status: String,
    #[column(default)]
    pub views: i32,
}
