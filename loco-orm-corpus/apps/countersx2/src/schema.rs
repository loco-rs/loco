//! Countersx2 (XJ, D2902): a nullable counter, touch columns, a counter on a join model, resets through.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCountersx2;

impl Change for CreateCountersx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("posts_count").default(0);
            t.timestamp("bumped_at").null();
            t.timestamps();
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id").null();
            t.string("title").limit(20);
            t.integer("likes_count").null();
            t.integer("comments_count").default(0);
            t.integer("post_tags_count").default(0);
            t.timestamp("bumped_at").null();
            t.timestamps();
            t.index("author_id");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id").null();
            t.string("body").limit(20);
            t.index("post_id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("label").limit(20);
        });
        s.create_table("post_tags", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("tag_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000002, "create_countersx2", CreateCountersx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post, counter_cache = posts_count)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    #[column(default)]
    pub posts_count: i32,
    pub bumped_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `belongs_to :author, optional: true, counter_cache: true, touch: :bumped_at`.
#[model]
#[belongs_to(author: Author, counter_cache = posts_count, touch = bumped_at)]
#[has_many(comments: Comment, counter_cache = comments_count)]
#[has_many(post_tags: PostTag, counter_cache = post_tags_count)]
#[has_many(tags: Tag, through = post_tags, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub likes_count: Option<i32>,
    #[column(default)]
    pub comments_count: i32,
    #[column(default)]
    pub post_tags_count: i32,
    pub bumped_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(post: Post, counter_cache = comments_count)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    pub body: String,
}

#[model]
#[has_many(post_tags: PostTag)]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: String,
}

#[model]
#[belongs_to(post: Post, counter_cache = post_tags_count)]
#[belongs_to(tag: Tag)]
pub struct PostTag {
    pub id: Id<PostTag>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}
