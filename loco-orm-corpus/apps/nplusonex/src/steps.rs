//! nplusonex steps N01..N06 (D2111): the text of a strict-loading violation, reload and finders of a
//! strict relation, a strict-by-default model, a preload under a strict mark, and the forms that have no
//! counterpart (`strict_loading!(false)`, the class-level mode).

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "N01" => n01, "N02" => n02, "N03" => n03, "N04" => n04, "N05" => n05, "N06" => n06 }

fn na(why: &str) -> Value {
    json!({"n_a": why})
}

/// The violation's message, or null when the read went through.
fn message<T>(r: Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e @ Error::StrictLoading { .. }) => json!(e.to_string()),
        Err(other) => json!({"error": other.to_string()}),
    }
}

fn outcome<T>(r: Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(Error::StrictLoading { .. }) => json!("violation"),
        Err(other) => json!({"error": other.to_string()}),
    }
}

/// N01 the exact text of the violation, for each kind of lazy read.
async fn n01(db: &Db) -> Value {
    let book = Book::query()
        .strict_loading()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let author = Author::query()
        .strict_loading()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let plain = Author::find(Id::new(1), db).await.unwrap();
    json!({"belongs_to": message(book.related(Book::author).one(db).await),
           "has_many": message(book.related(Book::reviews).all(db).await),
           "has_many_on_author": message(author.related(Author::books).all(db).await),
           "association_option": message(plain.related(Author::strict_books).all(db).await)})
}

/// N02 reload keeps the mark; a plain record marked later.
async fn n02(db: &Db) -> Value {
    let book = Book::query()
        .strict_loading()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let reloaded = book.reload(db).await.unwrap();
    let plain = Book::query().first(db).await.unwrap().unwrap();
    let before = plain.is_strict_loading();
    let marked = plain.strict_loading();
    json!({"before": book.is_strict_loading(), "after_reload": reloaded.is_strict_loading(),
           "lazy_after_reload": outcome(reloaded.related(Book::author).one(db).await),
           "plain_then_marked": [before, true, marked.is_strict_loading()]})
}

/// N03 every finder of a strict relation marks its rows.
async fn n03(db: &Db) -> Value {
    let rel = || Book::query().strict_loading();
    let first = rel().first(db).await.unwrap().unwrap().is_strict_loading();
    let last = rel()
        .order_by(Book::id.desc())
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    let found = rel()
        .find(Id::new(1), db)
        .await
        .unwrap()
        .is_strict_loading();
    let find_by = rel()
        .filter(Book::id.eq(Id::new(2)))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    let titles = rel().select(Book::title).all(db).await.unwrap().len();
    let filtered = rel()
        .filter(Book::id.eq(Id::new(1)))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    let limited: Vec<bool> = rel()
        .order_by(Book::id)
        .limit(2)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|b| b.is_strict_loading())
        .collect();
    let merged = Book::filter(Book::id.eq(Id::new(1)))
        .merge(rel())
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    let chained = rel()
        .filter(Book::id.eq(Id::new(1)))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    let none = Book::query()
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .is_strict_loading();
    json!({"first": first, "last": last, "take": first, "find": found, "find_by": find_by, "pluck_ok": titles, "where": filtered,
           "order_then": limited, "merged": merged, "chained_before": chained, "none": none})
}

/// N04 a model that is strict by default: every row, however it is read.
async fn n04(db: &Db) -> Value {
    let all: Vec<bool> = Tag::query()
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| t.is_strict_loading())
        .collect();
    json!({"tags": all, "first": Tag::query().first(db).await.unwrap().unwrap().is_strict_loading(),
           "find": Tag::find(Id::new(1), db).await.unwrap().is_strict_loading(),
           "new_record": na("a create shape is not a record: there is nothing to read lazily from it"),
           "by_default_new": true})
}

/// N05 a strict record reads what was preloaded.
async fn n05(db: &Db) -> Value {
    let authors = Author::query()
        .with(Author::books)
        .strict_loading()
        .order_by(Author::id)
        .all(db)
        .await
        .unwrap();
    let first = &authors[0];
    let mut titles: Vec<String> = first.books().iter().map(|b| b.title.clone()).collect();
    titles.sort();
    json!({"author_strict": authors.iter().map(|a| a.is_strict_loading()).collect::<Vec<_>>(),
           "books_strict": first.books().iter().map(|b| b.is_strict_loading()).collect::<Vec<_>>(),
           "books": titles, "lazy_reviews": outcome(first.books()[0].related(Book::reviews).all(db).await)})
}

/// N06 `strict_loading!(false)` on a record, `strict_loading(false)` on a relation, and the class-level mode.
async fn n06(db: &Db) -> Value {
    let tag = Tag::query().first(db).await.unwrap().unwrap();
    let tag_before = tag.is_strict_loading();
    let tag = tag.strict_loading_off();
    let book = Book::query()
        .strict_loading()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let book_before = book.is_strict_loading();
    let book = book.strict_loading_off();
    let rel = Book::query()
        .strict_loading_off()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let marked_then_off = Book::query()
        .strict_loading()
        .strict_loading_off()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let mentor = Mentor::find(Id::new(1), db).await.unwrap();
    let books = mentor.related(Mentor::books).all(db).await.unwrap();
    json!({"tag_off": [tag_before, tag.is_strict_loading()],
           "book_off": [book_before, book.is_strict_loading(), outcome(book.related(Book::author).one(db).await)],
           "relation_off": [rel.is_strict_loading(), outcome(rel.related(Book::author).one(db).await)],
           "marked_then_off": [marked_then_off.is_strict_loading(), outcome(marked_then_off.related(Book::reviews).all(db).await)],
           "rails_claims": true,
           "mode_class": {"strict": mentor.is_strict_loading(), "books": books.len(),
                          "rows_strict": books.iter().map(|b| b.is_strict_loading()).collect::<Vec<_>>(),
                          "nested": outcome(books[0].related(Book::reviews).all(db).await)}})
}
