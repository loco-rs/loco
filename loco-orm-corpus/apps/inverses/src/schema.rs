//! Migrations and models for the inverses app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("books", |t| {
            t.id();
            t.references("author_id", "authors");
            t.string("title").limit(32);
            t.integer("year");
        });
        s.create_table("profiles", |t| {
            t.id();
            t.references("author_id", "authors").index(false);
            t.string("bio").limit(32);
            t.unique("author_id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.string("subject_type").limit(16);
            t.big_integer("subject_id");
            t.string("body").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_tables", CreateTables);
    Migrator::new(db, all).up().await.expect("migrate");
}

fn recent(q: Query<Book>) -> Query<Book> {
    q.filter(Book::year.ge(2000))
}

#[model]
#[has_many(books: Book, inverse_of = author)]
#[has_many(plain_books: Book, foreign_key = author_id)]
#[has_many(recent_books: Book, foreign_key = author_id, scope = recent)]
#[has_many(scoped_inverse_books: Book, foreign_key = author_id, scope = recent, inverse_of = author)]
#[has_one(profile: Profile, inverse_of = author)]
#[has_many(notes: Note, as = subject)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author, inverse_of = books)]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub year: i32,
}

#[model]
#[belongs_to(author: Author, inverse_of = profile)]
pub struct Profile {
    pub id: Id<Profile>,
    pub bio: String,
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Author, Book)]
    pub subject: NoteSubject,
    pub body: String,
}
