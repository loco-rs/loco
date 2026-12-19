//! `disable_joins` (unit DJ, D231): a `through` relation read one statement per link.
//! SQL snapshots and behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §127 is `guide_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "dj_authors")]
#[has_many(posts: Post)]
#[has_many(sorted_posts: Post, scope = |q| q.order(Post::title.desc()))]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(no_joins_comments: Comment, through = posts, source = comments, disable_joins)]
#[has_many(comments_by_title: Comment, through = sorted_posts, source = comments)]
#[has_many(no_joins_comments_by_title: Comment, through = sorted_posts, source = comments, disable_joins)]
#[has_many(ratings: Rating, through = comments, source = ratings)]
#[has_many(no_joins_ratings: Rating, through = no_joins_comments, source = ratings, disable_joins)]
#[has_many(good_ratings: Rating, through = comments, source = ratings,
    scope = |q| q.filter(Rating::value.gt(5)).order(Rating::id.asc()))]
#[has_many(no_joins_good_ratings: Rating, through = comments, source = ratings, disable_joins,
    scope = |q| q.filter(Rating::value.gt(5)).order(Rating::id.asc()))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "dj_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "dj_comments")]
#[belongs_to(post: Post)]
#[has_many(ratings: Rating)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

#[model(table_name = "dj_ratings")]
#[belongs_to(comment: Comment)]
pub struct Rating {
    pub id: Id<Rating>,
    pub comment_id: Id<Comment>,
    pub value: i32,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE dj_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE dj_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE dj_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, body TEXT NOT NULL)",
    "CREATE TABLE dj_ratings (id INTEGER PRIMARY KEY AUTOINCREMENT, comment_id INTEGER NOT NULL, value INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS dj_ratings",
    "DROP TABLE IF EXISTS dj_comments",
    "DROP TABLE IF EXISTS dj_posts",
    "DROP TABLE IF EXISTS dj_authors",
    "CREATE TABLE dj_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE dj_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
    "CREATE TABLE dj_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL, body text NOT NULL)",
    "CREATE TABLE dj_ratings (id bigserial PRIMARY KEY, comment_id bigint NOT NULL, value integer NOT NULL)",
];

/// The `SELECT` statements `body` sent.
async fn selects<F, Fut, T>(db: &Db, body: F) -> (T, Vec<String>)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db.on_statement(move |event| {
        let sql = event.sql();
        if flag.load(std::sync::atomic::Ordering::SeqCst) && sql.starts_with("SELECT") {
            hook.lock().unwrap().push(sql.to_owned());
        }
    });
    let out = body().await.unwrap();
    on.store(false, std::sync::atomic::Ordering::SeqCst);
    let sql = log.lock().unwrap().clone();
    (out, sql)
}

/// Mary has posts "b" and "a" (comments c1, c2 on "b"; c3 on "a"); c1 has ratings 8 and 9, c3 has 3.
/// Bob has none.
async fn seed(db: &Db, ddl: &[&str]) -> Result<(Author, Author)> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let mary = Author::new()
        .set(Author::name, "mary")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "bob")
        .create()
        .on(db)
        .await?;
    let b = Post::new()
        .set(Post::author_id, mary.id)
        .set(Post::title, "b")
        .create()
        .on(db)
        .await?;
    let a = Post::new()
        .set(Post::author_id, mary.id)
        .set(Post::title, "a")
        .create()
        .on(db)
        .await?;
    let c1 = Comment::new()
        .set(Comment::post_id, b.id)
        .set(Comment::body, "c1")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, b.id)
        .set(Comment::body, "c2")
        .create()
        .on(db)
        .await?;
    let c3 = Comment::new()
        .set(Comment::post_id, a.id)
        .set(Comment::body, "c3")
        .create()
        .on(db)
        .await?;
    Rating::new()
        .set(Rating::comment_id, c1.id)
        .set(Rating::value, 8)
        .create()
        .on(db)
        .await?;
    Rating::new()
        .set(Rating::comment_id, c1.id)
        .set(Rating::value, 9)
        .create()
        .on(db)
        .await?;
    Rating::new()
        .set(Rating::comment_id, c3.id)
        .set(Rating::value, 3)
        .create()
        .on(db)
        .await?;
    Ok((mary, bob))
}

fn bodies(rows: &[Comment]) -> Vec<&str> {
    rows.iter().map(|c| c.body.as_str()).collect()
}

/// The example of the guide page (§127).
async fn guide_page(db: &Db, mary: &Author) -> Result<()> {
    let rows = mary
        .related(Author::no_joins_comments)
        .order(Comment::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(bodies(&rows), ["c1", "c2", "c3"]);
    let n = mary
        .related(Author::no_joins_comments)
        .count()
        .on(db)
        .await?;
    assert_eq!(n, 3);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let (mary, bob) = seed(db, ddl).await?;
    guide_page(db, &mary).await?;
    let key = |sql: &str| sql.replace('"', "");

    // Two statements, no JOIN, the same rows as the joined read.
    let (rows, sql) = selects(db, || async {
        mary.related(Author::no_joins_comments)
            .order(Comment::id.asc())
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(bodies(&rows), ["c1", "c2", "c3"]);
    assert_eq!(sql.len(), 2);
    assert!(sql.iter().all(|s| !s.contains("JOIN")));
    assert_eq!(
        key(&sql[0]),
        "SELECT dj_posts.id FROM dj_posts WHERE dj_posts.author_id = ".to_owned() + &marker(db, 1)
    );
    assert!(key(&sql[1]).starts_with("SELECT dj_comments.id, dj_comments.post_id, dj_comments.body FROM dj_comments WHERE dj_comments.post_id IN ("));
    let (joined, sql) = selects(db, || async {
        mary.related(Author::comments)
            .order(Comment::id.asc())
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(sql.len(), 1);
    assert!(sql[0].contains("JOIN"));
    assert_eq!(bodies(&joined), bodies(&rows));

    // count and pluck-like reads keep two statements.
    let (n, sql) = selects(db, || async {
        mary.related(Author::no_joins_comments).count().on(db).await
    })
    .await;
    assert_eq!((n, sql.len()), (3, 2));

    // No owner rows: one statement, no rows.
    let (none, sql) = selects(db, || async {
        bob.related(Author::no_joins_comments).all().on(db).await
    })
    .await;
    assert!(none.is_empty());
    assert_eq!(sql.len(), 1);

    // A through of a disable_joins through reads one statement per link.
    let (n, sql) = selects(db, || async {
        mary.related(Author::no_joins_ratings).count().on(db).await
    })
    .await;
    assert_eq!((n, sql.len()), (3, 3));

    // The relation's scope filters and orders the last link.
    let (good, sql) = selects(db, || async {
        mary.related(Author::no_joins_good_ratings)
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(good.iter().map(|r| r.value).collect::<Vec<_>>(), [8, 9]);
    assert_eq!(sql.len(), 3);

    // An ordered link before an unordered last one: the rows come in the ids' order, in memory,
    // so the last statement has no ORDER BY and no LIMIT.
    let (rows, sql) = selects(db, || async {
        mary.related(Author::no_joins_comments_by_title)
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(bodies(&rows), ["c1", "c2", "c3"]);
    assert!(!sql.last().unwrap().contains("ORDER BY"));
    let (first, sql) = selects(db, || async {
        mary.related(Author::no_joins_comments_by_title)
            .first()
            .on(db)
            .await
    })
    .await;
    assert_eq!(first.unwrap().body, "c1");
    assert!(!sql.last().unwrap().contains("LIMIT"));
    let (limited, _) = selects(db, || async {
        mary.related(Author::no_joins_comments_by_title)
            .limit(2)
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(bodies(&limited), ["c1", "c2"]);

    // A limit on an ordered chain bounds every terminal, not only the one that reads rows.
    let ordered = || mary.related(Author::no_joins_comments_by_title);
    assert_eq!(ordered().limit(2).count().on(db).await?, 2);
    assert!(ordered().limit(1).exists().on(db).await?);
    let ids = ordered().limit(2).ids().on(db).await?;
    let all = ordered().all().on(db).await?;
    assert_eq!(ids, [all[0].id, all[1].id]);
    let plucked = ordered().select(Comment::id).limit(2).all().on(db).await?;
    assert_eq!(plucked, [all[0].id, all[1].id]);
    let paged = ordered()
        .select(Comment::id)
        .limit(1)
        .offset(1)
        .all()
        .on(db)
        .await?;
    assert_eq!(paged, [all[1].id]);
    let rows = ordered().limit(1).offset(1).all().on(db).await?;
    assert_eq!(rows.iter().map(|c| c.id).collect::<Vec<_>>(), [all[1].id]);

    // Preloading reads one statement per link for every owner.
    let (loaded, sql) = selects(db, || async {
        Author::query()
            .includes(Author::no_joins_comments)
            .order(Author::id.asc())
            .all()
            .on(db)
            .await
    })
    .await;
    assert_eq!(sql.len(), 3);
    assert_eq!(loaded[0].no_joins_comments().len(), 3);
    assert!(loaded[1].no_joins_comments().is_empty());
    Ok(())
}

fn marker(db: &Db, n: usize) -> String {
    match db.dialect() {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    }
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("dj_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE dj_ratings",
        "DROP TABLE dj_comments",
        "DROP TABLE dj_posts",
        "DROP TABLE dj_authors",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
