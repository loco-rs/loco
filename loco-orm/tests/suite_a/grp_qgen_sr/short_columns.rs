//! `use book::*` brings a model's columns into scope under their bare names.

#![allow(clippy::unwrap_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "sc_books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub out_of_print: bool,
}

#[tokio::test]
async fn bare_column_names_filter_and_order() {
    use book::*;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE sc_books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, out_of_print INTEGER NOT NULL)")
        .run().on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO sc_books (title, out_of_print) VALUES ('b', 0), ('a', 1), ('c', 0)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let books = Book::filter(out_of_print.eq(false))
        .order(title.desc())
        .all()
        .on(&db)
        .await
        .unwrap();
    let titles: Vec<&str> = books.iter().map(|b| b.title.as_str()).collect();
    assert_eq!(titles, ["c", "b"]);
    assert_eq!(
        Book::filter(Book::out_of_print.eq(true))
            .count()
            .on(&db)
            .await
            .unwrap(),
        1
    );
}
