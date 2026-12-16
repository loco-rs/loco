//! Whereassoc (D1891): migrations and models for where.associated / where.missing and association conditions.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateWhereassoc;

impl Change for CreateWhereassoc {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.string("country").limit(2);
        });
        s.create_table("publishers", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("author_id");
            t.big_integer("publisher_id").null();
            t.string("title").limit(30);
            t.integer("year");
            t.string("status").limit(14);
            t.index(&["author_id"][..]);
            t.index(&["publisher_id"][..]);
            t.foreign_key("author_id", "authors", "id");
            t.foreign_key("publisher_id", "publishers", "id");
        });
        s.create_table("reviews", |t| {
            t.id();
            t.big_integer("book_id");
            t.integer("stars");
            t.index(&["book_id"][..]);
            t.foreign_key("book_id", "books", "id");
        });
        s.create_table("profiles", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("bio").limit(30);
            t.unique(&["author_id"][..]);
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("comments", |t| {
            t.id();
            t.morph("commentable");
            t.string("body").limit(30);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000004, "create_whereassoc", CreateWhereassoc),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
#[has_one(profile: Profile, foreign_key = author_id)]
#[has_many(comments: Comment, as = commentable)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub country: String,
}

#[model]
#[has_many(books: Book)]
pub struct Publisher {
    pub id: Id<Publisher>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
#[belongs_to(publisher: Publisher)]
#[has_many(reviews: Review)]
#[has_many(comments: Comment, as = commentable)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub publisher_id: Option<Id<Publisher>>,
    pub title: String,
    pub year: i32,
    pub status: String,
}

#[model]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
    pub stars: i32,
}

#[model]
#[belongs_to(author: Author)]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Id<Author>,
    pub bio: String,
}

#[model]
pub struct Comment {
    pub id: Id<Comment>,
    #[polymorphic(Book, Author)]
    pub commentable: Commentable,
    pub body: String,
}
