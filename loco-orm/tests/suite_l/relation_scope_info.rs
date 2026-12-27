//! `RelationInfo::scoped` tells whether the association was declared with a scope (Rails
//! `reflection.scope`), whatever the scope does.

use loco_orm::prelude::*;
use loco_orm::RelationInfo;

#[model(table_name = "ri_shelves")]
#[has_many(books: Book, foreign_key = shelf_id)]
#[has_many(with_pages: Book, foreign_key = shelf_id, scope = |q| q.includes(Book::pages))]
#[has_many(loose: Page, foreign_key = shelf_id, scope = |q| q.includes(Page::book))]
#[has_many(sorted: Book, foreign_key = shelf_id, scope = |q| q.order(Book::id.desc()))]
#[has_many(pages: Page, through = sorted, source = pages)]
#[has_many(own: Book, foreign_key = shelf_id, scope_with = |q, shelf| q.filter(Book::id.gt(Id::<Book>::new(*shelf.id.get()))))]
pub struct Shelf {
    pub id: Id<Shelf>,
}

#[model(table_name = "ri_books", default_scope = |q| q.filter(Book::id.gt(Id::<Book>::new(0))))]
#[has_many(pages: Page, foreign_key = book_id)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Option<Id<Shelf>>,
}

#[model(table_name = "ri_pages")]
#[belongs_to(book: Book, foreign_key = book_id)]
pub struct Page {
    pub id: Id<Page>,
    pub book_id: Option<Id<Book>>,
    pub shelf_id: Option<Id<Shelf>>,
}

#[test]
fn a_scope_is_told_of_whatever_it_does() {
    assert!(RelationInfo::describe(Shelf::loose).scoped);
    assert!(RelationInfo::describe(Shelf::with_pages).scoped);
    assert!(RelationInfo::describe(Shelf::sorted).scoped);
    assert!(RelationInfo::describe(Shelf::own).scoped);
}

#[test]
fn a_scope_declared_elsewhere_is_not_the_associations() {
    // The target's default scope, and the scope of the association a `through` goes by.
    assert!(!RelationInfo::describe(Shelf::books).scoped);
    assert!(!RelationInfo::describe(Shelf::pages).scoped);
}
