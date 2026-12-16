//! Polymorphicx3 (XJ, D2907): a has_many through a polymorphic has_many, custom columns and a stored name.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePolymorphicx3;

impl Change for CreatePolymorphicx3 {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("name").limit(10);
        });
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(10);
        });
        s.create_table("pages", |t| {
            t.id();
            t.string("title").limit(10);
        });
        s.create_table("comments", |t| {
            t.id();
            t.string("holder_kind").limit(10);
            t.big_integer("holder_ref");
            t.big_integer("user_id");
            t.string("body").limit(10).null();
            t.foreign_key("user_id", "users", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000006, "create_polymorphicx3", CreatePolymorphicx3),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(comments: Comment, as = holder, foreign_type = holder_kind, foreign_key = holder_ref)]
#[has_many(commenters: User, through = comments, source = user)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model]
#[has_many(comments: Comment, as = holder, foreign_type = holder_kind, foreign_key = holder_ref)]
pub struct Page {
    pub id: Id<Page>,
    pub title: String,
}

#[model]
#[has_many(comments: Comment)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model]
#[belongs_to(user: User)]
pub struct Comment {
    pub id: Id<Comment>,
    #[polymorphic(Post, Page = "Doc", foreign_type = holder_kind, foreign_key = holder_ref)]
    pub holder: Holder,
    pub user_id: Id<User>,
    pub body: Option<String>,
}
