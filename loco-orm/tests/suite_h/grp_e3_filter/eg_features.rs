//! Unit EG (D203): a relation scope that calls `reorder` replaces the order the link already
//! has (the target's default scope), as Rails' `has_one :last_post, -> { reorder(title: :desc) }`.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §106 is `guide_reorder_page`.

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
use loco_orm::Dialect;

/// `has_one :post` (the default order, title ascending), `has_one :last_post, -> { reorder(title:
/// :desc) }` and `has_one :newest_post, -> { order(id: :desc) }` (an `order` adds).
#[model(table_name = "eg_authors")]
#[has_one(post: Post, foreign_key = author_id)]
#[has_one(last_post: Post, foreign_key = author_id, scope = |q| q.reorder(Post::title.desc()))]
#[has_one(newest_post: Post, foreign_key = author_id, scope = |q| q.order(Post::id.desc()))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// `default_scope { order(:title) }`.
#[model(table_name = "eg_posts", default_scope = by_title)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

fn by_title(q: Query<Post>) -> Query<Post> {
    q.order(Post::title)
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE eg_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE eg_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, \
     title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS eg_posts",
    "DROP TABLE IF EXISTS eg_authors",
    "CREATE TABLE eg_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE eg_posts (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
];

fn author() -> Author {
    Author {
        id: Id::new(1),
        name: "David".to_owned(),
    }
}

#[track_caller]
fn snap(name: &str, build: impl Fn(Dialect) -> Result<String>, sqlite: &str, postgres: &str) {
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn reorder_replaces_the_default_order() {
    snap(
        "default order",
        |d| author().related(Author::post).to_sql(d),
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = ? ORDER BY "eg_posts"."title" ASC"#,
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = $1 ORDER BY "eg_posts"."title" ASC"#,
    );
    snap(
        "reorder",
        |d| author().related(Author::last_post).to_sql(d),
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = ? ORDER BY "eg_posts"."title" DESC"#,
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = $1 ORDER BY "eg_posts"."title" DESC"#,
    );
    snap(
        "order adds",
        |d| author().related(Author::newest_post).to_sql(d),
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = ? ORDER BY "eg_posts"."title" ASC, "eg_posts"."id" DESC"#,
        r#"SELECT "eg_posts"."id", "eg_posts"."author_id", "eg_posts"."title" FROM "eg_posts" WHERE "eg_posts"."author_id" = $1 ORDER BY "eg_posts"."title" ASC, "eg_posts"."id" DESC"#,
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let david = Author::new()
        .set(Author::name, "David")
        .create()
        .on(db)
        .await?;
    for title in ["Beta", "Alpha", "Gamma"] {
        Post::new()
            .set(Post::author_id, david.id)
            .set(Post::title, title)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `author.post`, `author.last_post` and `Author.preload(:last_post)`.
async fn guide_reorder_page(db: &Db) -> Result<()> {
    let david = Author::query()
        .order(Author::id)
        .first()
        .on(db)
        .await?
        .unwrap();
    // The default scope orders by title: the first post is "Alpha".
    let post = david.related(Author::post).first().on(db).await?.unwrap();
    assert_eq!(post.title, "Alpha");
    // `reorder` replaces that order instead of appending to it: "Gamma".
    let last = david
        .related(Author::last_post)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(last.title, "Gamma");
    // `order` adds a term after the default one: still "Alpha".
    let newest = david
        .related(Author::newest_post)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(newest.title, "Alpha");
    // A preload reads the same scope.
    let loaded = Author::query()
        .includes(Author::last_post)
        .order(Author::id)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(loaded.last_post().unwrap().title, "Gamma");
    Ok(())
}

#[tokio::test]
async fn sqlite_then_postgres() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_reorder_page(&db).await?;
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("eg_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_reorder_page(&db).await?;
    for statement in ["DROP TABLE eg_posts", "DROP TABLE eg_authors"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
