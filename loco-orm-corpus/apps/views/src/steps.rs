//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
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
    ("V10", |db| Box::pin(v10(db))),
    ("V11", |db| Box::pin(v11(db))),
    ("V12", |db| Box::pin(v12(db))),
];

fn label(e: &Error) -> String {
    match e {
        Error::NotFound { .. } => "not_found".into(),
        other => format!("{other}"),
    }
}

/// V01 the published view, in its second definition (price > 0). Order: total by id.
async fn v01(db: &Db) -> Value {
    let rows = PublishedBook::query()
        .order(PublishedBook::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|b| json!([b.id.get(), b.title, b.price_cents]))
        .collect::<Vec<_>>())
}

/// V02 a grouped view with a join inside. Order: total by author id.
async fn v02(db: &Db) -> Value {
    let rows = AuthorStat::query()
        .order(AuthorStat::author_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|s| json!([s.author_id.get(), s.author_name, s.books, s.copies]))
        .collect::<Vec<_>>())
}

/// V03 find on a keyed view.
async fn v03(db: &Db) -> Value {
    let hit = BookSale::find(Id::new(4), db).await.unwrap();
    let miss = BookSale::find(Id::new(999), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    let hidden = PublishedBook::find(Id::new(3), db)
        .await
        .map(|_| ())
        .map_err(|e| label(&e));
    json!({"hit": [hit.book_id.get(), hit.title, hit.copies], "miss": miss.err(), "unpublished": hidden.err()})
}

/// V04 filter, order, limit and pages over a view. Order: total.
async fn v04(db: &Db) -> Value {
    let top = BookSale::filter(BookSale::copies.gt(0))
        .order(BookSale::copies.desc())
        .order(BookSale::book_id)
        .limit(3)
        .all(db)
        .await
        .unwrap();
    let page = BookSale::query()
        .order(BookSale::book_id)
        .paginate(2, 2, db)
        .await
        .unwrap();
    json!({"top": top.iter().map(|b| json!([b.book_id.get(), b.copies])).collect::<Vec<_>>(),
           "page": {"page": page.page, "total_pages": page.total_pages, "total_items": page.total_items,
                    "ids": page.items.iter().map(|b| *b.book_id.get()).collect::<Vec<_>>()}})
}

/// V05 a view follows its tables: writes to books and sales show in the views at once.
async fn v05(db: &Db) -> Value {
    let before = (
        PublishedBook::query().count(db).await.unwrap(),
        AuthorStat::find(Id::new(3), db).await.unwrap().books,
    );
    let book = Book::new()
        .set(Book::author_id, Id::new(3))
        .set(Book::title, "Eta")
        .set(Book::price_cents, 900)
        .set(Book::published, true)
        .create(db)
        .await
        .unwrap();
    Sale::new()
        .set(Sale::book_id, book.id)
        .set(Sale::qty, 5)
        .set(Sale::sold_on, Date::from_ymd_opt(2026, 3, 1).unwrap())
        .create(db)
        .await
        .unwrap();
    let during = (
        PublishedBook::query().count(db).await.unwrap(),
        AuthorStat::find(Id::new(3), db).await.unwrap().books,
        BookSale::find(book.id, db).await.unwrap().copies,
    );
    book.change()
        .set(Book::published, false)
        .update(db)
        .await
        .unwrap();
    let after = PublishedBook::query().count(db).await.unwrap();
    json!({"before": [before.0, before.1], "during": [during.0, during.1, during.2], "after": after})
}

/// V06 aggregates over a view.
async fn v06(db: &Db) -> Value {
    let total: Option<i64> = BookSale::query()
        .select(sum(BookSale::copies))
        .one(db)
        .await
        .unwrap();
    let per_copies: Vec<(i64, i64)> = BookSale::query()
        .group(BookSale::copies)
        .order(BookSale::copies)
        .select((BookSale::copies, count()))
        .all(db)
        .await
        .unwrap();
    let max: Option<i64> = AuthorStat::query()
        .select(max(AuthorStat::copies))
        .one(db)
        .await
        .unwrap();
    json!({"total": total, "per_copies": per_copies, "max": max})
}

/// V07 an association from a table to a view (has_many) and from a view to a table (belongs_to).
async fn v07(db: &Db) -> Value {
    let authors = Author::query()
        .includes(Author::published_books)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let sales = BookSale::query()
        .includes(BookSale::book)
        .order(BookSale::book_id)
        .limit(3)
        .all(db)
        .await
        .unwrap();
    let published = PublishedBook::query()
        .includes(PublishedBook::author)
        .order(PublishedBook::id)
        .all(db)
        .await
        .unwrap();
    json!({"authors": authors.iter().map(|a| json!([a.id.get(), a.published_books().iter().map(|b| *b.id.get()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
           "sales": sales.iter().map(|s| json!([s.book_id.get(), s.book().title])).collect::<Vec<_>>(),
           "published": published.iter().map(|p| json!([p.id.get(), p.author().name])).collect::<Vec<_>>()})
}

/// V08 joins from tables to views and back, and a filter by a view-backed relation.
async fn v08(db: &Db) -> Value {
    let with_published: Vec<Id<Author>> =
        Author::filter(Author::published_books.any(PublishedBook::price_cents.ge(2000)))
            .order(Author::id)
            .ids(db)
            .await
            .unwrap();
    let without: Vec<Id<Author>> = Author::filter(Author::published_books.missing())
        .order(Author::id)
        .ids(db)
        .await
        .unwrap();
    let joined: Vec<(String, i64)> = Author::query()
        .joins(Author::published_books)
        .group(Author::name)
        .order(Author::name)
        .select((Author::name, count()))
        .all(db)
        .await
        .unwrap();
    json!({"expensive": with_published.iter().map(|i| *i.get()).collect::<Vec<_>>(),
           "none": without.iter().map(|i| *i.get()).collect::<Vec<_>>(), "joined": joined})
}

/// V09 reflection: views are data sources, not tables. Order: sorted.
async fn v09(db: &Db) -> Value {
    let schema = db.schema();
    let mut sources = schema.data_sources().await.unwrap();
    sources.retain(|n| {
        !n.starts_with("schema_") && !n.starts_with("ar_") && !n.starts_with("sqlite_")
    });
    sources.sort();
    json!({"sources": sources})
}

/// V10 an empty view result is an empty list, not an error.
async fn v10(db: &Db) -> Value {
    let none = PublishedBook::filter(PublishedBook::price_cents.gt(100_000))
        .all(db)
        .await
        .unwrap();
    let first = PublishedBook::filter(PublishedBook::price_cents.gt(100_000))
        .first(db)
        .await
        .unwrap();
    json!({"none": none.len(), "first": first.map(|b| b.title)})
}

/// V11 a materialized view is stale until refreshed (PostgreSQL); SQLite has none.
async fn v11(db: &Db) -> Value {
    if db.dialect() != loco_orm::Dialect::Postgres {
        let e = db
            .refresh_materialized_view::<BookRevenue>(false)
            .await
            .unwrap_err();
        return json!({"refresh": if matches!(e, Error::Unsupported { .. }) { "unsupported" } else { "other" }});
    }
    async fn total(db: &Db) -> i64 {
        // Rails' `sum` answers 0 for no rows; here the sum of no rows is NULL (`Option`).
        BookRevenue::query()
            .select(sum(BookRevenue::revenue))
            .one(db)
            .await
            .unwrap()
            .unwrap_or(0)
    }
    let before = total(db).await;
    Sale::new()
        .set(Sale::book_id, Id::new(4))
        .set(Sale::qty, 1)
        .set(Sale::sold_on, Date::from_ymd_opt(2026, 3, 2).unwrap())
        .create(db)
        .await
        .unwrap();
    let stale = total(db).await;
    db.refresh_materialized_view::<BookRevenue>(false)
        .await
        .unwrap();
    let fresh = total(db).await;
    let top = BookRevenue::query()
        .order(BookRevenue::revenue.desc())
        .order(BookRevenue::book_id)
        .first(db)
        .await
        .unwrap()
        .map(|r| (*r.book_id.get(), r.revenue));
    json!({"before": before, "stale": stale, "fresh": fresh, "top": top})
}

/// V12 the schema dump lists the views. Order: sorted by name.
async fn v12(db: &Db) -> Value {
    let dump = db
        .dump_schema(&loco_orm::migrate::DumpOptions::default())
        .await
        .unwrap();
    let mut names: Vec<&str> = dump.views.iter().map(|v| v.name.as_str()).collect();
    names.sort();
    let text = dump.render();
    let written = text
        .lines()
        .filter(|l| {
            l.trim_start().starts_with("s.create_view(")
                || l.trim_start().starts_with("s.create_materialized_view(")
        })
        .count();
    json!({"views": names, "written": written})
}
