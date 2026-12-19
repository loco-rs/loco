//! Feature `pagination` (KPI 7): `paginate(page, size, db)` returns one page, the total
//! and the page count, over any filtered, ordered query. Guide: `basics.md` §17.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "fpg_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub kind: String,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE fpg_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, kind TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS fpg_items",
    "CREATE TABLE fpg_items (id bigserial PRIMARY KEY, name text NOT NULL, kind text NOT NULL)",
];

async fn every_check(db: &Db) -> Result<()> {
    for n in 1..=7 {
        let kind = if n % 2 == 0 { "even" } else { "odd" };
        Item::new()
            .set(Item::name, format!("i{n}"))
            .set(Item::kind, kind)
            .create()
            .on(db)
            .await?;
    }
    let names = |page: &Page<Item>| {
        page.items
            .iter()
            .map(|i| i.name.clone())
            .collect::<Vec<_>>()
    };

    let second = Item::query().order(Item::id).paginate(2, 3).on(db).await?;
    assert_eq!(names(&second), ["i4", "i5", "i6"]);
    assert_eq!((second.page, second.page_size), (2, 3));
    assert_eq!((second.total_items, second.total_pages), (7, 3));

    // The last page is short; a page past the end is empty but still reports the total.
    let last = Item::query().order(Item::id).paginate(3, 3).on(db).await?;
    assert_eq!(names(&last), ["i7"]);
    let beyond = Item::query().order(Item::id).paginate(4, 3).on(db).await?;
    assert!(beyond.items.is_empty());
    assert_eq!(beyond.total_items, 7);

    // Page 0 is page 1 and a page size of 0 is 1; neither is an error.
    let first = Item::query().order(Item::id).paginate(0, 0).on(db).await?;
    assert_eq!((first.page, first.page_size, first.total_pages), (1, 1, 7));
    assert_eq!(names(&first), ["i1"]);

    // The total is of the filtered query, and order is the caller's.
    let odd = Item::filter(Item::kind.eq("odd"))
        .order(Item::id.desc())
        .paginate(1, 3)
        .on(db)
        .await?;
    assert_eq!(names(&odd), ["i7", "i5", "i3"]);
    assert_eq!((odd.total_items, odd.total_pages), (4, 2));

    // The model-level shortcut pages the whole table.
    let all = Item::paginate(1, 5).on(db).await?;
    assert_eq!((all.items.len(), all.total_items), (5, 7));
    Ok(())
}

#[tokio::test]
async fn paginate_returns_page_total_and_page_count() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        raw::execute("DROP TABLE fpg_items").run().on(&db).await?;
    }
    Ok(())
}
