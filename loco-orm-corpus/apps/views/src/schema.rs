//! Migrations and models for the views app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

const PUBLISHED_V1: &str =
    "SELECT id, author_id, title, price_cents FROM books WHERE published = TRUE";
const PUBLISHED_V2: &str = "SELECT id, author_id, title, price_cents FROM books WHERE published = TRUE AND price_cents > 0";
const AUTHOR_STATS: &str = "SELECT a.id AS author_id, a.name AS author_name, COUNT(DISTINCT b.id) AS books, COALESCE(SUM(s.qty), 0) AS copies \
FROM authors a LEFT JOIN books b ON b.author_id = a.id LEFT JOIN sales s ON s.book_id = b.id GROUP BY a.id, a.name";
const BOOK_SALES: &str =
    "SELECT b.id AS book_id, b.title AS title, COALESCE(SUM(s.qty), 0) AS copies \
FROM books b LEFT JOIN sales s ON s.book_id = b.id GROUP BY b.id, b.title";

pub struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(64);
        });
        s.create_table("books", |t| {
            t.id();
            t.references("author_id", "authors");
            t.string("title").limit(64);
            t.integer("price_cents").default(0);
            t.boolean("published").default(false);
        });
        s.create_table("sales", |t| {
            t.id();
            t.references("book_id", "books");
            t.integer("qty");
            t.date("sold_on");
        });
    }
}

pub struct CreateViews;
impl Change for CreateViews {
    fn change(&self, s: &mut Schema) {
        s.create_view("published_books", PUBLISHED_V1);
        s.create_view("author_stats", AUTHOR_STATS);
        s.create_view("book_sales", BOOK_SALES);
    }
}

/// The later change: a view is redefined (drop with its old SQL, create the new one).
pub struct RedefinePublished;
impl Change for RedefinePublished {
    fn change(&self, s: &mut Schema) {
        s.drop_view("published_books", PUBLISHED_V1);
        s.create_view("published_books", PUBLISHED_V2);
    }
}

const BOOK_REVENUE: &str =
    "SELECT b.id AS book_id, COALESCE(SUM(s.qty * b.price_cents), 0)::bigint AS revenue \
FROM books b LEFT JOIN sales s ON s.book_id = b.id GROUP BY b.id";

/// A materialized view: PostgreSQL only (the call is left out on SQLite).
pub struct CreateRevenue;
impl Change for CreateRevenue {
    fn change(&self, s: &mut Schema) {
        s.create_materialized_view("book_revenue", BOOK_REVENUE);
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new()
        .add(20260101000001, "create_tables", CreateTables)
        .add(20260101000002, "create_views", CreateViews)
        .add(20260101000003, "redefine_published", RedefinePublished)
        .add(20260101000004, "create_revenue", CreateRevenue);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[model(table_name = "authors")]
#[has_many(books: Book)]
#[has_many(published_books: PublishedBook, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "books")]
#[belongs_to(author: Author)]
#[has_many(sales: Sale)]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    #[column(default)]
    pub price_cents: i32,
    #[column(default)]
    pub published: bool,
}

#[model(table_name = "sales")]
#[belongs_to(book: Book)]
pub struct Sale {
    pub id: Id<Sale>,
    pub qty: i32,
    pub sold_on: Date,
}

/// A view: reads like a table, cannot be written (no `new`, `change`, `delete`...).
#[model(view, table_name = "published_books")]
#[belongs_to(author: Author)]
pub struct PublishedBook {
    #[primary_key]
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub price_cents: i32,
}

#[model(view, table_name = "author_stats")]
pub struct AuthorStat {
    #[primary_key]
    pub author_id: Id<Author>,
    pub author_name: String,
    pub books: i64,
    pub copies: i64,
}

#[model(view, table_name = "book_sales")]
#[belongs_to(book: Book)]
pub struct BookSale {
    #[primary_key]
    pub book_id: Id<Book>,
    pub title: String,
    pub copies: i64,
}

/// Read through a materialized view (PostgreSQL): the rows of the last refresh.
#[model(view, table_name = "book_revenue")]
pub struct BookRevenue {
    #[primary_key]
    pub book_id: Id<Book>,
    pub revenue: i64,
}
