//! `inverse_of`: rows loaded through a relation carry the row they were
//! loaded through in the other side's slot, with no statement of their own. SQL snapshots
//! for SQLite and Postgres; the behaviour runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §48 is `guide_inverse_of`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::Dialect;
use loco_orm::{has_inverse, inverse_of, raw, RelationInfo, StatementEvent};

#[model(table_name = "i1_posts")]
#[has_many(comments: Comment, inverse_of = post)]
#[has_one(profile: Profile, inverse_of = post)]
#[has_many(plain: Comment, inverse_of = false)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "i1_comments")]
#[belongs_to(post: Post, inverse_of = comments)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

#[model(table_name = "i1_profiles")]
#[belongs_to(post: Post, inverse_of = profile)]
pub struct Profile {
    pub id: Id<Profile>,
    pub post_id: Id<Post>,
    pub bio: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE i1_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE i1_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES i1_posts(id), body TEXT NOT NULL)",
    "CREATE TABLE i1_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES i1_posts(id), bio TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS i1_profiles",
    "DROP TABLE IF EXISTS i1_comments",
    "DROP TABLE IF EXISTS i1_posts",
    "CREATE TABLE i1_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE i1_comments (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES i1_posts(id), body text NOT NULL)",
    "CREATE TABLE i1_profiles (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES i1_posts(id), bio text NOT NULL)",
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

#[test]
fn declaring_inverse_of_changes_no_sql() {
    // The inverse is read from memory: the statements are the ones of a plain `includes`.
    snap(
        "belongs_to join with inverse",
        |d| {
            Comment::query()
                .joins(Comment::post)
                .select(Comment::id)
                .to_sql(d)
        },
        r#"SELECT "i1_comments"."id" FROM "i1_comments" INNER JOIN "i1_posts" ON "i1_posts"."id" = "i1_comments"."post_id""#,
        r#"SELECT "i1_comments"."id" FROM "i1_comments" INNER JOIN "i1_posts" ON "i1_posts"."id" = "i1_comments"."post_id""#,
    );
}

#[test]
fn introspection() {
    assert!(has_inverse(Post::comments));
    assert!(has_inverse(Comment::post));
    assert!(!has_inverse(Post::plain));
    assert_eq!(
        inverse_of(Post::comments),
        Some(RelationInfo::describe(Comment::post))
    );
    assert_eq!(inverse_of(Post::plain), None);
    let back = inverse_of(Comment::post).unwrap();
    assert_eq!(
        (back.kind, back.name, back.model),
        ("has_many", "comments", "Post")
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let first = Post::new()
        .set(Post::title, "First")
        .create()
        .on(db)
        .await?;
    let second = Post::new()
        .set(Post::title, "Second")
        .create()
        .on(db)
        .await?;
    for (post, body) in [(first.id, "a"), (first.id, "b"), (second.id, "c")] {
        Comment::new()
            .set(Comment::post_id, post)
            .set(Comment::body, body)
            .create()
            .on(db)
            .await?;
    }
    Profile::new()
        .set(Profile::post_id, first.id)
        .set(Profile::bio, "about first")
        .create()
        .on(db)
        .await?;
    Ok(())
}

/// The statements `f` sends.
async fn counted<F, T>(db: &Db, f: F) -> Result<(T, Vec<String>)>
where
    F: AsyncFnOnce() -> Result<T>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |event: &StatementEvent<'_>| {
        if !event.is_transaction_control() {
            sink.lock().unwrap().push(event.sql().to_string());
        }
    });
    let value = f().await?;
    let sent = std::mem::take(&mut *seen.lock().unwrap());
    Ok((value, sent))
}

/// The page of docs/guide/querying.md §48, verbatim in spirit: comments read their post
/// back without asking for it.
async fn guide_inverse_of(db: &Db) -> Result<()> {
    let posts = Post::query()
        .includes(Post::comments)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    for post in &posts {
        for comment in post.comments() {
            assert_eq!(comment.post().title, post.title);
        }
    }
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_inverse_of(db).await?;

    // has_many -> belongs_to: one statement for the posts, one for the comments, none for
    // the `post` of each comment.
    let (posts, statements) = counted(db, async || {
        Post::query()
            .includes(Post::comments)
            .order(Post::id)
            .all()
            .on(db)
            .await
    })
    .await?;
    // Exactly the two statements of a plain `includes`: the post of each comment is not asked for.
    let marks = if db.dialect() == Dialect::Postgres {
        "($1, $2)"
    } else {
        "(?, ?)"
    };
    assert_eq!(
        statements,
        [
            r#"SELECT "i1_posts"."id", "i1_posts"."title" FROM "i1_posts" ORDER BY "i1_posts"."id" ASC"#.to_string(),
            format!(
                r#"SELECT "i1_comments"."id", "i1_comments"."post_id", "i1_comments"."body" FROM "i1_comments" WHERE "i1_comments"."post_id" IN {marks}"#
            ),
        ]
    );
    assert_eq!(posts.len(), 2);
    assert_eq!(posts[0].comments().len(), 2);
    assert_eq!(posts[1].comments().len(), 1);
    assert_eq!(posts[0].comments()[1].post().id, posts[0].id);
    assert_eq!(posts[1].comments()[0].post().title, "Second");

    // has_one -> belongs_to.
    let (posts, statements) = counted(db, async || {
        Post::query()
            .includes(Post::profile)
            .order(Post::id)
            .all()
            .on(db)
            .await
    })
    .await?;
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert_eq!(posts[0].profile().as_ref().unwrap().post().id, posts[0].id);
    assert!(posts[1].profile().is_none());

    // belongs_to -> has_one: the post read through a profile carries that profile.
    let (profiles, statements) = counted(db, async || {
        Profile::query().includes(Profile::post).all().on(db).await
    })
    .await?;
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert_eq!(
        profiles[0].post().profile().as_ref().unwrap().bio,
        "about first"
    );

    // belongs_to -> has_many is declarative only: nothing is filled in (Rails'
    // `has_many_inversing` is off by default), and the posts carry no `comments`.
    let (comments, statements) = counted(db, async || {
        Comment::query()
            .includes(Comment::post)
            .order(Comment::id)
            .all()
            .on(db)
            .await
    })
    .await?;
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert_eq!(comments[2].post().title, "Second");

    // A relation without `inverse_of` fills no slot.
    let posts = Post::query()
        .includes(Post::plain)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(posts[0].plain().len(), 2);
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
        eprintln!("i1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE i1_profiles",
        "DROP TABLE i1_comments",
        "DROP TABLE i1_posts",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
