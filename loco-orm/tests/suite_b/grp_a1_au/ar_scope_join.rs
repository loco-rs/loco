//! Unit AR (D1337, D1338): a `default_scope` that joins (Rails `default_scope { joins(..).where(..) }`)
//! and joining to a model that has one. SQL per dialect, rows on SQLite and Postgres (the
//! Postgres run needs `ORM_PG_URL`). `docs/guide/querying.md` §355 is `guide_scope_join`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "sj_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
}

/// `default_scope { joins(:author).where(authors: { active: true }) }`: the posts of active authors.
#[model(table_name = "sj_posts", default_scope = |q| q.joins(Post::author).filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

/// The same table with the scope also on a record's own writes (`all_queries: true`).
#[model(table_name = "sj_posts", default_scope_all_queries = |q| q.joins(Entry::author).filter(Author::active.eq(true)))]
#[belongs_to(author: Author)]
pub struct Entry {
    pub id: Id<Entry>,
    pub author_id: Id<Author>,
    pub title: String,
}

/// A named function scope that joins: it returns the joined query and the model takes it as is.
fn with_live_author(q: Query<Memo>) -> Query<Memo, impl Sized> {
    q.joins(Memo::author).filter(Author::active.eq(true))
}

#[model(table_name = "sj_posts", default_scope = with_live_author)]
#[belongs_to(author: Author)]
pub struct Memo {
    pub id: Id<Memo>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "sj_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn take(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE sj_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, active BOOLEAN NOT NULL)",
    "CREATE TABLE sj_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE sj_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS sj_comments",
    "DROP TABLE IF EXISTS sj_posts",
    "DROP TABLE IF EXISTS sj_authors",
    "CREATE TABLE sj_authors (id bigserial PRIMARY KEY, name text NOT NULL, active boolean NOT NULL)",
    "CREATE TABLE sj_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
    "CREATE TABLE sj_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL, body text NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "ann")
        .set(Author::active, true)
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "bob")
        .set(Author::active, false)
        .create()
        .on(db)
        .await?;
    let one = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "one")
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "two")
        .create()
        .on(db)
        .await?;
    let three = Post::new()
        .set(Post::author_id, bob.id)
        .set(Post::title, "three")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, one.id)
        .set(Comment::body, "a")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, three.id)
        .set(Comment::body, "b")
        .create()
        .on(db)
        .await?;
    let seen = capture(db);
    // Each dialect spells placeholders its own way; the expectations below are written with `?`.
    let pg = db.dialect() == Dialect::Postgres;
    let fit = |sql: &str| -> String {
        if !pg {
            return sql.to_owned();
        }
        let mut n = 0;
        sql.chars()
            .map(|c| {
                if c == '?' {
                    n += 1;
                    format!("${n}")
                } else {
                    c.to_string()
                }
            })
            .collect()
    };
    let last = |seen: &Arc<Mutex<Vec<String>>>| take(seen).pop().unwrap_or_default();

    const POST: &str = r#""sj_posts"."id", "sj_posts"."author_id", "sj_posts"."title""#;
    const JOIN_AUTHOR: &str =
        r#"INNER JOIN "sj_authors" ON "sj_authors"."id" = "sj_posts"."author_id""#;

    // (a) Reads: the scope's join and condition are on every query, `unscoped` has neither.
    assert_eq!(Post::query().count().on(db).await?, 2);
    assert_eq!(
        last(&seen),
        fit(&format!(
            r#"SELECT COUNT(*) FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active" = ?"#
        ))
    );
    assert_eq!(Post::unscoped().count().on(db).await?, 3);
    assert_eq!(last(&seen), r#"SELECT COUNT(*) FROM "sj_posts""#);
    assert!(Post::query().exists().on(db).await?);
    assert!(last(&seen).contains(&format!(
        r#"FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active""#
    )));
    let titles: Vec<String> = Post::query()
        .order(Post::id)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(titles, ["one", "two"]);
    assert_eq!(
        last(&seen),
        fit(&format!(
            r#"SELECT {POST} FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active" = ? ORDER BY "sj_posts"."id" ASC"#
        ))
    );
    assert_eq!(Post::query().find(*one.id.get()).on(db).await?.title, "one");
    assert!(matches!(
        Post::query().find(*three.id.get()).on(db).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(
        Post::unscoped().find(*three.id.get()).on(db).await?.title,
        "three"
    );
    take(&seen);

    // (a) Writes: a joined scope is a key subselect (delete_all) or an UPDATE .. FROM (update_all).
    let tx = db.begin().await?;
    assert_eq!(
        Post::query()
            .change()
            .set(Post::title, "x")
            .update_all()
            .on(&tx)
            .await?,
        2
    );
    let update = last(&seen);
    assert!(update.starts_with(r#"UPDATE "sj_posts" "#), "{update}");
    assert!(
        update.contains(&format!(
            r#"FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active" = "#
        )),
        "{update}"
    );
    assert_eq!(Post::query().delete_all().on(&tx).await?, 2);
    assert_eq!(
        last(&seen),
        fit(&format!(
            r#"DELETE FROM "sj_posts" WHERE "sj_posts"."id" IN (SELECT "sj_posts"."id" FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active" = ?)"#
        ))
    );
    assert_eq!(
        Post::unscoped().count().on(&tx).await?,
        1,
        "bob's post is outside the scope and survives"
    );
    tx.rollback().await?;
    // A DISTINCT query cannot be rewritten into a subselect: it is refused, not guessed at.
    assert!(matches!(
        Post::query().distinct().delete_all().on(db).await,
        Err(Error::Unsupported { .. })
    ));
    take(&seen);

    // `unscoped` drops the scope's join along with its condition.
    assert_eq!(Post::unscoped().count().on(db).await?, 3);
    take(&seen);

    // A named-function scope that joins behaves the same.
    assert_eq!(Memo::query().count().on(db).await?, 2);
    assert!(last(&seen).contains(r#"INNER JOIN "sj_authors""#));
    assert_eq!(Memo::unscoped().count().on(db).await?, 3);

    // `default_scope_all_queries`: a record's own reload/update/delete carry the scope, as a key subselect.
    let hidden = Entry::unscoped().find(*three.id.get()).on(db).await?;
    take(&seen);
    assert!(matches!(
        hidden.reload().on(db).await,
        Err(Error::NotFound { .. })
    ));
    assert!(last(&seen).contains(r#"INNER JOIN "sj_authors""#));
    assert_eq!(hidden.reload_unscoped().on(db).await?.title, "three");
    assert!(!last(&seen).contains("sj_authors"));
    assert!(matches!(
        hidden
            .clone()
            .change()
            .set(Entry::title, "z")
            .update()
            .on(db)
            .await,
        Err(Error::NotFound { .. })
    ));
    assert!(last(&seen).contains(&format!(
        r#"IN (SELECT "sj_posts"."id" FROM "sj_posts" {JOIN_AUTHOR} WHERE "sj_authors"."active" = "#
    )));
    assert!(matches!(
        hidden.clone().destroy().on(db).await,
        Err(Error::NotFound { .. })
    ));
    take(&seen);
    let shown = Entry::unscoped().find(*one.id.get()).on(db).await?;
    assert_eq!(
        shown
            .change()
            .set(Entry::title, "one!")
            .update()
            .on(db)
            .await?
            .title,
        "one!"
    );
    assert_eq!(
        Post::unscoped().find(*three.id.get()).on(db).await?.title,
        "three"
    );
    raw::execute("UPDATE sj_posts SET title = 'one' WHERE id = 1")
        .run()
        .on(db)
        .await?;
    take(&seen);

    // (b) Joining TO a model that has a default scope: its join and filter land in the join's ON.
    const COMMENT: &str = r#""sj_comments"."id" AS "t0_r0", "sj_comments"."post_id" AS "t0_r1", "sj_comments"."body" AS "t0_r2""#;
    const POST_JOIN: &str = r#""sj_posts" ON "sj_posts"."id" = "sj_comments"."post_id""#;
    const SCOPE_ON: &str = r#"INNER JOIN "sj_authors" ON "sj_authors"."id" = "sj_posts"."author_id" AND "sj_authors"."active" = ?"#;
    assert_eq!(
        Comment::query().joins(Comment::post).count().on(db).await?,
        1
    );
    assert_eq!(
        last(&seen),
        fit(&format!(
            r#"SELECT COUNT(*) FROM "sj_comments" INNER JOIN {POST_JOIN} {SCOPE_ON}"#
        ))
    );
    assert_eq!(
        Comment::query()
            .left_joins(Comment::post)
            .count()
            .on(db)
            .await?,
        1
    );
    assert_eq!(
        last(&seen),
        fit(&format!(
            r#"SELECT COUNT(*) FROM "sj_comments" LEFT OUTER JOIN {POST_JOIN} {SCOPE_ON}"#
        ))
    );
    let eager = Comment::query()
        .eager_load(Comment::post)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        eager
            .iter()
            .map(|c| c.post().title.as_str())
            .collect::<Vec<_>>(),
        ["one"]
    );
    let sql = last(&seen);
    assert!(
        sql.contains(&fit(&format!(r#"LEFT OUTER JOIN {POST_JOIN} {SCOPE_ON}"#))),
        "{sql}"
    );
    assert!(sql.starts_with(&format!(r#"SELECT {COMMENT}, "#)), "{sql}");
    // The same relation with the scope dropped: no authors join, no condition, both comments.
    assert_eq!(
        Comment::query()
            .join_unscoped(Comment::post)
            .count()
            .on(db)
            .await?,
        2
    );
    assert_eq!(
        last(&seen),
        format!(r#"SELECT COUNT(*) FROM "sj_comments" INNER JOIN {POST_JOIN}"#)
    );
    assert_eq!(
        Comment::query()
            .left_join_unscoped(Comment::post)
            .count()
            .on(db)
            .await?,
        2
    );
    assert_eq!(
        last(&seen),
        format!(r#"SELECT COUNT(*) FROM "sj_comments" LEFT OUTER JOIN {POST_JOIN}"#)
    );
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = Comment::query()
            .left_join_unscoped(Comment::post)
            .to_sql(dialect)
            .unwrap();
        assert!(
            sql.contains(r#"LEFT OUTER JOIN "sj_posts""#) && !sql.contains("sj_authors"),
            "{sql}"
        );
        let sql = Comment::query()
            .left_joins(Comment::post)
            .to_sql(dialect)
            .unwrap();
        assert!(sql.contains(r#"INNER JOIN "sj_authors""#), "{sql}");
    }
    // A preload (`includes`) applies the scope too: the comment of a hidden post has no post to load.
    assert!(matches!(
        Comment::query().includes(Comment::post).all().on(db).await,
        Err(Error::NotFound { .. })
    ));
    take(&seen);

    // A scope that joins the table the statement already reads: the scope's join is aliased and its
    // condition keeps naming the outer table (Rails does the same; see the guide).
    assert_eq!(
        Author::query().joins(Author::posts).count().on(db).await?,
        2
    );
    assert!(last(&seen).contains(r#"INNER JOIN "sj_authors" AS "authors_sj_posts""#));
    let with = Author::query()
        .includes(Author::posts)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        with.iter().map(|a| a.posts().len()).collect::<Vec<_>>(),
        [2, 0]
    );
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
        eprintln!("ar_scope_join: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE sj_comments",
        "DROP TABLE sj_posts",
        "DROP TABLE sj_authors",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
