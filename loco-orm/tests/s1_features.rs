//! Features of unit S1 (D101): relation scopes, `has_and_belongs_to_many`, `dependent` on a
//! `through` relation, nested `through`. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.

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

// ---- 1. relation scopes ----------------------------------------------------------------

#[model(table = "s1_authors")]
#[has_many(posts: Post)]
// A closure scope, typed: `q` is a `Query<Post>`.
#[has_many(recent_posts: Post, scope = |q| q.order_by(Post::id.desc()))]
// A named scope: any `fn(Query<Post>) -> Query<Post>`.
#[has_many(live_posts: Post, scope = Post::only_live)]
#[has_many(comments: Comment, through = posts, source = comments)]
// The scope of the `through` relation applies to its own link: only live posts count.
#[has_many(live_comments: Comment, through = live_posts, source = comments)]
// The scope of the relation applies to the target.
#[has_many(flagged_comments: Comment, through = posts, source = comments, scope = |q| q.filter(Comment::flagged.eq(true)))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "s1_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub live: bool,
}

impl Post {
    pub fn only_live(q: Query<Self>) -> Query<Self> {
        q.filter(Post::live.eq(true))
    }
}

#[model(table = "s1_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub flagged: bool,
}

const TABLES: [&str; 3] = ["s1_comments", "s1_posts", "s1_authors"];

fn ddl(dialect: Dialect) -> Vec<String> {
    let (pk, int, text, boolean) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT", "INTEGER"),
        _ => ("bigserial PRIMARY KEY", "bigint", "text", "boolean"),
    };
    let mut out: Vec<String> = TABLES.iter().map(|table| format!("DROP TABLE IF EXISTS {table}")).collect();
    out.extend([
        format!("CREATE TABLE s1_authors (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_posts (id {pk}, author_id {int} NOT NULL REFERENCES s1_authors(id), title {text} NOT NULL, live {boolean} NOT NULL)"),
        format!("CREATE TABLE s1_comments (id {pk}, post_id {int} NOT NULL REFERENCES s1_posts(id), body {text} NOT NULL, flagged {boolean} NOT NULL)"),
    ]);
    out
}

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(s == sqlite && p == postgres, "{name}\n  sqlite:   {s}\n  postgres: {p}");
}

#[test]
fn snapshots() {
    snap("scope join", |d| Author::query().join(Author::live_posts).select(Post::title).to_sql(d), "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope left join", |d| Author::query().left_join(Author::live_posts).select(Author::name).to_sql(d), "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope exists", |d| Author::filter(Author::live_posts.exists()).to_sql(d), "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" WHERE EXISTS(SELECT 1 FROM \"s1_posts\" WHERE \"s1_posts\".\"live\" = ? AND \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\")", "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" WHERE EXISTS(SELECT 1 FROM \"s1_posts\" WHERE \"s1_posts\".\"live\" = $1 AND \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\")");
    snap("through scope join", |d| Author::query().join(Author::live_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ? INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1 INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"");
    snap("target scope join", |d| Author::query().join(Author::flagged_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = ?", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = $1");
}

struct Seed {
    ann: Author,
    bob: Author,
}

async fn seed(db: &Db, dialect: Dialect) -> Result<Seed> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run(db).await?;
    }
    let ann = Author::new().name("Ann").create(db).await?;
    let bob = Author::new().name("Bob").create(db).await?;
    let p1 = Post::new().author_id(ann.id).title("p1").live(true).create(db).await?;
    let p2 = Post::new().author_id(ann.id).title("p2").live(false).create(db).await?;
    let p3 = Post::new().author_id(ann.id).title("p3").live(true).create(db).await?;
    Post::new().author_id(bob.id).title("p4").live(false).create(db).await?;
    Comment::new().post_id(p1.id).body("c1").flagged(false).create(db).await?;
    Comment::new().post_id(p1.id).body("c2").flagged(true).create(db).await?;
    Comment::new().post_id(p2.id).body("c3").flagged(true).create(db).await?;
    Comment::new().post_id(p3.id).body("c4").flagged(false).create(db).await?;
    Ok(Seed { ann, bob })
}

fn titles(posts: Vec<Post>) -> Vec<String> {
    posts.into_iter().map(|p| p.title).collect()
}

fn bodies(comments: Vec<Comment>) -> Vec<String> {
    let mut out: Vec<String> = comments.into_iter().map(|c| c.body).collect();
    out.sort();
    out
}

async fn scope_checks(db: &Db, dialect: Dialect) -> Result<()> {
    let s = seed(db, dialect).await?;

    // The relation query, the order and the filter of the scope.
    assert_eq!(titles(s.ann.related(Author::recent_posts).all(db).await?), ["p3", "p2", "p1"]);
    assert_eq!(titles(s.ann.related(Author::live_posts).order_by(Post::id).all(db).await?), ["p1", "p3"]);
    assert_eq!(bodies(s.ann.related(Author::live_comments).all(db).await?), ["c1", "c2", "c4"]);
    assert_eq!(bodies(s.ann.related(Author::flagged_comments).all(db).await?), ["c2", "c3"]);
    assert_eq!(bodies(s.ann.related(Author::comments).all(db).await?), ["c1", "c2", "c3", "c4"]);

    // Preload applies the same scope, per parent.
    let authors = Author::query()
        .with(Author::recent_posts)
        .with(Author::live_posts)
        .with(Author::flagged_comments)
        .order_by(Author::id)
        .all(db)
        .await?;
    let loaded: Vec<&str> = authors[0].recent_posts().iter().map(|p| p.title.as_str()).collect();
    assert_eq!(loaded, ["p3", "p2", "p1"]);
    assert_eq!(authors[0].live_posts().len(), 2);
    assert_eq!(authors[1].recent_posts().len(), 1);
    assert!(authors[1].live_posts().is_empty());
    assert_eq!(authors[0].flagged_comments().len(), 2);
    assert!(authors[1].flagged_comments().is_empty());

    // Join: the scope is part of the join's `ON`, so a left join keeps the author.
    let joined: Vec<String> = Author::query()
        .join(Author::live_posts)
        .select(Post::title)
        .order_by(Post::id)
        .all(db)
        .await?;
    assert_eq!(joined, ["p1", "p3"]);
    let left: Vec<(String, Option<String>)> = Author::query()
        .left_join(Author::live_posts)
        .select((Author::name, Post::title))
        .order_by((Author::id, Post::id))
        .all(db)
        .await?;
    assert_eq!(
        left,
        [
            ("Ann".to_owned(), Some("p1".to_owned())),
            ("Ann".to_owned(), Some("p3".to_owned())),
            ("Bob".to_owned(), None)
        ]
    );

    // `exists` / `missing` / `any` follow the scope.
    let who = |authors: Vec<Author>| authors.into_iter().map(|a| a.name).collect::<Vec<_>>();
    let by = |cond| Author::query().filter(cond).order_by(Author::id);
    assert_eq!(who(by(Author::live_posts.exists()).all(db).await?), ["Ann"]);
    assert_eq!(who(by(Author::live_posts.missing()).all(db).await?), ["Bob"]);
    assert_eq!(who(by(Author::flagged_comments.any(Comment::body.eq("c3"))).all(db).await?), ["Ann"]);
    assert_eq!(who(by(Author::live_comments.any(Comment::body.eq("c3"))).all(db).await?), Vec::<String>::new());
    let _ = &s.bob;
    Ok(())
}

#[tokio::test]
async fn scopes_sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    scope_checks(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn scopes_postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("s1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    scope_checks(&db, Dialect::Postgres).await?;
    for table in TABLES {
        raw::execute(&format!("DROP TABLE {table}")).run(&db).await?;
    }
    Ok(())
}
