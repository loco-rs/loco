//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateEagerx;

impl Change for CreateEagerx {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(16);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(16);
            t.string("status").limit(16);
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_eagerx", CreateEagerx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(published_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::status.eq("published")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
}
