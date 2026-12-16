use loco_orm::prelude::*;

#[model(table_name = "xf_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "xf_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

// Rails `includes(:author).select(:title)` preloads the author, or raises `MissingAttributeError` when
// the foreign key is not selected. A `Partial` holds no associations, so the combination does not
// compile: select a typed tuple, or preload from whole records (D1947).
#[allow(dead_code)]
fn case() {
    let _ = Book::query().includes(Book::author).select_partial((Book::title, Book::author_id));
}

fn main() {}
// probe-expects: E0599
