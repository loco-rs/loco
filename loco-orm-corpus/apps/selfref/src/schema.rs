//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSelfref;

impl Change for CreateSelfref {
    fn change(&self, s: &mut Schema) {
        s.create_table("categories", |t| {
            t.id();
            t.string("name").limit(16);
            t.big_integer("parent_id").null();
            t.integer("children_count").default(0);
            t.foreign_key("parent_id", "categories", "id");
        });
        s.create_table("users", |t| {
            t.id();
            t.string("name").limit(16);
        });
        s.create_table("follows", |t| {
            t.id();
            t.big_integer("follower_id");
            t.big_integer("followed_id");
            t.foreign_key("follower_id", "users", "id");
            t.foreign_key("followed_id", "users", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_selfref", CreateSelfref),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[belongs_to(parent: Category, foreign_key = parent_id, counter_cache = children_count, optional)]
#[has_many(children: Category, foreign_key = parent_id, dependent = delete)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
    pub parent_id: Option<Id<Category>>,
    #[column(default)]
    pub children_count: i32,
}

#[model]
#[has_many(following_rels: Follow, foreign_key = follower_id)]
#[has_many(follower_rels: Follow, foreign_key = followed_id)]
#[has_many(following: User, through = following_rels, source = followed)]
#[has_many(followers: User, through = follower_rels, source = follower)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model]
#[belongs_to(follower: User, foreign_key = follower_id)]
#[belongs_to(followed: User, foreign_key = followed_id)]
pub struct Follow {
    pub id: Id<Follow>,
    pub follower_id: Id<User>,
    pub followed_id: Id<User>,
}
