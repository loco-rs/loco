//! Workload steps for the `collections` app: the has_many collection API, the statement each
//! form sends (counted through `Db::on_statement`), has_many through, replace/reset, extensions.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Book, Loan, Reader, Shelf};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
    ("C05", |db| Box::pin(c05(db))),
    ("C06", |db| Box::pin(c06(db))),
    ("C07", |db| Box::pin(c07(db))),
];

static COUNTS: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());
static HOOK: Once = Once::new();

/// Count the statements by kind (`count`, `select`, `insert`, `update`, `delete`); transaction
/// control and schema reads are not counted.
fn arm(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            let sql = event.sql().trim_start().to_ascii_uppercase();
            let kind = if sql.starts_with("SELECT COUNT") {
                "count"
            } else if sql.starts_with("SELECT") {
                "select"
            } else if sql.starts_with("INSERT") {
                "insert"
            } else if sql.starts_with("UPDATE") {
                "update"
            } else if sql.starts_with("DELETE") {
                "delete"
            } else {
                return;
            };
            *COUNTS.lock().unwrap().entry(kind).or_insert(0) += 1;
        });
    });
    COUNTS.lock().unwrap().clear();
}

fn take() -> Value {
    json!(std::mem::take(&mut *COUNTS.lock().unwrap()))
}

fn ids(rows: &[Book]) -> Vec<i64> {
    rows.iter().map(|b| b.id.into_inner()).collect()
}

async fn shelf(db: &Db, id: i64) -> Shelf {
    Shelf::find(Id::new(id), db).await.unwrap()
}

/// C01 build / create / create! / `<<` through a has_many.
async fn c01(db: &Db) -> Value {
    let s1 = shelf(db, 1).await;
    let built = s1
        .assoc(Shelf::books)
        .build(Book::new().set(Book::title, "new").set(Book::pages, 1));
    let built = json!({
        "persisted": false,
        "shelf_id": built.read(Book::shelf_id).map(Id::into_inner),
        "title": built.read(Book::title),
    });
    let created = s1
        .assoc(Shelf::books)
        .create(Book::new().set(Book::title, "made").set(Book::pages, 5), db)
        .await
        .unwrap();
    let count = s1.related(Shelf::books).count(db).await.unwrap();
    let bad = s1
        .assoc(Shelf::books)
        .create(Book::new().set(Book::title, "bad").set(Book::pages, -1), db)
        .await;
    let s2 = shelf(db, 2).await;
    let loose = Book::find(Id::new(5), db).await.unwrap();
    s2.assoc(Shelf::books).push(&loose, db).await.unwrap();
    let moved = Book::find(Id::new(5), db).await.unwrap();
    json!({
        "build": built,
        "create": {"persisted": true, "shelf_id": created.shelf_id.map(Id::into_inner), "count": count},
        "create_bang": match bad { Ok(_) => json!("ok"), Err(e) => json!({"error": e.label()}) },
        "push": {"shelf_id": moved.shelf_id.map(Id::into_inner),
                 "count": s2.related(Shelf::books).count(db).await.unwrap()},
    })
}

/// C02 `size`, `length`, `count` on an unloaded and a loaded collection, with the statements sent.
async fn c02(db: &Db) -> Value {
    arm(db);
    let s = shelf(db, 1).await;
    take();
    let books = s.assoc(Shelf::books);
    let n = books.collection().size(db).await.unwrap();
    let size_unloaded = json!([n, take()]);
    let n = books.load(db).await.unwrap().len();
    let length_unloaded = json!([n, take()]);
    let n = s.related(Shelf::books).count(db).await.unwrap();
    let count_unloaded = json!([n, take()]);
    let loaded = books.load(db).await.unwrap();
    take();
    let n = loaded.size(db).await.unwrap();
    let size_loaded = json!([n, take()]);
    let n = loaded.len();
    let length_loaded = json!([n, take()]);
    let n = s.related(Shelf::books).count(db).await.unwrap();
    let count_loaded = json!([n, take()]);
    json!({
        "size_unloaded": size_unloaded, "length_unloaded": length_unloaded,
        "count_unloaded": count_unloaded, "size_loaded": size_loaded,
        "length_loaded": length_loaded, "count_loaded": count_loaded,
    })
}

/// C03 `empty?`, `any?`, `many?` unloaded and loaded, on a full and an empty shelf.
async fn c03(db: &Db) -> Value {
    arm(db);
    let mut out = serde_json::Map::new();
    for (name, id) in [("full", 1), ("empty", 3)] {
        let s = shelf(db, id).await;
        take();
        let rel = || s.related(Shelf::books);
        let empty = !rel().exists(db).await.unwrap();
        let empty_u = json!([empty, take()]);
        let any = rel().exists(db).await.unwrap();
        let any_u = json!([any, take()]);
        let many = rel().many(db).await.unwrap();
        let many_u = json!([many, take()]);
        let loaded = s.assoc(Shelf::books).load(db).await.unwrap();
        take();
        let empty_l = json!([loaded.is_empty(), take()]);
        let any_l = json!([!loaded.is_empty(), take()]);
        let many_l = json!([loaded.len() > 1, take()]);
        out.insert(
            name.into(),
            json!({"empty_unloaded": empty_u, "any_unloaded": any_u, "many_unloaded": many_u,
                   "empty_loaded": empty_l, "any_loaded": any_l, "many_loaded": many_l}),
        );
    }
    Value::Object(out)
}

/// C04 `first` / `last` / `first(n)` unloaded and on a loaded collection.
async fn c04(db: &Db) -> Value {
    arm(db);
    let mut out = serde_json::Map::new();
    for (name, id) in [("full", 1), ("empty", 3)] {
        let s = shelf(db, id).await;
        take();
        let rel = || s.related(Shelf::books);
        let first = rel().first(db).await.unwrap();
        let first_u = json!([first.map(|b| b.id.into_inner()), take()]);
        let last = rel().last(db).await.unwrap();
        let last_u = json!([last.map(|b| b.id.into_inner()), take()]);
        let two = rel().first_n(2, db).await.unwrap();
        let two_u = json!([ids(&two), take()]);
        let loaded = s.assoc(Shelf::books).load(db).await.unwrap();
        take();
        let first_l = json!([loaded.first().map(|b| b.id.into_inner()), take()]);
        let last_l = json!([loaded.last().map(|b| b.id.into_inner()), take()]);
        out.insert(
            name.into(),
            json!({"first_unloaded": first_u, "last_unloaded": last_u, "first2_unloaded": two_u,
                   "first_loaded": first_l, "last_loaded": last_l}),
        );
    }
    Value::Object(out)
}

async fn tables(db: &Db) -> Value {
    let book = Book::find(Id::new(1), db).await.unwrap();
    let mut readers: Vec<i64> = book
        .related(Book::readers)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|r| r.id.into_inner())
        .collect();
    readers.sort_unstable();
    json!({
        "loans": Loan::query().count(db).await.unwrap(),
        "readers": Reader::query().count(db).await.unwrap(),
        "book1_readers": readers,
    })
}

/// C05 `delete` vs `destroy` on a has_many through: the join rows go, the readers stay.
async fn c05(db: &Db) -> Value {
    let book = Book::find(Id::new(1), db).await.unwrap();
    let r1 = Reader::find(Id::new(1), db).await.unwrap();
    let r2 = Reader::find(Id::new(2), db).await.unwrap();
    let before = tables(db).await;
    book.assoc(Book::readers).delete(&r1, db).await.unwrap();
    let after_delete = tables(db).await;
    book.assoc(Book::readers).destroy(&r2, db).await.unwrap();
    let after_destroy = tables(db).await;
    json!({"before": before, "after_delete": after_delete, "after_destroy": after_destroy})
}

/// C06 `replace`, `reload` and `reset`.
async fn c06(db: &Db) -> Value {
    let s = shelf(db, 2).await;
    let b4 = Book::find(Id::new(4), db).await.unwrap();
    let b5 = Book::find(Id::new(5), db).await.unwrap();
    let books = s.assoc(Shelf::books);
    books.replace(&[b5.clone(), b4.clone()], db).await.unwrap();
    let mut first = s.assoc(Shelf::books).ids(db).await.unwrap();
    first.sort_unstable();
    books.replace(&[b5.clone()], db).await.unwrap();
    let mut second = s.assoc(Shelf::books).ids(db).await.unwrap();
    second.sort_unstable();
    let b4_after = Book::find(Id::new(4), db).await.unwrap();
    let mut c = books.collection();
    let loaded_new = c.loaded();
    c.load(db).await.unwrap();
    let loaded_after_load = c.loaded();
    let len = c.len();
    c.reset();
    let loaded_after_reset = c.loaded();
    c.reload(db).await.unwrap();
    json!({
        "after_first": first.iter().map(|i| i.into_inner()).collect::<Vec<_>>(),
        "after_second": second.iter().map(|i| i.into_inner()).collect::<Vec<_>>(),
        "book4_shelf": b4_after.shelf_id.map(Id::into_inner),
        "loaded": [loaded_new, loaded_after_load, loaded_after_reset, c.loaded()],
        "len": [len, c.len()],
    })
}

/// An association extension is a trait on the relation (`has_many :books do def cheap .. end`).
trait Extension {
    fn cheap(self) -> Query<Book>;
    fn titled(self, title: &str) -> Query<Book>;
}

impl Extension for Query<Book> {
    fn cheap(self) -> Query<Book> {
        self.filter(Book::pages.lt(100))
    }
    fn titled(self, title: &str) -> Query<Book> {
        self.filter(Book::title.eq(title))
    }
}

/// C07 association extensions: a block method and an `extend:` module.
async fn c07(db: &Db) -> Value {
    let s = shelf(db, 1).await;
    let cheap = s
        .related(Shelf::books)
        .cheap()
        .order(Book::id)
        .all(db)
        .await
        .unwrap();
    let titled = s
        .related(Shelf::books)
        .titled("beta")
        .all(db)
        .await
        .unwrap();
    let chained = s
        .related(Shelf::books)
        .cheap()
        .titled("alpha")
        .count(db)
        .await
        .unwrap();
    json!({"cheap": ids(&cheap), "titled": ids(&titled), "chained_count": chained})
}
