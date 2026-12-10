//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateExplain;

impl Change for CreateExplain {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(20);
            t.integer("likes").default(0);
            t.index("author_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_explain", CreateExplain),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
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
    pub likes: i32,
}
