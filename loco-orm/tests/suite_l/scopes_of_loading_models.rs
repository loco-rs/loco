//! A `#[scope]` over `Query<Self>` on a model whose queries load relations or are strict by default.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "slm_books", strict_loading_by_default)]
#[has_many(pages: Page)]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
}

#[scopes]
impl Book {
    #[scope]
    pub fn red(q: Query<Self>) -> Query<Self> {
        q.filter(Book::title.eq("red"))
    }

    #[scope]
    pub fn after(q: Query<Book>, id: i64) -> Query<Book> {
        q.filter(Book::id.gt(Id::from(id)))
    }
}

#[model(table_name = "slm_pages", default_load = [book])]
#[belongs_to(book: Book)]
pub struct Page {
    pub id: Id<Page>,
    pub n: i32,
}

#[scopes]
impl Page {
    #[scope]
    pub fn late(q: Query<Self>) -> Query<Self> {
        q.filter(Page::n.gt(1))
    }
}

#[model(table_name = "slm_pages", default_eager_load = [book])]
#[belongs_to(book: Book)]
pub struct Leaf {
    pub id: Id<Leaf>,
    pub n: i32,
}

#[scopes]
impl Leaf {
    #[scope]
    pub fn late(q: Query<Self>) -> Query<Self> {
        q.filter(Leaf::n.gt(1))
    }
}

#[tokio::test]
async fn a_scope_keeps_what_the_model_loads() {
    let mut all = vec![sqlite().await];
    all.extend(pg("scopes_of_loading_models").await);
    for db in &all {
        for sql in [
            "CREATE TABLE slm_books (id bigint PRIMARY KEY, title text NOT NULL)",
            "CREATE TABLE slm_pages (id bigint PRIMARY KEY, n integer NOT NULL, book_id bigint NOT NULL)",
            "INSERT INTO slm_books VALUES (1, 'red'), (2, 'red'), (3, 'blue')",
            "INSERT INTO slm_pages VALUES (1, 1, 2), (2, 2, 2), (3, 3, 3)",
        ] {
            raw::execute(sql).run().on(db).await.unwrap();
        }
        let books = Book::red().after(1).all().on(db).await.unwrap();
        assert_eq!(books.len(), 1);
        let lazy = books[0].related(Book::pages).all().on(db).await;
        assert!(matches!(lazy, Err(Error::StrictLoading { .. })), "{lazy:?}");
        let books = Book::query().after(1).red().includes(Book::pages);
        let books = books.all().on(db).await.unwrap();
        assert_eq!(books[0].pages().len(), 2);

        let pages = Page::late().order(Page::id).late().all().on(db).await;
        let pages = pages.unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].book().title, "red");
        let book = Book::find(2).on(db).await.unwrap().strict_loading_off();
        let pages = book.related(Book::pages).late().all().on(db).await;
        assert_eq!(pages.unwrap()[0].book().title, "red");

        let leaves = Leaf::late().order(Leaf::id).all().on(db).await.unwrap();
        assert_eq!(leaves[1].book().title, "blue");
    }
}
