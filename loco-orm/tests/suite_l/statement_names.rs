//! The names of statements (`payload[:name]`), as a Rails 8.1 log writes them, and the
//! `uniqueness` query a write of the value a record already holds does not send.

use super::common::{pg, sqlite};
use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};
use std::sync::{Arc, Mutex};

#[model(table_name = "sn_books")]
pub struct Book {
    pub id: Id<Book>,
    #[validate(uniqueness)]
    pub name: String,
    pub n: Option<i32>,
}

#[tokio::test]
async fn statements_are_named_as_in_rails() {
    let mut all = vec![sqlite().await];
    all.extend(pg("statement_names").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE sn_books (id {pk}, name text NOT NULL, n integer)"),
            "CREATE UNIQUE INDEX sn_books_name ON sn_books (name)".to_owned(),
        ] {
            raw::execute(&sql).run().on(db).await.unwrap();
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        db.on_statement(move |event| {
            if !event.is_schema() {
                log.lock().unwrap().push(event.name().unwrap_or_default());
            }
        });
        let names = || std::mem::take(&mut *seen.lock().unwrap());
        let new = |name: &str| Book::new().set(Book::name, name).set(Book::n, 1);

        let book = new("a").create().on(db).await.unwrap();
        assert_eq!(
            names(),
            ["TRANSACTION", "Book Exists?", "Book Create", "TRANSACTION"]
        );
        db.transaction(async |tx| {
            Book::count().on(tx).await?;
            tx.transaction(async |sp| new("b").create().on(sp).await)
                .await
        })
        .await
        .unwrap();
        assert_eq!(
            names(),
            [
                "TRANSACTION",
                "Book Count",
                "Book Exists?",
                "Book Create",
                "TRANSACTION"
            ]
        );

        Book::sum(Book::n).on(db).await.unwrap();
        Book::average(Book::n).on(db).await.unwrap();
        Book::minimum(Book::n).on(db).await.unwrap();
        Book::maximum(Book::n).on(db).await.unwrap();
        Book::ids().on(db).await.unwrap();
        Book::query().select(Book::n).all().on(db).await.unwrap();
        assert_eq!(
            names(),
            [
                "Book Sum",
                "Book Average",
                "Book Minimum",
                "Book Maximum",
                "Book Ids",
                "Book Pluck"
            ]
        );

        // The value the record holds is no change: an index covers it, so nothing is asked.
        let book = book
            .change()
            .set(Book::name, "a")
            .set(Book::n, 2)
            .update()
            .on(db)
            .await
            .unwrap();
        assert!(!names().contains(&"Book Exists?".to_owned()));
        let book = book
            .change()
            .set(Book::name, "a2")
            .update()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            names(),
            ["TRANSACTION", "Book Exists?", "Book Update", "TRANSACTION"]
        );

        let row = |name: &str| new(name);
        Book::insert_all([row("x")]).run().on(db).await.unwrap();
        assert_eq!(
            names().iter().rfind(|n| *n != "TRANSACTION").unwrap(),
            "Book Insert"
        );
        Book::insert_all([row("y"), row("z")])
            .run()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            names().iter().rfind(|n| *n != "TRANSACTION").unwrap(),
            "Book Bulk Insert"
        );
        Book::upsert_all([row("x")])
            .on_conflict(Book::name)
            .update_all_columns()
            .run()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            names().iter().rfind(|n| *n != "TRANSACTION").unwrap(),
            "Book Upsert"
        );
        Book::upsert_all([row("x"), row("y")])
            .on_conflict(Book::name)
            .update_all_columns()
            .run()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            names().iter().rfind(|n| *n != "TRANSACTION").unwrap(),
            "Book Bulk Upsert"
        );

        book.delete().on(db).await.unwrap();
        assert_eq!(names(), ["Book Destroy"]);
        Book::filter(Book::name.eq("z"))
            .delete_all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(), ["Book Delete All"]);
        raw::execute("DELETE FROM sn_books")
            .run()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(), [""]);
    }
}

#[test]
fn text_of_the_caller_is_explicit_whatever_it_is_filed_under() {
    let mut errors = ValidationErrors::new();
    errors.add(Book::name, "is odd");
    errors.add_base("base", "is closed");
    let flagged: Vec<bool> = errors.details_flagged().map(|(_, _, _, own)| own).collect();
    assert_eq!(flagged, [true, true]);
}
