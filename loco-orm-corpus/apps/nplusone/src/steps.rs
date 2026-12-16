//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::StrictLoadingAction;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("S01", |db| Box::pin(s01(db))),
    ("S02", |db| Box::pin(s02(db))),
    ("S03", |db| Box::pin(s03(db))),
    ("S04", |db| Box::pin(s04(db))),
    ("S05", |db| Box::pin(s05(db))),
    ("S06", |db| Box::pin(s06(db))),
    ("S07", |db| Box::pin(s07(db))),
    ("S08", |db| Box::pin(s08(db))),
];

/// `ok`, or the violation as `[owner, association]` (Rails: the owner class and the association's name).
fn outcome<T>(r: Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(Error::StrictLoading {
            model, association, ..
        }) => json!({"violation": [model, association]}),
        Err(other) => json!({"error": format!("{other}")}),
    }
}

/// S01 a strict query: lazy reads fail, the preloaded one reads.
async fn s01(db: &Db) -> Value {
    let books = Book::query().strict_loading().all(db).await.unwrap();
    let lazy_author = outcome(books[0].related(Book::author).sole(db).await);
    let lazy_reviews = outcome(books[0].related(Book::reviews).all(db).await);
    let preloaded = Book::query()
        .includes(Book::author)
        .strict_loading()
        .all(db)
        .await
        .unwrap();
    json!({"strict": books.iter().all(|b| b.is_strict_loading()), "lazy_author": lazy_author, "lazy_reviews": lazy_reviews,
           "preloaded_author": preloaded[0].author().name, "preloaded_still_strict": preloaded[0].is_strict_loading(),
           "preloaded_then_reviews": outcome(preloaded[0].related(Book::reviews).all(db).await)})
}

/// S02 one record marked strict (`strict_loading!`).
async fn s02(db: &Db) -> Value {
    let book = Book::find(Id::new(1), db).await.unwrap();
    let plain = outcome(book.related(Book::author).sole(db).await);
    let marked = book.strict_loading();
    json!({"plain": plain, "marked": marked.is_strict_loading(), "lazy": outcome(marked.related(Book::author).sole(db).await)})
}

/// S03 `has_many :x, strict_loading: true` guards the association: a lazy read fails, a preload reads,
/// and the rows it loads are not marked.
async fn s03(db: &Db) -> Value {
    let author = Author::find(Id::new(1), db).await.unwrap();
    let lazy_option = outcome(author.related(Author::strict_books).all(db).await);
    let lazy_plain = outcome(author.related(Author::books).all(db).await);
    let preloaded = Author::query()
        .includes(Author::strict_books)
        .all(db)
        .await
        .unwrap();
    json!({"lazy_strict_books": lazy_option, "lazy_books": lazy_plain, "owner_strict": preloaded[0].is_strict_loading(),
           "children_strict": preloaded[0].strict_books().iter().map(|b| b.is_strict_loading()).collect::<Vec<_>>()})
}

/// S04 `strict_loading_by_default` on a model.
async fn s04(db: &Db) -> Value {
    let tags = Tag::query().order(Tag::id).all(db).await.unwrap();
    let found = Tag::find(Id::new(2), db).await.unwrap();
    json!({"all_strict": tags.iter().map(|t| t.is_strict_loading()).collect::<Vec<_>>(), "found_strict": found.is_strict_loading(),
           "book_strict": Book::find(Id::new(1), db).await.unwrap().is_strict_loading()})
}

/// S05 the violation propagates to nested preloads of a strict query.
async fn s05(db: &Db) -> Value {
    let authors = Author::query()
        .strict_loading()
        .includes(Author::books.includes(Book::reviews))
        .all(db)
        .await
        .unwrap();
    let books = authors[0].books();
    json!({"authors": authors.iter().map(|a| a.is_strict_loading()).collect::<Vec<_>>(),
           "books": books.iter().map(|b| b.is_strict_loading()).collect::<Vec<_>>(),
           "reviews": books[0].reviews().iter().map(|r| r.is_strict_loading()).collect::<Vec<_>>()})
}

/// S06 `action_on_strict_loading_violation = :log`: the lazy read runs and is reported.
async fn s06(db: &Db) -> Value {
    let events = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let sink = events.clone();
    db.on_strict_loading_violation(move |e| {
        sink.lock()
            .unwrap()
            .push((e.owner().to_owned(), e.association().to_owned()))
    });
    let books = Book::query().strict_loading().all(db).await.unwrap();
    let raised = outcome(books[0].related(Book::author).sole(db).await);
    db.set_action_on_strict_loading_violation(StrictLoadingAction::Log);
    let logged = books[0]
        .related(Book::author)
        .sole(db)
        .await
        .map(|a| a.name);
    let again = books[1]
        .related(Book::reviews)
        .all(db)
        .await
        .map(|r| r.len());
    db.set_action_on_strict_loading_violation(StrictLoadingAction::Raise);
    let raised_again = outcome(books[0].related(Book::author).sole(db).await);
    let seen = events.lock().unwrap().clone();
    json!({"raised": raised, "logged_read": logged.ok(), "logged_collection": again.ok(), "raised_again": raised_again,
           "events": seen})
}

/// S07 `Preloader`: rows already in hand get the association loaded; the one preloaded reads, the rest stay strict.
async fn s07(db: &Db) -> Value {
    // `preload` takes plain rows, so the order is: load the association onto them, then mark them strict
    // (Rails marks first and preloads second; the rows end up in the same state).
    let books = Book::query().order(Book::id).all(db).await.unwrap();
    let loaded: Vec<_> = Book::query()
        .includes(Book::author)
        .preload_onto(books, db)
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.strict_loading())
        .collect();
    json!({"author": loaded[0].author().name, "still_strict": loaded[0].is_strict_loading(),
           "reviews_lazy": outcome(loaded[0].related(Book::reviews).all(db).await)})
}

/// S08 `strict_loading!(mode: :n_plus_one_only)` on a record: it may lazy-load anything, and the rows a
/// lazily read has_many returns are strict, so the N+1 one level down is the violation.
async fn s08(db: &Db) -> Value {
    let book = Book::find(Id::new(1), db)
        .await
        .unwrap()
        .strict_loading_n_plus_one();
    let author = book.related(Book::author).sole(db).await.map(|a| a.name);
    let reviews = book.related(Book::reviews).all(db).await.unwrap();
    let child = outcome(reviews[0].related(Review::book).sole(db).await);
    json!({"strict?": book.is_strict_loading(), "author": author.ok(), "reviews": reviews.len(),
           "children_strict": reviews.iter().map(|r| r.is_strict_loading()).collect::<Vec<_>>(), "child_lazy": child})
}
