//! Unit IJ (D195): a relation scope joined under an alias, a relation joined twice, a target
//! the query already joined, and a `has_one` whose nested loads read the picked row only.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §97 is `guide_join_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::atomic::{AtomicUsize, Ordering};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

/// `has_many :posts`, the same posts filtered by title (`welcome_posts`, `draft_posts`), and the
/// newest post as a `has_one`.
#[model(table_name = "ij_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(welcome_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Welcome")))]
#[has_many(draft_posts: Post, foreign_key = author_id, scope = |q| q.filter(Post::title.eq("Draft")))]
#[has_one(recent_post: Post, foreign_key = author_id, scope = |q| q.order(Post::id.desc()))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "ij_posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

/// A comment that counts every row it is decoded from (`Comment.after_initialize`).
#[model(table_name = "ij_comments", callbacks)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

static DECODED: AtomicUsize = AtomicUsize::new(0);

impl Callbacks for Comment {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_initialize(|_| {
            DECODED.fetch_add(1, Ordering::SeqCst);
        });
    }
}

loco_orm::alias!(pub Drafts = Post as "drafts");

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ij_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ij_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, \
     title TEXT NOT NULL)",
    "CREATE TABLE ij_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, \
     body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ij_comments",
    "DROP TABLE IF EXISTS ij_posts",
    "DROP TABLE IF EXISTS ij_authors",
    "CREATE TABLE ij_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ij_posts (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE ij_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL, \
     body text NOT NULL)",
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

fn both(text: &[String; 2], expected: &str) {
    assert!(
        text[0] == expected && text[1] == expected,
        "sqlite:   {}\npostgres: {}",
        text[0],
        text[1]
    );
}

#[test]
fn a_scoped_relation_under_an_alias_names_the_alias() {
    // `Author.joins(:welcome_posts, :draft_posts)`: the second read of the posts is `drafts`,
    // and the relation's own condition is in its `ON`, over the alias.
    let text = sql(|d| {
        Author::query()
            .joins(Author::welcome_posts)
            .join_alias::<Drafts, _, _>(Author::draft_posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id" AND "ij_posts"."title" = 'Welcome' INNER JOIN "ij_posts" AS "drafts" ON "drafts"."author_id" = "ij_authors"."id" AND "drafts"."title" = 'Draft'"#,
    );
}

#[test]
fn a_relation_joined_twice_is_one_join() {
    // `Author.joins(:posts).left_outer_joins(:posts)`: the association is joined once, as the
    // inner join it was first.
    let text = sql(|d| {
        Author::query()
            .joins(Author::posts)
            .left_joins(Author::posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id""#,
    );
}

#[test]
fn a_target_the_query_already_joined_is_read_under_an_alias() {
    // `Author.joins(:posts, :welcome_posts)`: the second read of `ij_posts` is `welcome_posts_ij_authors`.
    let text = sql(|d| {
        Author::query()
            .joins(Author::posts)
            .joins(Author::welcome_posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id" INNER JOIN "ij_posts" AS "welcome_posts_ij_authors" ON "welcome_posts_ij_authors"."author_id" = "ij_authors"."id" AND "welcome_posts_ij_authors"."title" = 'Welcome'"#,
    );
}

#[test]
fn an_inner_join_over_a_left_join_of_the_same_relation_makes_it_inner() {
    // `Author.left_outer_joins(:posts).joins(:posts)`: Rails merges the two, the inner one wins,
    // whichever came first.
    let text = sql(|d| {
        Author::query()
            .left_joins(Author::posts)
            .joins(Author::posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id""#,
    );
    let text = sql(|d| {
        Author::query()
            .joins(Author::posts)
            .left_joins(Author::posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id""#,
    );
}

#[test]
fn a_relation_joined_under_an_alias_is_found_again_by_its_condition() {
    // `joins(:posts, :welcome_posts, :welcome_posts)`: the third call finds `welcome_posts_ij_authors`.
    let text = sql(|d| {
        Author::query()
            .joins(Author::posts)
            .joins(Author::welcome_posts)
            .joins(Author::welcome_posts)
            .select(Author::id)
            .to_sql_inline(d)
    });
    both(
        &text,
        r#"SELECT "ij_authors"."id" FROM "ij_authors" INNER JOIN "ij_posts" ON "ij_posts"."author_id" = "ij_authors"."id" INNER JOIN "ij_posts" AS "welcome_posts_ij_authors" ON "welcome_posts_ij_authors"."author_id" = "ij_authors"."id" AND "welcome_posts_ij_authors"."title" = 'Welcome'"#,
    );
}

/// Ann wrote "Welcome" (1 comment) and then "Draft" (2 comments); Bob wrote nothing.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(db)
        .await?;
    let welcome = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "Welcome")
        .create()
        .on(db)
        .await?;
    let draft = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "Draft")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, welcome.id)
        .set(Comment::body, "old")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, draft.id)
        .set(Comment::body, "new 1")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, draft.id)
        .set(Comment::body, "new 2")
        .create()
        .on(db)
        .await?;
    Ok(())
}

async fn guide_join_page(db: &Db) -> Result<()> {
    // Both filtered relations are read: Ann has both posts, Bob neither.
    let authors = Author::query()
        .joins(Author::welcome_posts)
        .join_alias::<Drafts, _, _>(Author::draft_posts)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors.len(), 1);
    assert_eq!(authors[0].name, "Ann");

    // A relation joined twice is one join: the row count is one join's.
    let joined = Author::query()
        .joins(Author::posts)
        .left_joins(Author::posts)
        .count()
        .on(db)
        .await?;
    assert_eq!(joined, 2);

    // A target already joined is read again under an alias: Ann's two posts, each matched
    // with her welcome post.
    let pairs = Author::query()
        .joins(Author::posts)
        .joins(Author::welcome_posts)
        .count()
        .on(db)
        .await?;
    assert_eq!(pairs, 2);

    // `eager_load` of a relation the query already joined reuses that join (Rails keeps the
    // inner join): Bob, with no post, is not in the result.
    let eager = Author::query()
        .joins(Author::posts)
        .eager_load(Author::posts)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(eager.len(), 1);
    assert_eq!(eager[0].posts().len(), 2);

    // A `has_one` picks one row per owner, and its nested loads read that row only: Ann's
    // newest post is "Draft" and only its two comments are decoded, not "Welcome"'s.
    DECODED.store(0, Ordering::SeqCst);
    let loaded = Author::query()
        .includes(Author::recent_post.includes(Post::comments))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let recent_of_ann = loaded[0].recent_post();
    let recent = recent_of_ann.as_ref().expect("Ann has posts");
    assert_eq!(recent.title, "Draft");
    assert_eq!(recent.comments().len(), 2);
    assert!(loaded[1].recent_post().is_none());
    assert_eq!(DECODED.load(Ordering::SeqCst), 2);
    Ok(())
}

/// One test for both databases: the decode counter is shared, so the runs are not concurrent.
#[tokio::test]
async fn sqlite_then_postgres() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_join_page(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ij_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_join_page(&db).await?;
    for statement in [
        "DROP TABLE ij_comments",
        "DROP TABLE ij_posts",
        "DROP TABLE ij_authors",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
