//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePolymorphic;

impl Change for CreatePolymorphic {
    fn change(&self, s: &mut Schema) {
        for table in ["articles", "videos", "photos"] {
            s.create_table(table, |t| {
                t.id();
                t.string("title").limit(32);
            });
        }
        for table in ["messages", "notices"] {
            s.create_table(table, |t| {
                t.id();
                t.string("body").limit(64);
            });
        }
        s.create_table("comments", |t| {
            t.id();
            t.string("body").limit(32);
            t.big_integer("subject_id");
            t.string("subject_type").limit(16);
        });
        s.create_table("badges", |t| {
            t.id();
            t.string("label").limit(16);
            t.big_integer("holder_id");
            t.string("holder_kind").limit(16);
        });
        s.create_table("entries", |t| {
            t.id();
            t.big_integer("entryable_id");
            t.string("entryable_type").limit(16);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_polymorphic", CreatePolymorphic),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(comments: Comment, as = subject, dependent = delete)]
#[has_one(badge: Badge, as = holder, foreign_type = holder_kind, dependent = delete)]
pub struct Article {
    pub id: Id<Article>,
    pub title: String,
}

#[model]
#[has_many(comments: Comment, as = subject, dependent = delete)]
#[has_one(badge: Badge, as = holder, foreign_type = holder_kind, dependent = delete)]
pub struct Video {
    pub id: Id<Video>,
    pub title: String,
}

#[model]
#[has_many(comments: Comment, as = subject, dependent = delete)]
pub struct Photo {
    pub id: Id<Photo>,
    pub title: String,
}

#[model]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    #[polymorphic(Article, Video, Photo = "Pic")]
    pub subject: Subject,
}

#[model]
pub struct Badge {
    pub id: Id<Badge>,
    pub label: String,
    #[polymorphic(Article, Video, foreign_type = holder_kind)]
    pub holder: Holder,
}

#[model]
pub struct Message {
    pub id: Id<Message>,
    pub body: String,
}

#[model]
pub struct Notice {
    pub id: Id<Notice>,
    pub body: String,
}

#[model]
#[delegated_type(entryable(Message, Notice))]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message, Notice)]
    pub entryable: Entryable,
}
