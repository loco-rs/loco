//! `Model::count_for_keyed` and `RelationOps::count_for_keyed` (D1347): the per-parent count keyed by
//! the parent's key (a tuple for a composite key), beside the aligned `count_for` of D1341.
//! SQLite always, Postgres when `ORM_PG_URL` is set. Guide §357.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ky_authors")]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "ky_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "ky_reviews")]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
}

#[model(table_name = "ky_carts", primary_key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, cart_id))]
pub struct Cart {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table_name = "ky_items")]
#[belongs_to(cart: Cart, foreign_key = (shop_id, cart_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: i64,
    pub cart_id: i64,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(db)
        .await?;
    let _cy = Author::new()
        .set(Author::name, "Cy")
        .create()
        .on(db)
        .await?;
    let one = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "One")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "Two")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, bob.id)
        .set(Book::title, "Three")
        .create()
        .on(db)
        .await?;
    for _ in 0..3 {
        Review::new()
            .set(Review::book_id, one.id)
            .create()
            .on(db)
            .await?;
    }

    let authors = Author::query().order(Author::id).all().on(db).await?;
    let seen = capture(db);
    let counts = Author::count_for_keyed(Author::books, &authors)
        .on(db)
        .await?;
    assert_eq!(counts.len(), 3);
    assert_eq!(counts[&ann.id], 2);
    assert_eq!(counts[&bob.id], 1);
    assert_eq!(counts[&authors[2].id], 0);
    let sql = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert!(
        sql[0].contains("COUNT(*)") && sql[0].contains(" IN ("),
        "{sql:?}"
    );

    // Repeated parents collapse to one entry; the relation form is the same call.
    let shuffled = vec![authors[0].clone(), authors[0].clone(), authors[1].clone()];
    let counts = Author::books.count_for_keyed(&shuffled).on(db).await?;
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[&ann.id], 2);
    // It agrees with the aligned form.
    let aligned = Author::count_for(Author::books, &authors).on(db).await?;
    let keyed = Author::count_for_keyed(Author::books, &authors)
        .on(db)
        .await?;
    for (author, n) in authors.iter().zip(aligned) {
        assert_eq!(keyed[&author.id], n);
    }
    // `through`, and a filtered relation.
    assert_eq!(
        Author::count_for_keyed(Author::reviews, &authors)
            .on(db)
            .await?[&ann.id],
        3
    );
    assert_eq!(
        Author::count_for_keyed(Author::books.filter(Book::title.eq("One")), &authors)
            .on(db)
            .await?[&ann.id],
        1
    );
    // No parents: no statement, an empty map.
    seen.lock().unwrap().clear();
    assert!(Author::count_for_keyed(Author::books, &[])
        .on(db)
        .await?
        .is_empty());
    assert!(seen.lock().unwrap().is_empty());

    // Composite-key parents: the key is a tuple.
    Cart::new()
        .set(Cart::shop_id, 1)
        .set(Cart::id, 1)
        .create()
        .on(db)
        .await?;
    Cart::new()
        .set(Cart::shop_id, 1)
        .set(Cart::id, 2)
        .create()
        .on(db)
        .await?;
    Cart::new()
        .set(Cart::shop_id, 2)
        .set(Cart::id, 1)
        .create()
        .on(db)
        .await?;
    for (shop, cart) in [(1, 1), (1, 1), (2, 1)] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::cart_id, cart)
            .create()
            .on(db)
            .await?;
    }
    let carts = Cart::query().all().on(db).await?;
    let counts = Cart::count_for_keyed(Cart::items, &carts).on(db).await?;
    assert_eq!(counts.len(), 3);
    assert_eq!(counts[&CompositeKey((1, 1))], 2);
    assert_eq!(counts[&CompositeKey((1, 2))], 0);
    assert_eq!(counts[&CompositeKey((2, 1))], 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE ky_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE ky_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE ky_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
            "CREATE TABLE ky_carts (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE ky_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, cart_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_count_keyed: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS ky_items",
            "DROP TABLE IF EXISTS ky_carts",
            "DROP TABLE IF EXISTS ky_reviews",
            "DROP TABLE IF EXISTS ky_books",
            "DROP TABLE IF EXISTS ky_authors",
            "CREATE TABLE ky_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE ky_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE ky_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
            "CREATE TABLE ky_carts (shop_id bigint NOT NULL, id bigint NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE ky_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL, cart_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in [
        "ky_items",
        "ky_carts",
        "ky_reviews",
        "ky_books",
        "ky_authors",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
