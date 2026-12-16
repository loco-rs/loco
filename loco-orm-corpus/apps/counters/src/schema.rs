//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCounters;

impl Change for CreateCounters {
    fn change(&self, s: &mut Schema) {
        s.create_table("topics", |t| {
            t.id();
            t.string("title").limit(30);
            t.integer("replies_count").default(0);
            t.integer("notes_total").default(0);
            t.integer("comments_count").default(0);
            t.timestamps();
        });
        s.create_table("photos", |t| {
            t.id();
            t.string("name").limit(30);
            t.integer("comments_count").default(0);
        });
        s.create_table("replies", |t| {
            t.id();
            t.big_integer("topic_id");
            t.string("body").limit(30);
            t.index("topic_id");
            t.foreign_key("topic_id", "topics", "id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.big_integer("topic_id");
            t.string("body").limit(30);
            t.index("topic_id");
            t.foreign_key("topic_id", "topics", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.string("commentable_type").limit(20);
            t.big_integer("commentable_id");
            t.string("body").limit(30);
            t.index(&["commentable_type", "commentable_id"][..]);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_counters", CreateCounters),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(replies: Reply, counter_cache = replies_count, dependent = delete)]
#[has_many(notes: Note, counter_cache = notes_total)]
#[has_many(comments: Comment, as = commentable, counter_cache = comments_count)]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
    pub replies_count: i32,
    pub notes_total: i32,
    pub comments_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(comments: Comment, as = commentable, counter_cache = comments_count)]
pub struct Photo {
    pub id: Id<Photo>,
    pub name: String,
    pub comments_count: i32,
}

#[model]
#[belongs_to(topic: Topic, counter_cache = replies_count)]
pub struct Reply {
    pub id: Id<Reply>,
    pub topic_id: Id<Topic>,
    pub body: String,
}

/// `belongs_to :topic, counter_cache: :notes_total, touch: true`.
#[model]
#[belongs_to(topic: Topic, counter_cache = notes_total, touch)]
pub struct Note {
    pub id: Id<Note>,
    pub topic_id: Id<Topic>,
    pub body: String,
}

/// `belongs_to :commentable, polymorphic: true, counter_cache: true`.
#[model]
pub struct Comment {
    pub id: Id<Comment>,
    #[polymorphic(Topic, Photo, counter_cache = comments_count)]
    pub commentable: CommentCommentable,
    pub body: String,
}
