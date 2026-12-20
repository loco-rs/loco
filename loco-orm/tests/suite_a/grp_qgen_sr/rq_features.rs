//! Unit RQ (D196): `Query::excluding` / `excluding_query` (Rails `excluding`), `in_order_of` /
//! `in_order_of_unfiltered` (Rails `in_order_of`) and `delete_all` over a composite key with a join.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §98 is `guide_excluding_page`,
//! `guide_in_order_of_page` and `guide_composite_delete_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::max;
use loco_orm::Dialect;

#[model(table_name = "rq_books")]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
    pub format: Option<String>,
}

/// Keyed by `(shop_id, id)`, as Rails' `Cpk::Order`.
#[model(table_name = "rq_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
    pub status: String,
}

#[model(table_name = "rq_agreements")]
pub struct Agreement {
    pub id: Id<Agreement>,
    pub order_id: i64,
    pub signature: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE rq_books (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, format TEXT)",
    "CREATE TABLE rq_orders (shop_id INTEGER NOT NULL, id INTEGER NOT NULL, status TEXT NOT NULL, \
     PRIMARY KEY (shop_id, id))",
    "CREATE TABLE rq_agreements (id INTEGER PRIMARY KEY AUTOINCREMENT, order_id INTEGER NOT NULL, \
     signature TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS rq_agreements",
    "DROP TABLE IF EXISTS rq_orders",
    "DROP TABLE IF EXISTS rq_books",
    "CREATE TABLE rq_books (id bigserial PRIMARY KEY, title text NOT NULL, format text)",
    "CREATE TABLE rq_orders (shop_id bigint NOT NULL, id bigint NOT NULL, status text NOT NULL, \
     PRIMARY KEY (shop_id, id))",
    "CREATE TABLE rq_agreements (id bigserial PRIMARY KEY, order_id bigint NOT NULL, \
     signature text NOT NULL)",
];

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn same(snapshot: [String; 2], sqlite: &str, postgres: &str) {
    assert!(
        snapshot[0] == sqlite && snapshot[1] == postgres,
        "sqlite:   {}\npostgres: {}",
        snapshot[0],
        snapshot[1]
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (title, format) in [
        ("A", Some("paperback")),
        ("B", Some("ebook")),
        ("C", None),
        ("D", Some("hardcover")),
    ] {
        Book::new()
            .set(Book::title, title)
            .set(Book::format, format.map(str::to_owned))
            .create()
            .on(db)
            .await?;
    }
    for (shop, id, status) in [(1, 1, "open"), (1, 2, "open"), (2, 1, "shipped")] {
        Order::new()
            .set(Order::shop_id, shop)
            .set(Order::id, id)
            .set(Order::status, status)
            .create()
            .on(db)
            .await?;
    }
    for (order, signature) in [(1, "ada"), (2, "bob")] {
        Agreement::new()
            .set(Agreement::order_id, order)
            .set(Agreement::signature, signature)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Book.excluding(..)`, `Order.excluding(..)`, `Book.excluding(query)`.
async fn guide_excluding_page(db: &Db) -> Result<()> {
    let books = Book::query().order(Book::id).all().on(db).await?;
    let titles = |rows: Vec<Book>| rows.into_iter().map(|b| b.title).collect::<Vec<_>>();

    // One record: `id != ?`. Several: `id NOT IN (..)`. None: every row.
    let one = Book::query().excluding([&books[0]]);
    assert_eq!(
        titles(one.clone().order(Book::id).all().on(db).await?),
        ["B", "C", "D"]
    );
    assert!(!one.contains(books[0].id).on(db).await?);
    let two = Book::query().excluding([&books[0], &books[1]]);
    assert_eq!(titles(two.order(Book::id).all().on(db).await?), ["C", "D"]);
    let none = Book::query().excluding(Vec::<&Book>::new());
    assert_eq!(none.count().on(db).await?, 4);
    let nothing = Book::query().excluding(None);
    assert_eq!(nothing.count().on(db).await?, 4);

    // Another query: the rows it selects, in the one statement.
    let ebooks = Book::filter(Book::format.eq("ebook"));
    let rest = Book::query().excluding_query(ebooks).order(Book::id);
    assert_eq!(titles(rest.all().on(db).await?), ["A", "C", "D"]);

    // A composite key: `NOT (shop_id = ? AND id = ?)`.
    let orders = Order::query()
        .order((Order::shop_id, Order::id))
        .all()
        .on(db)
        .await?;
    let others = Order::filter(Order::shop_id.eq(1))
        .excluding([&orders[0]])
        .all()
        .on(db)
        .await?;
    assert_eq!(others.len(), 1);
    assert_eq!(others[0].id, 2);
    Ok(())
}

/// `Book.in_order_of(:format, [..])`.
async fn guide_in_order_of_page(db: &Db) -> Result<()> {
    let titles = |rows: Vec<Book>| rows.into_iter().map(|b| b.title).collect::<Vec<_>>();
    // Only the listed rows, in the order of the list.
    let listed = Book::query()
        .in_order_of(Book::format, ["hardcover", "paperback", "ebook"])
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(listed), ["D", "A", "B"]);
    // `None` is the NULL rows.
    let with_null = Book::query()
        .in_order_of(Book::format, [Some("ebook"), None, Some("paperback")])
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(with_null), ["B", "C", "A"]);
    // No values: no rows.
    let empty = Book::query()
        .in_order_of(Book::format, Vec::<String>::new())
        .all()
        .on(db)
        .await?;
    assert!(empty.is_empty());
    // Unfiltered: the unlisted rows stay, after the listed ones.
    let all = Book::query()
        .in_order_of_unfiltered(Book::format, ["hardcover", "paperback"])
        .order(Book::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(all), ["D", "A", "B", "C"]);
    // Unfiltered with no values: Rails returns `none` before it looks at the filter.
    let nothing = Book::query()
        .in_order_of_unfiltered(Book::format, Vec::<String>::new())
        .all()
        .on(db)
        .await?;
    assert!(nothing.is_empty());
    // After an order that is already set.
    let after = Book::query()
        .order(Book::title.desc())
        .in_order_of(Book::format, ["paperback", "ebook"])
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(after), ["B", "A"]);
    Ok(())
}

/// `Cpk::Order.joins(:order_agreements).where(..).delete_all`.
async fn guide_composite_delete_page(db: &Db) -> Result<()> {
    let signed_by_ada = || {
        Order::query()
            .join_on::<Agreement, _, _>(Agreement::order_id.eq(Order::id))
            .filter(Agreement::signature.eq("ada"))
    };
    // `(shop_id, id) IN (SELECT shop_id, id FROM .. JOIN ..)`: orders 1 of shop 1 and of shop 2
    // both match the join (it compares `id` only); every row of the key goes.
    assert_eq!(signed_by_ada().delete_all().on(db).await?, 2);
    let left = Order::query()
        .order((Order::shop_id, Order::id))
        .all()
        .on(db)
        .await?;
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].shop_id, left[0].id), (1, 2));
    Ok(())
}

/// `Author.distinct.delete_all` selects rows that are not rows of the table: refused as
/// `Unsupported` (Rails: `ActiveRecordError`). A CTE leads the `DELETE` (D924), so a CTE relation
/// is refused as `Unsupported` too (Rails: `ActiveRecordError`).
async fn guide_unpermitted_delete_page(db: &Db) -> Result<()> {
    let distinct = Book::query().distinct().delete_all().on(db).await;
    assert!(
        matches!(distinct, Err(Error::Unsupported { .. })),
        "distinct: {distinct:?}"
    );
    let cte = Query::<Book>::cte(Book::query().select((Book::id, Book::title, Book::format)));
    let from_cte = cte.delete_all().on(db).await;
    assert!(
        matches!(from_cte, Err(Error::Unsupported { .. })),
        "cte: {from_cte:?}"
    );
    assert_eq!(Book::query().count().on(db).await?, 4);
    Ok(())
}

/// `update_all` over a composite key through a join, then `group(..).having(..).delete_all`
/// (run after `guide_composite_delete_page`, which leaves the order `(1, 2)`).
async fn guide_grouped_and_composite_page(db: &Db) -> Result<()> {
    // `(shop_id, id) IN (SELECT shop_id, id FROM .. JOIN ..)` writes the one order bob signed.
    let updated = Order::query()
        .join_on::<Agreement, _, _>(Agreement::order_id.eq(Order::id))
        .filter(Agreement::signature.eq("bob"))
        .change()
        .set(Order::status, "shipped")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(updated, 1);
    let after = Order::query().all().on(db).await?;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].status, "shipped");
    // Grouped by the whole key and kept when `MAX(id) >= 2`: that order goes.
    let grouped = Order::query()
        .group((Order::shop_id, Order::id))
        .having(max(Order::id).ge(2));
    assert_eq!(grouped.delete_all().on(db).await?, 1);
    assert_eq!(Order::query().count().on(db).await?, 0);
    Ok(())
}

#[test]
fn in_order_of_sql() {
    same(
        sql(|d| {
            Book::query()
                .in_order_of(Book::format, ["hardcover", "paperback"])
                .to_sql(d)
        }),
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" WHERE "rq_books"."format" IN (?, ?) ORDER BY (CASE WHEN ("rq_books"."format" = ?) THEN ? WHEN ("rq_books"."format" = ?) THEN ? END) ASC"#,
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" WHERE "rq_books"."format" IN ($1, $2) ORDER BY (CASE WHEN ("rq_books"."format" = $3) THEN $4 WHEN ("rq_books"."format" = $5) THEN $6 END) ASC"#,
    );
    same(
        sql(|d| {
            Book::query()
                .in_order_of(Book::format, [Some("ebook"), None])
                .to_sql(d)
        }),
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" WHERE ("rq_books"."format" IN (?) OR "rq_books"."format" IS NULL) ORDER BY (CASE WHEN ("rq_books"."format" = ?) THEN ? WHEN ("rq_books"."format" IS NULL) THEN ? END) ASC"#,
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" WHERE ("rq_books"."format" IN ($1) OR "rq_books"."format" IS NULL) ORDER BY (CASE WHEN ("rq_books"."format" = $2) THEN $3 WHEN ("rq_books"."format" IS NULL) THEN $4 END) ASC"#,
    );
    same(
        sql(|d| {
            Book::query()
                .in_order_of_unfiltered(Book::id, [Id::new(3), Id::new(1)])
                .to_sql(d)
        }),
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" ORDER BY (CASE WHEN ("rq_books"."id" = ?) THEN ? WHEN ("rq_books"."id" = ?) THEN ? ELSE ? END) ASC"#,
        r#"SELECT "rq_books"."id", "rq_books"."title", "rq_books"."format" FROM "rq_books" ORDER BY (CASE WHEN ("rq_books"."id" = $1) THEN $2 WHEN ("rq_books"."id" = $3) THEN $4 ELSE $5 END) ASC"#,
    );
}

#[tokio::test]
async fn excluding_sql() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    let books = Book::query().order(Book::id).all().on(&db).await?;
    let orders = Order::query()
        .order((Order::shop_id, Order::id))
        .all()
        .on(&db)
        .await?;
    same(
        sql(|d| Book::query().excluding([&books[0]]).to_sql(d)),
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" <> ?",
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" <> $1",
    );
    same(
        sql(|d| Book::query().excluding([&books[0], &books[1]]).to_sql(d)),
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" NOT IN (?, ?)",
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" NOT IN ($1, $2)",
    );
    same(
        sql(|d| {
            Book::query()
                .excluding_query(Book::filter(Book::format.eq("ebook")))
                .to_sql(d)
        }),
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" NOT IN (SELECT \"rq_books\".\"id\" FROM \"rq_books\" WHERE \"rq_books\".\"format\" = ?)",
        "SELECT \"rq_books\".\"id\", \"rq_books\".\"title\", \"rq_books\".\"format\" FROM \"rq_books\" WHERE \"rq_books\".\"id\" NOT IN (SELECT \"rq_books\".\"id\" FROM \"rq_books\" WHERE \"rq_books\".\"format\" = $1)",
    );
    same(
        sql(|d| Order::query().excluding([&orders[0], &orders[1]]).to_sql(d)),
        "SELECT \"rq_orders\".\"shop_id\", \"rq_orders\".\"id\", \"rq_orders\".\"status\" FROM \"rq_orders\" WHERE (NOT (\"rq_orders\".\"shop_id\" = ? AND \"rq_orders\".\"id\" = ?)) AND (NOT (\"rq_orders\".\"shop_id\" = ? AND \"rq_orders\".\"id\" = ?))",
        "SELECT \"rq_orders\".\"shop_id\", \"rq_orders\".\"id\", \"rq_orders\".\"status\" FROM \"rq_orders\" WHERE (NOT (\"rq_orders\".\"shop_id\" = $1 AND \"rq_orders\".\"id\" = $2)) AND (NOT (\"rq_orders\".\"shop_id\" = $3 AND \"rq_orders\".\"id\" = $4))",
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_excluding_page(&db).await?;
    guide_in_order_of_page(&db).await?;
    guide_unpermitted_delete_page(&db).await?;
    guide_composite_delete_page(&db).await?;
    guide_grouped_and_composite_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("rq_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_excluding_page(&db).await?;
    guide_in_order_of_page(&db).await?;
    guide_unpermitted_delete_page(&db).await?;
    guide_composite_delete_page(&db).await?;
    guide_grouped_and_composite_page(&db).await?;
    for statement in [
        "DROP TABLE rq_agreements",
        "DROP TABLE rq_orders",
        "DROP TABLE rq_books",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
