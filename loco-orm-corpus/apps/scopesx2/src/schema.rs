//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateScopesx2;

impl Change for CreateScopesx2 {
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
            t.integer("position");
            t.integer("price");
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_scopesx2", CreateScopesx2),
    )
    .up()
    .await
    .expect("migrate");
}

/// `default_scope { order(:position) }`.
fn by_position(q: Query<Post>) -> Query<Post> {
    q.order_by(Post::position)
}

#[model]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(default_scope = by_position)]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
    pub position: i32,
    pub price: i32,
}

/// `scope :published`, `scope :cheap, ->(max = 10) {..}`, `scope :recent, ->(n = 2) {..}` and
/// `scope :by_status, ->(s) { where(status: s) if s }` (nil is `all`).
pub trait PostScopes: Sized {
    fn published(self) -> Self;
    fn cheap(self, max: Option<i32>) -> Self;
    fn recent(self, n: Option<u64>) -> Self;
    fn by_status(self, status: Option<&str>) -> Self;
}

impl<L> PostScopes for Query<Post, Post, L> {
    fn published(self) -> Self {
        self.filter(Post::status.eq("published"))
    }
    fn cheap(self, max: Option<i32>) -> Self {
        self.filter(Post::price.le(max.unwrap_or(10)))
    }
    fn recent(self, n: Option<u64>) -> Self {
        self.reorder(Post::id.desc()).limit(n.unwrap_or(2))
    }
    fn by_status(self, status: Option<&str>) -> Self {
        match status {
            Some(s) => self.filter(Post::status.eq(s)),
            None => self,
        }
    }
}
