//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCountercachex;

impl Change for CreateCountercachex {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(16);
            t.integer("taggings_count").default(0);
            t.integer("tags_total").default(0);
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(16);
            t.integer("uses").default(0);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("tag_id");
            t.foreign_key("post_id", "posts", "id");
            t.foreign_key("tag_id", "tags", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_countercachex", CreateCountercachex),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(taggings: Tagging, foreign_key = post_id, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    #[column(default)]
    pub taggings_count: i32,
    #[column(default)]
    pub tags_total: i32,
}

#[model]
#[has_many(taggings: Tagging, foreign_key = tag_id, counter_cache = uses)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
    #[column(default)]
    pub uses: i32,
}

#[model]
#[belongs_to(post: Post, counter_cache = taggings_count)]
#[belongs_to(tag: Tag, counter_cache = uses)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}
