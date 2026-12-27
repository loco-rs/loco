//! Wherex steps WH01..WH06. Every step is portable and returns the titles (ids) of the matching books.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Status};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("WH01", |db| Box::pin(wh01(db))),
    ("WH02", |db| Box::pin(wh02(db))),
    ("WH03", |db| Box::pin(wh03(db))),
    ("WH04", |db| Box::pin(wh04(db))),
    ("WH05", |db| Box::pin(wh05(db))),
    ("WH06", |db| Box::pin(wh06(db))),
];

pub fn install(_db: &Db) {}

/// The ids of the books a query finds, in id order.
macro_rules! ids {
    ($q:expr, $db:expr) => {{
        let v: Vec<i64> = $q
            .distinct()
            .order(Book::id)
            .select(Book::id.raw())
            .all()
            .await
            .unwrap();
        v
    }};
}

/// WH01: endless and beginless ranges.
async fn wh01(_db: &Db) -> Value {
    json!({
        "from": ids!(Book::filter(Book::year.ge(1995)), db),
        "to_incl": ids!(Book::filter(Book::year.le(1990)), db),
        "to_excl": ids!(Book::filter(Book::year.lt(1990)), db),
        "half_open": ids!(Book::filter(Book::year.ge(1990) & Book::year.lt(2000)), db),
        "closed": ids!(Book::filter(Book::year.between(1990, 2000)), db),
        "not_from": ids!(Book::filter(!Book::year.ge(1995)), db),
    })
}

/// WH02: arrays containing nil.
async fn wh02(_db: &Db) -> Value {
    json!({
        "with_nil": ids!(Book::filter(Book::label.in_list_nullable([Some("new"), None])), db),
        "only_nil": ids!(Book::filter(Book::label.in_list_nullable([None::<&str>])), db),
        "not_with_nil": ids!(Book::filter(!Book::label.in_list_nullable([Some("new"), None])), db),
        "plain": ids!(Book::filter(Book::label.in_list(["new", "old"])), db),
        "not_plain": ids!(Book::filter(Book::label.not_in_list(["new", "old"])), db),
        "one_nil": ids!(Book::filter(Book::label.in_list_nullable([Some("rare"), None])), db),
    })
}

/// WH03: conditions keyed by the joined table.
async fn wh03(_db: &Db) -> Value {
    let both = Book::query()
        .joins(Book::author)
        .filter(Author::name.eq("bob") & Book::status.eq(Status::Published));
    let either = Book::query()
        .joins(Book::author)
        .filter(Author::name.eq("ann") | Book::year.is_null());
    json!({
        "both": ids!(both, db),
        "either": ids!(either, db),
        "count": Book::query().joins(Book::author).filter(Author::name.eq("ann")).count().await.unwrap(),
    })
}

/// WH04: `where.not(a: x, b: y)` is `NOT (a = x AND b = y)`.
async fn wh04(_db: &Db) -> Value {
    json!({
        "nand": ids!(Book::filter(!(Book::status.eq(Status::Draft) & Book::year.eq(1990))), db),
        "nand_null": ids!(Book::filter(!(Book::status.eq(Status::Published) & Book::year.eq(1990))), db),
        "nand_three": ids!(
            Book::filter(!(Book::status.eq(Status::Published) & Book::year.ge(1990) & Book::label.eq("old"))),
            db
        ),
        "single": ids!(Book::filter(!Book::year.eq(1990)), db),
    })
}

/// WH05: enum labels.
async fn wh05(_db: &Db) -> Value {
    json!({
        "one": ids!(Book::filter(Book::status.eq(Status::Published)), db),
        "several": ids!(Book::filter(Book::status.in_list([Status::Draft, Status::Archived])), db),
        "not_one": ids!(Book::filter(Book::status.ne(Status::Draft)), db),
        "not_several": ids!(Book::filter(Book::status.not_in_list([Status::Draft, Status::Archived])), db),
    })
}

/// WH06: `missing` and `associated` over several associations.
async fn wh06(_db: &Db) -> Value {
    json!({
        "missing_both": ids!(Book::filter(Book::reviews.missing() & Book::loans.missing()), db),
        "associated_both": ids!(Book::filter(Book::reviews.exists() & Book::loans.exists()), db),
        "missing_reviews_loaned": ids!(Book::filter(Book::reviews.missing() & Book::loans.exists()), db),
        "reviewed_or_loaned": ids!(Book::filter(Book::reviews.exists() | Book::loans.exists()), db),
    })
}
