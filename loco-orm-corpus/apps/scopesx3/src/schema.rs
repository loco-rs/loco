//! Migrations and models: a default scope with a block, scopes on a has_many through, merge of scopes.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(20);
            t.string("status").limit(10);
            t.integer("views");
            t.boolean("archived");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id");
            t.string("body").limit(20);
            t.boolean("approved");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_scopesx3", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(approved_comments: Comment, through = posts, source = comments,
    scope = |q: Query<Comment>| q.filter(Comment::approved.eq(true)))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// `default_scope { where(archived: false) }` and `default_scope { order(:id) }` (both apply, in this order).
fn not_archived(q: Query<Post>) -> Query<Post> {
    q.filter(Post::archived.eq(false))
}

fn by_id(q: Query<Post>) -> Query<Post> {
    q.order_by(Post::id)
}

#[model(default_scope = not_archived, default_scope = by_id)]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
    pub views: i32,
    pub archived: bool,
}

#[model]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub approved: bool,
}
