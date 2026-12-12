//! Joinsx (D1923): countries, authors, posts, comments. A comment has a post and a commenter (an author),
//! so one query can reach `authors` twice.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateJoinsx;

impl Change for CreateJoinsx {
    fn change(&self, s: &mut Schema) {
        s.create_table("countries", |t| {
            t.id();
            t.string("name").limit(10);
        });
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(10);
            t.big_integer("country_id").null();
            t.foreign_key("country_id", "countries", "id");
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(10);
            t.string("status").limit(10);
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.big_integer("post_id");
            t.big_integer("commenter_id");
            t.string("body").limit(10);
            t.boolean("spam");
            t.foreign_key("post_id", "posts", "id");
            t.foreign_key("commenter_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_joinsx", CreateJoinsx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(authors: Author)]
pub struct Country {
    pub id: Id<Country>,
    pub name: String,
}

#[model]
#[has_many(posts: Post)]
#[belongs_to(country: Country)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub country_id: Option<Id<Country>>,
}

#[model]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_many(visible_comments: Comment, scope = Comment::only_visible)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub status: String,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(commenter: Author, foreign_key = commenter_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub commenter_id: Id<Author>,
    pub body: String,
    pub spam: bool,
}

impl Comment {
    /// `has_many :visible_comments, -> { where(spam: false) }`.
    pub fn only_visible(q: Query<Comment>) -> Query<Comment> {
        q.filter(Comment::spam.eq(false))
    }

    /// `scope :spammy, -> { where(spam: true) }`.
    pub fn spammy() -> Query<Comment> {
        Comment::filter(Comment::spam.eq(true))
    }
}
