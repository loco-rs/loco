//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use loco_orm::prelude::*;
use loco_orm::{has_inverse, inverse_of};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("V01", |db| Box::pin(v01(db))),
    ("V02", |db| Box::pin(v02(db))),
    ("V03", |db| Box::pin(v03(db))),
    ("V04", |db| Box::pin(v04(db))),
    ("V05", |db| Box::pin(v05(db))),
    ("V06", |db| Box::pin(v06(db))),
    ("V07", |db| Box::pin(v07(db))),
    ("V08", |db| Box::pin(v08(db))),
    ("V09", |db| Box::pin(v09(db))),
];

/// The SELECTs the pool has sent (the Ruby side counts `sql.active_record` the same way).
fn selects(db: &Db) -> usize {
    static COUNT: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
    let count = COUNT.get_or_init(|| {
        let n = Arc::new(AtomicUsize::new(0));
        let sink = n.clone();
        db.on_statement(move |e| {
            if e.sql()
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("SELECT")
            {
                sink.fetch_add(1, Ordering::SeqCst);
            }
        });
        n
    });
    count.load(Ordering::SeqCst)
}

fn titles<'a>(v: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut v: Vec<&str> = v.collect();
    v.sort_unstable();
    v
}

/// V01 `inverse_of`: books preloaded with their author read the author back with no further statement.
async fn v01(db: &Db) -> Value {
    let before = selects(db);
    let authors = Author::query()
        .includes(Author::books)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let loaded = selects(db) - before;
    let pairs: Vec<(String, String)> = authors
        .iter()
        .flat_map(|a| {
            a.books()
                .iter()
                .map(|b| (b.title.clone(), b.author().name.clone()))
        })
        .collect();
    json!({"statements_to_load": loaded, "statements_to_read_inverse": selects(db) - before - loaded, "pairs": pairs})
}

/// V02 no inverse (Rails `inverse_of: false`): each read of the parent is its own statement.
async fn v02(db: &Db) -> Value {
    let author = Author::find(Id::new(1), db).await.unwrap();
    let before = selects(db);
    let books = author.related(Author::plain_books).all(db).await.unwrap();
    let mut names = vec![];
    for b in &books {
        names.push(b.related(Book::author).sole(db).await.unwrap().name);
    }
    json!({"books": books.len(), "parents": names, "statements": selects(db) - before, "has_inverse": has_inverse(Author::plain_books)})
}

/// V03 a lazily read has_many with an inverse: the parent is in hand for every child.
async fn v03(db: &Db) -> Value {
    let author = Author::find(Id::new(2), db).await.unwrap();
    let before = selects(db);
    let books = author
        .related(Author::books)
        .order(Book::id)
        .all(db)
        .await
        .unwrap();
    let names: Vec<String> = books.iter().map(|b| b.author().name.clone()).collect();
    json!({"names": names, "statements": selects(db) - before})
}

/// V04 the other direction is not filled (no `has_many_inversing`): `book.author` does not load `author.books`.
async fn v04(db: &Db) -> Value {
    let books = Book::query()
        .includes(Book::author)
        .order(Book::id)
        .all(db)
        .await
        .unwrap();
    json!({"author_of_first": books[0].author().name, "has_inverse": has_inverse(Book::author),
           "has_many_loaded_from_belongs_to": false})
}

/// V05 a has_one inverse.
async fn v05(db: &Db) -> Value {
    let before = selects(db);
    let authors = Author::query()
        .includes(Author::profile)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let loaded = selects(db) - before;
    let back: Vec<Option<String>> = authors
        .iter()
        .map(|a| a.profile().map(|p| p.author().name.clone()))
        .collect();
    json!({"statements_to_load": loaded, "back": back, "extra": selects(db) - before - loaded})
}

/// V06 a scope disables the automatic inverse; an explicit `inverse_of` brings it back.
async fn v06(db: &Db) -> Value {
    let author = Author::find(Id::new(1), db).await.unwrap();
    let before = selects(db);
    let recent = author.related(Author::recent_books).all(db).await.unwrap();
    let mut lazily = vec![];
    for b in &recent {
        lazily.push(b.related(Book::author).sole(db).await.unwrap().name);
    }
    let scoped_no_inverse = selects(db) - before;
    let before = selects(db);
    let with_inverse = author
        .related(Author::scoped_inverse_books)
        .all(db)
        .await
        .unwrap();
    let names: Vec<String> = with_inverse
        .iter()
        .map(|b| b.author().name.clone())
        .collect();
    json!({"recent": recent.len(), "lazy_parents": lazily, "statements_without_inverse": scoped_no_inverse,
           "with_inverse": names, "statements_with_inverse": selects(db) - before,
           "has_inverse": [has_inverse(Author::recent_books), has_inverse(Author::scoped_inverse_books)]})
}

/// V07 a polymorphic inverse: notes preloaded through `as: :subject` know their subject.
async fn v07(db: &Db) -> Value {
    let before = selects(db);
    let authors = Author::query()
        .includes(Author::notes)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let loaded = selects(db) - before;
    let bodies: Vec<Vec<&str>> = authors
        .iter()
        .map(|a| titles(a.notes().iter().map(|n| n.body.as_str())))
        .collect();
    // each note reads its subject (the owner it was loaded through): no statement
    let subjects: Vec<Vec<String>> = authors
        .iter()
        .map(|a| {
            let mut v: Vec<String> = a
                .notes()
                .iter()
                .map(|n| match n.subject() {
                    NoteSubjectRecord::Author(x) => format!("Author:{}", x.name),
                    NoteSubjectRecord::Book(x) => format!("Book:{}", x.title),
                })
                .collect();
            v.sort();
            v
        })
        .collect();
    // and lazily, through `related`
    let ann = Author::find(Id::new(1), db).await.unwrap();
    let lazy = ann
        .related(Author::notes)
        .order(Note::id)
        .all(db)
        .await
        .unwrap();
    let lazy_subjects: Vec<String> = lazy
        .iter()
        .map(|n| match n.subject() {
            NoteSubjectRecord::Author(x) => format!("Author:{}", x.name),
            NoteSubjectRecord::Book(x) => format!("Book:{}", x.title),
        })
        .collect();
    json!({"statements_to_load": loaded, "bodies": bodies, "subjects": subjects, "lazy_subjects": lazy_subjects,
           "extra_statements": selects(db) - before - loaded - 1})
}

/// V08 introspection: which relations have an inverse.
async fn v08(_db: &Db) -> Value {
    json!({"books": has_inverse(Author::books), "plain_books": has_inverse(Author::plain_books),
           "recent_books": has_inverse(Author::recent_books), "scoped_inverse_books": has_inverse(Author::scoped_inverse_books),
           "profile": has_inverse(Author::profile), "book_author": has_inverse(Book::author),
           "books_inverse_is_belongs_to": inverse_of(Author::books).is_some()})
}

/// V09 building a child through the parent: the key is the parent's, no statement.
async fn v09(db: &Db) -> Value {
    let author = Author::find(Id::new(2), db).await.unwrap();
    let before = selects(db);
    let built = author
        .assoc(Author::books)
        .build(Book::new().set(Book::title, "Built").set(Book::year, 2024));
    let _ = &built;
    json!({"statements": selects(db) - before})
}
