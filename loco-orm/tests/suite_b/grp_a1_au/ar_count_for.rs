//! `Model::count_for(rel, &parents, db)` and `RelationOps::count_for` (D1341): the per-parent count
//! of parents already in hand, one grouped statement, aligned to the parents. Composite-key
//! parents included. SQLite always, Postgres when `ORM_PG_URL` is set. Guide §357.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cf_authors")]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "cf_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "cf_reviews")]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
}

#[model(table_name = "cf_carts", primary_key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, cart_id))]
pub struct Cart {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table_name = "cf_items")]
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

    // Parents read without `with_count`; one statement counts them all, aligned.
    let authors = Author::query().order(Author::id).all().on(db).await?;
    let seen = capture(db);
    let counts = Author::count_for(Author::books, &authors).on(db).await?;
    assert_eq!(counts, [2, 1, 0]);
    let sql = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert!(
        sql[0].contains("COUNT(*)") && sql[0].contains("cf_books"),
        "{sql:?}"
    );
    assert!(sql[0].contains(" IN ("), "{sql:?}");

    // The order and the repeats of the parents are kept: the vector is aligned to the slice.
    let shuffled = vec![
        authors[2].clone(),
        authors[0].clone(),
        authors[2].clone(),
        authors[1].clone(),
    ];
    assert_eq!(
        Author::count_for(Author::books, &shuffled).on(db).await?,
        [0, 2, 0, 1]
    );
    // `through` counts the far table; the relation form is the same call.
    assert_eq!(
        Author::count_for(Author::reviews, &authors).on(db).await?,
        [3, 0, 0]
    );
    assert_eq!(Author::reviews.count_for(&authors).on(db).await?, [3, 0, 0]);
    // No parents: no statement.
    seen.lock().unwrap().clear();
    assert!(Author::count_for(Author::books, &[])
        .on(db)
        .await?
        .is_empty());
    assert!(seen.lock().unwrap().is_empty());
    // It agrees with `with_count`.
    let with = Author::query()
        .with_count(Author::books)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let from_with: Vec<i64> = with.iter().map(LoadedAuthor::books_count).collect();
    assert_eq!(
        from_with,
        Author::count_for(Author::books, &authors).on(db).await?
    );

    // Composite-key parents.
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
    let carts = Cart::query()
        .order(Cart::shop_id)
        .order(Cart::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(carts.len(), 3);
    // (1,1) has two items, (1,2) none, (2,1) one: the shop is part of the key.
    assert_eq!(
        Cart::count_for(Cart::items, &carts).on(db).await?,
        [2, 0, 1]
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE cf_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE cf_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE cf_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
            "CREATE TABLE cf_carts (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE cf_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, cart_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_count_for: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS cf_items",
            "DROP TABLE IF EXISTS cf_carts",
            "DROP TABLE IF EXISTS cf_reviews",
            "DROP TABLE IF EXISTS cf_books",
            "DROP TABLE IF EXISTS cf_authors",
            "CREATE TABLE cf_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE cf_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE cf_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
            "CREATE TABLE cf_carts (shop_id bigint NOT NULL, id bigint NOT NULL, PRIMARY KEY (shop_id, id))",
            "CREATE TABLE cf_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL, cart_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in [
        "cf_items",
        "cf_carts",
        "cf_reviews",
        "cf_books",
        "cf_authors",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
