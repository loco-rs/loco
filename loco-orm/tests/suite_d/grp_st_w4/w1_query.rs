//! W1 (query core and rendering, D71): SQL snapshots for SQLite and Postgres, the
//! dialect capability table (SPEC §13), and the same constructs run against SQLite
//! always and Postgres when `ORM_PG_URL` is set. The compile-time halves are
//! `tests/ui/w1_*.rs`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{raw, Locked};
use loco_orm::{Dialect, Model};

#[model(table_name = "w1_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub country: Option<String>,
}

#[model(table_name = "w1_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub year: i32,
    pub views: i32,
}

/// A tree, for the recursive common table expression.
#[model(table_name = "w1_nodes")]
pub struct TreeNode {
    pub id: Id<TreeNode>,
    pub parent_id: Option<Id<TreeNode>>,
    pub name: String,
}

/// The shape of a common table expression: books per author.
#[model(table_name = "w1_tally")]
pub struct Tally {
    #[primary_key]
    pub author_id: Id<Author>,
    pub books: i64,
}

/// The shape of a recursive common table expression: a node and its depth.
#[model(table_name = "w1_subtree")]
pub struct Subtree {
    pub id: Id<TreeNode>,
    pub depth: i32,
}

// D71.1: a scope typed `-> Cond<Book>` can combine conditions with `&` and `|`.
fn recent() -> Cond<Book> {
    Book::year.ge(2000) & Book::views.gt(0)
}

fn popular_or_old() -> Cond<Book> {
    recent() | Book::year.lt(1950) | Book::views.ge(1000)
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE w1_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     country TEXT)",
    "CREATE TABLE w1_books (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES w1_authors(id), title TEXT NOT NULL, \
     year INTEGER NOT NULL, views INTEGER NOT NULL)",
    "CREATE TABLE w1_nodes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     parent_id INTEGER REFERENCES w1_nodes(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS w1_books",
    "DROP TABLE IF EXISTS w1_authors",
    "DROP TABLE IF EXISTS w1_nodes",
    "CREATE TABLE w1_authors (id bigserial PRIMARY KEY, name text NOT NULL, country text)",
    "CREATE TABLE w1_books (id bigserial PRIMARY KEY, \
     author_id bigint NOT NULL REFERENCES w1_authors(id), title text NOT NULL, \
     year integer NOT NULL, views integer NOT NULL)",
    "CREATE TABLE w1_nodes (id bigserial PRIMARY KEY, \
     parent_id bigint REFERENCES w1_nodes(id), name text NOT NULL)",
];

// -- snapshots ------------------------------------------------------------

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(Error::Unsupported { feature, .. }) => format!("Unsupported: {feature}"),
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

fn locked_sql<M: Model, S, L: loco_orm::load::LoadSet<M>>(
    q: &Locked<M, S, L>,
    d: Dialect,
) -> Result<String> {
    q.to_sql(d)
}

#[test]
fn snapshots() {
    snap(
        "conditions, order, limit, offset",
        |d| {
            Book::filter(popular_or_old())
                .order((Book::year.desc(), Book::id))
                .limit(10)
                .offset(20)
                .to_sql(d)
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE (("w1_books"."year" >= ? AND "w1_books"."views" > ?) OR "w1_books"."year" < ? OR "w1_books"."views" >= ?) ORDER BY "w1_books"."year" DESC, "w1_books"."id" ASC LIMIT ? OFFSET ?"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE (("w1_books"."year" >= $1 AND "w1_books"."views" > $2) OR "w1_books"."year" < $3 OR "w1_books"."views" >= $4) ORDER BY "w1_books"."year" DESC, "w1_books"."id" ASC LIMIT $5 OFFSET $6"#,
    );
    snap(
        "Cond::all_of / any_of",
        |d| {
            Book::filter(Cond::all_of([Book::year.ge(1990), Book::views.gt(5)]))
                .filter(Cond::any_of([Book::title.eq("a"), Book::title.eq("b")]))
                .to_sql(d)
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."year" >= ? AND "w1_books"."views" > ? AND ("w1_books"."title" = ? OR "w1_books"."title" = ?)"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."year" >= $1 AND "w1_books"."views" > $2 AND ("w1_books"."title" = $3 OR "w1_books"."title" = $4)"#,
    );
    snap(
        "inner join on a relation",
        |d| {
            Book::query()
                .joins(Book::author)
                .filter(Author::name.eq("Le Guin"))
                .to_sql(d)
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" INNER JOIN "w1_authors" ON "w1_authors"."id" = "w1_books"."author_id" WHERE "w1_authors"."name" = ?"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" INNER JOIN "w1_authors" ON "w1_authors"."id" = "w1_books"."author_id" WHERE "w1_authors"."name" = $1"#,
    );
    snap(
        "RIGHT OUTER JOIN written as the swapped LEFT OUTER JOIN (D66)",
        |d| {
            Author::query()
                .left_joins(Author::books)
                .filter(Book::id.is_null())
                .to_sql(d)
        },
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" LEFT OUTER JOIN "w1_books" ON "w1_books"."author_id" = "w1_authors"."id" WHERE "w1_books"."id" IS NULL"#,
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" LEFT OUTER JOIN "w1_books" ON "w1_books"."author_id" = "w1_authors"."id" WHERE "w1_books"."id" IS NULL"#,
    );
    snap(
        "group, having, aggregates",
        |d| {
            Book::query()
                .group(Book::author_id)
                .having(count().gt(1_i64))
                .select((Book::author_id, count(), sum(Book::views), max(Book::year)))
                .to_sql(d)
        },
        r#"SELECT "w1_books"."author_id", COUNT(*), CAST(SUM("w1_books"."views") AS BIGINT), MAX("w1_books"."year") FROM "w1_books" GROUP BY "w1_books"."author_id" HAVING (COUNT(*)) > ?"#,
        r#"SELECT "w1_books"."author_id", COUNT(*), CAST(SUM("w1_books"."views") AS BIGINT), MAX("w1_books"."year") FROM "w1_books" GROUP BY "w1_books"."author_id" HAVING (COUNT(*)) > $1"#,
    );
    snap(
        "in_query / not_in_query",
        |d| {
            let prolific = Book::query()
                .group(Book::author_id)
                .having(count().gt(1_i64))
                .select(Book::author_id);
            let banned = Book::filter(Book::views.lt(0)).select(Book::author_id);
            Author::filter(Author::id.in_query(prolific))
                .filter(Author::id.not_in_query(banned))
                .to_sql(d)
        },
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" WHERE "w1_authors"."id" IN (SELECT "w1_books"."author_id" FROM "w1_books" GROUP BY "w1_books"."author_id" HAVING (COUNT(*)) > ?) AND "w1_authors"."id" NOT IN (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."views" < ?)"#,
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" WHERE "w1_authors"."id" IN (SELECT "w1_books"."author_id" FROM "w1_books" GROUP BY "w1_books"."author_id" HAVING (COUNT(*)) > $1) AND "w1_authors"."id" NOT IN (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."views" < $2)"#,
    );
    snap(
        "exists / not_exists, correlated",
        |d| {
            let has_recent = Book::query()
                .correlate::<Author>()
                .filter(Book::author_id.eq(Author::id) & Book::year.ge(2000));
            let has_any = Book::query()
                .correlate::<Author>()
                .filter(Book::author_id.eq(Author::id));
            Author::filter(exists(has_recent) | not_exists(has_any)).to_sql(d)
        },
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" WHERE (EXISTS(SELECT 1 FROM "w1_books" WHERE "w1_books"."author_id" = "w1_authors"."id" AND "w1_books"."year" >= ?) OR (NOT EXISTS(SELECT 1 FROM "w1_books" WHERE "w1_books"."author_id" = "w1_authors"."id")))"#,
        r#"SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" WHERE (EXISTS(SELECT 1 FROM "w1_books" WHERE "w1_books"."author_id" = "w1_authors"."id" AND "w1_books"."year" >= $1) OR (NOT EXISTS(SELECT 1 FROM "w1_books" WHERE "w1_books"."author_id" = "w1_authors"."id")))"#,
    );
    snap(
        "union / union_all of queries, arms keep their order and limit",
        |d| {
            let newest = Book::query().order(Book::year.desc()).limit(2);
            let oldest = Book::query().order(Book::year).limit(2);
            newest
                .union(oldest)
                .union_all(Book::filter(Book::views.eq(0)))
                .order(Book::id)
                .to_sql(d)
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM (SELECT * FROM (SELECT * FROM (SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" DESC LIMIT ?) AS "__set0" UNION SELECT * FROM (SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" ASC LIMIT ?) AS "__set1") AS "__set0" UNION ALL SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."views" = ?) AS "w1_books" ORDER BY "w1_books"."id" ASC"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM (SELECT * FROM (SELECT * FROM (SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" DESC LIMIT $1) AS "__set0" UNION (SELECT * FROM (SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" ASC LIMIT $2) AS "__set1")) AS "__set0" UNION ALL (SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."views" = $3)) AS "w1_books" ORDER BY "w1_books"."id" ASC"#,
    );
    snap(
        "intersect / except of selects",
        |d| {
            let a = Book::filter(Book::year.ge(2000)).select(Book::author_id);
            let b = Book::filter(Book::views.gt(10)).select(Book::author_id);
            let c = Book::filter(Book::title.eq("x")).select(Book::author_id);
            a.except(b).intersect(c).to_sql(d)
        },
        r#"SELECT * FROM (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."year" >= ? EXCEPT SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."views" > ?) AS "__setw" INTERSECT SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."title" = ?"#,
        r#"SELECT * FROM (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."year" >= $1 EXCEPT (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."views" > $2)) AS "__setw" INTERSECT (SELECT "w1_books"."author_id" FROM "w1_books" WHERE "w1_books"."title" = $3)"#,
    );
    snap(
        "common table expression",
        |d| {
            let tally = Query::<Tally>::cte(
                Book::query()
                    .group(Book::author_id)
                    .select((Book::author_id, count())),
            );
            tally.filter(Tally::books.ge(2_i64)).to_sql(d)
        },
        r#"WITH "w1_tally" ("author_id", "books") AS (SELECT "w1_books"."author_id", COUNT(*) FROM "w1_books" GROUP BY "w1_books"."author_id") SELECT "w1_tally"."author_id", "w1_tally"."books" FROM "w1_tally" WHERE "w1_tally"."books" >= ?"#,
        r#"WITH "w1_tally" ("author_id", "books") AS (SELECT "w1_books"."author_id", COUNT(*) FROM "w1_books" GROUP BY "w1_books"."author_id") SELECT "w1_tally"."author_id", "w1_tally"."books" FROM "w1_tally" WHERE "w1_tally"."books" >= $1"#,
    );
    snap(
        "recursive common table expression",
        |d| {
            Query::<Subtree>::recursive_cte(
                TreeNode::filter(TreeNode::parent_id.is_null()).select((TreeNode::id, val(0_i32))),
                |tree| {
                    tree.join_on::<TreeNode, _, _>(TreeNode::parent_id.eq(Subtree::id))
                        .select((TreeNode::id, Subtree::depth + 1_i32))
                },
            )
            .order((Subtree::depth, Subtree::id))
            .to_sql(d)
        },
        r#"WITH RECURSIVE "w1_subtree" ("id", "depth") AS (SELECT "w1_nodes"."id", ? FROM "w1_nodes" WHERE "w1_nodes"."parent_id" IS NULL UNION ALL SELECT "w1_nodes"."id", "w1_subtree"."depth" + ? FROM "w1_subtree" INNER JOIN "w1_nodes" ON "w1_nodes"."parent_id" = "w1_subtree"."id") SELECT "w1_subtree"."id", "w1_subtree"."depth" FROM "w1_subtree" ORDER BY "w1_subtree"."depth" ASC, "w1_subtree"."id" ASC"#,
        r#"WITH RECURSIVE "w1_subtree" ("id", "depth") AS (SELECT "w1_nodes"."id", $1 FROM "w1_nodes" WHERE "w1_nodes"."parent_id" IS NULL UNION ALL (SELECT "w1_nodes"."id", "w1_subtree"."depth" + $2 FROM "w1_subtree" INNER JOIN "w1_nodes" ON "w1_nodes"."parent_id" = "w1_subtree"."id")) SELECT "w1_subtree"."id", "w1_subtree"."depth" FROM "w1_subtree" ORDER BY "w1_subtree"."depth" ASC, "w1_subtree"."id" ASC"#,
    );
    snap(
        "joining a common table from another query",
        |d| {
            let tally = Query::<Tally>::cte(
                Book::query()
                    .group(Book::author_id)
                    .select((Book::author_id, count())),
            );
            Author::query()
                .with_cte(&tally)
                .join_on::<Tally, _, _>(Tally::author_id.eq(Author::id))
                .filter(Tally::books.gt(1_i64))
                .to_sql(d)
        },
        r#"WITH "w1_tally" ("author_id", "books") AS (SELECT "w1_books"."author_id", COUNT(*) FROM "w1_books" GROUP BY "w1_books"."author_id") SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" INNER JOIN "w1_tally" ON "w1_tally"."author_id" = "w1_authors"."id" WHERE "w1_tally"."books" > ?"#,
        r#"WITH "w1_tally" ("author_id", "books") AS (SELECT "w1_books"."author_id", COUNT(*) FROM "w1_books" GROUP BY "w1_books"."author_id") SELECT "w1_authors"."id", "w1_authors"."name", "w1_authors"."country" FROM "w1_authors" INNER JOIN "w1_tally" ON "w1_tally"."author_id" = "w1_authors"."id" WHERE "w1_tally"."books" > $1"#,
    );
    snap(
        "for_update",
        |d| locked_sql(&Book::filter(Book::id.eq(Id::new(1))).lock(), d),
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."id" = ?"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" WHERE "w1_books"."id" = $1 FOR UPDATE"#,
    );
    snap(
        "for_update skip_locked, for_share nowait, key-share variants",
        |d| {
            let a = locked_sql(
                &Book::query().order(Book::id).limit(1).lock().skip_locked(),
                d,
            )?;
            let b = locked_sql(&Book::query().for_share().nowait(), d)?;
            let c = locked_sql(&Book::query().for_no_key_update(), d)?;
            let e = locked_sql(&Book::query().for_key_share(), d)?;
            Ok(format!("{a} | {b} | {c} | {e}"))
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."id" ASC LIMIT ? | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books""#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."id" ASC LIMIT $1 FOR UPDATE SKIP LOCKED | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" FOR SHARE NOWAIT | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" FOR NO KEY UPDATE | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" FOR KEY SHARE"#,
    );
    snap(
        "for_update with a join locks the queried table",
        |d| locked_sql(&Book::query().joins(Book::author).lock(), d),
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" INNER JOIN "w1_authors" ON "w1_authors"."id" = "w1_books"."author_id""#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" INNER JOIN "w1_authors" ON "w1_authors"."id" = "w1_books"."author_id" FOR UPDATE OF "w1_books""#,
    );
    snap(
        "for_update on a distinct select",
        |d| locked_sql(&Book::query().distinct().lock(), d),
        r#"SELECT DISTINCT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books""#,
        "Unsupported: row lock on a derived, distinct or grouped select",
    );
    snap(
        "reverse_order",
        |d| {
            let a = Book::query()
                .order((Book::year.desc().nulls_last(), Book::id))
                .reverse_order()
                .to_sql(d)?;
            let b = Book::query().reverse_order().to_sql(d)?;
            Ok(format!("{a} | {b}"))
        },
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" ASC NULLS FIRST, "w1_books"."id" DESC | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."id" DESC"#,
        r#"SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."year" ASC NULLS FIRST, "w1_books"."id" DESC | SELECT "w1_books"."id", "w1_books"."author_id", "w1_books"."title", "w1_books"."year", "w1_books"."views" FROM "w1_books" ORDER BY "w1_books"."id" DESC"#,
    );
    snap(
        "reverse_order of a select with no order (Rails reverses the key)",
        |d| Book::query().select(Book::title).reverse_order().to_sql(d),
        r#"SELECT "w1_books"."title" FROM "w1_books" ORDER BY "w1_books"."id" DESC"#,
        r#"SELECT "w1_books"."title" FROM "w1_books" ORDER BY "w1_books"."id" DESC"#,
    );
}

// -- running them ---------------------------------------------------------

async fn seed(db: &Db) -> Result<(Vec<Author>, Vec<Book>)> {
    let mut authors = Vec::new();
    for (name, country) in [("Le Guin", Some("US")), ("Lem", Some("PL")), ("Anon", None)] {
        authors.push(
            Author::new()
                .set(Author::name, name)
                .set(Author::country, country.map(str::to_string))
                .create()
                .on(db)
                .await?,
        );
    }
    let mut books = Vec::new();
    let rows = [
        (0, "Earthsea", 1968, 50),
        (0, "Dispossessed", 1974, 40),
        (0, "Lavinia", 2008, 5),
        (1, "Solaris", 1961, 70),
        (1, "Fiasco", 1986, 0),
    ];
    for (author, title, year, views) in rows {
        books.push(
            Book::new()
                .set(Book::author_id, authors[author].id)
                .set(Book::title, title)
                .set(Book::year, year)
                .set(Book::views, views)
                .create()
                .on(db)
                .await?,
        );
    }
    let root = TreeNode::new()
        .set(TreeNode::name, "root")
        .create()
        .on(db)
        .await?;
    let a = TreeNode::new()
        .set(TreeNode::name, "a")
        .set(TreeNode::parent_id, Some(root.id))
        .create()
        .on(db)
        .await?;
    TreeNode::new()
        .set(TreeNode::name, "a1")
        .set(TreeNode::parent_id, Some(a.id))
        .create()
        .on(db)
        .await?;
    TreeNode::new()
        .set(TreeNode::name, "b")
        .set(TreeNode::parent_id, Some(root.id))
        .create()
        .on(db)
        .await?;
    Ok((authors, books))
}

fn titles(books: &[Book]) -> Vec<&str> {
    books.iter().map(|b| b.title.as_str()).collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let (authors, _books) = seed(db).await?;

    // Same-scope conditions and folds.
    let recent_books = Book::filter(recent()).order(Book::id).all().on(db).await?;
    assert_eq!(titles(&recent_books), ["Lavinia"]);
    let none = Book::filter(Cond::any_of(Vec::<Cond<Book>>::new()))
        .all()
        .on(db)
        .await?;
    assert!(none.is_empty());
    let all = Book::filter(Cond::all_of(Vec::<Cond<Book>>::new()))
        .count()
        .on(db)
        .await?;
    assert_eq!(all, 5);

    // in_query / not_in_query.
    let prolific = Book::query()
        .group(Book::author_id)
        .having(count().gt(2_i64))
        .select(Book::author_id);
    let found = Author::filter(Author::id.in_query(prolific.clone()))
        .all()
        .on(db)
        .await?;
    assert_eq!(found, vec![authors[0].clone()]);
    let others = Author::filter(Author::id.not_in_query(prolific))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(others, vec![authors[1].clone(), authors[2].clone()]);

    // Correlated EXISTS.
    let with_recent = Author::filter(exists(
        Book::query()
            .correlate::<Author>()
            .filter(Book::author_id.eq(Author::id) & Book::year.ge(2000)),
    ))
    .all()
    .on(db)
    .await?;
    assert_eq!(with_recent, vec![authors[0].clone()]);
    let without_books = Author::filter(not_exists(
        Book::query()
            .correlate::<Author>()
            .filter(Book::author_id.eq(Author::id)),
    ))
    .all()
    .on(db)
    .await?;
    assert_eq!(without_books, vec![authors[2].clone()]);
    // An uncorrelated subquery that matches nothing folds to a constant.
    assert_eq!(
        Author::filter(exists(Book::query().none()))
            .count()
            .on(db)
            .await?,
        0
    );

    // RIGHT OUTER JOIN as the swapped LEFT JOIN: authors with no books.
    let lonely = Author::query()
        .left_joins(Author::books)
        .filter(Book::id.is_null())
        .all()
        .on(db)
        .await?;
    assert_eq!(lonely, vec![authors[2].clone()]);

    // Set operations.
    let newest = Book::query().order(Book::year.desc()).limit(2);
    let oldest = Book::query().order(Book::year).limit(2);
    let ends = newest
        .clone()
        .union(oldest.clone())
        .order(Book::year)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(&ends), ["Solaris", "Earthsea", "Fiasco", "Lavinia"]);
    let doubled = newest
        .clone()
        .union_all(newest.clone())
        .count()
        .on(db)
        .await?;
    assert_eq!(doubled, 4);
    let deduped = newest.clone().union(newest.clone()).count().on(db).await?;
    assert_eq!(deduped, 2);
    let both = Book::filter(Book::year.lt(1980))
        .intersect(Book::filter(Book::views.ge(50)))
        .order(Book::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(&both), ["Earthsea", "Solaris"]);
    let rest = Book::query()
        .except(Book::filter(Book::views.ge(40)))
        .order(Book::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(&rest), ["Lavinia", "Fiasco"]);
    let first_of_union = Book::filter(Book::year.lt(1965))
        .union(Book::filter(Book::year.gt(2000)))
        .order(Book::year.desc())
        .first()
        .on(db)
        .await?;
    assert_eq!(first_of_union.map(|b| b.title), Some("Lavinia".to_string()));
    let ids: Vec<Id<Author>> = Book::filter(Book::year.ge(1970))
        .select(Book::author_id)
        .except(Book::filter(Book::views.eq(0)).select(Book::author_id))
        .all()
        .on(db)
        .await?;
    assert_eq!(ids, vec![authors[0].id]);
    // (a ∪ b) ∩ c keeps its left-to-right meaning on both dialects.
    let a = Book::filter(Book::year.lt(1970)).select(Book::title);
    let b = Book::filter(Book::year.gt(2000)).select(Book::title);
    let c = Book::filter(Book::views.ge(50)).select(Book::title);
    let mut kept = a.union(b).intersect(c).all().on(db).await?;
    kept.sort();
    assert_eq!(kept, ["Earthsea", "Solaris"]);
    // A bulk write over a set operation is refused, not narrowed to the outer filter.
    let refused = Book::filter(Book::year.lt(1965))
        .union(Book::filter(Book::year.gt(2000)))
        .filter(Book::id.gt(Id::new(0)))
        .delete_all()
        .on(db)
        .await;
    assert!(matches!(refused, Err(Error::Unsupported { .. })));

    // Common table expressions.
    let tally = Query::<Tally>::cte(
        Book::query()
            .group(Book::author_id)
            .select((Book::author_id, count())),
    );
    let busy = tally
        .clone()
        .filter(Tally::books.ge(2_i64))
        .order(Tally::books.desc())
        .all()
        .on(db)
        .await?;
    assert_eq!(
        busy.iter()
            .map(|t| (t.author_id, t.books))
            .collect::<Vec<_>>(),
        vec![(authors[0].id, 3), (authors[1].id, 2)]
    );
    let joined = Author::query()
        .with_cte(&tally)
        .join_on::<Tally, _, _>(Tally::author_id.eq(Author::id))
        .filter(Tally::books.gt(2_i64))
        .all()
        .on(db)
        .await?;
    assert_eq!(joined, vec![authors[0].clone()]);
    let subtree = Query::<Subtree>::recursive_cte(
        TreeNode::filter(TreeNode::parent_id.is_null()).select((TreeNode::id, val(0_i32))),
        |tree| {
            tree.join_on::<TreeNode, _, _>(TreeNode::parent_id.eq(Subtree::id))
                .select((TreeNode::id, Subtree::depth + 1_i32))
        },
    )
    .order((Subtree::depth, Subtree::id))
    .all()
    .on(db)
    .await?;
    assert_eq!(
        subtree.iter().map(|s| s.depth).collect::<Vec<_>>(),
        [0, 1, 1, 2]
    );

    // reverse_order.
    let forward = Book::query().order(Book::year).all().on(db).await?;
    let mut backward = Book::query()
        .order(Book::year)
        .reverse_order()
        .all()
        .on(db)
        .await?;
    backward.reverse();
    assert_eq!(forward, backward);
    let by_key = Book::query().reverse_order().first().on(db).await?;
    assert_eq!(by_key.map(|b| b.title), Some("Fiasco".to_string()));
    // Rails reverses the key for a select with no order too.
    let titles = Book::query()
        .select(Book::title)
        .reverse_order()
        .all()
        .on(db)
        .await?;
    assert_eq!(titles.first().map(String::as_str), Some("Fiasco"));

    // Row locks.
    let claimed = db
        .transaction(async |tx| {
            Book::filter(Book::views.ge(0))
                .order(Book::id)
                .limit(1)
                .lock()
                .skip_locked()
                .first()
                .on(tx)
                .await
        })
        .await;
    // SQLite renders no lock clause (SPEC §4.9), so the statement still runs.
    assert_eq!(claimed?.map(|b| b.title), Some("Earthsea".into()));
    let shared = db
        .transaction(async |tx| Author::query().for_share().find(authors[1].id).on(tx).await)
        .await;
    assert_eq!(shared?, authors[1]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w1_query: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE w1_books",
        "DROP TABLE w1_authors",
        "DROP TABLE w1_nodes",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
