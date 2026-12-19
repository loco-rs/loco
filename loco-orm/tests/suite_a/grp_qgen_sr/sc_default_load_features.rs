//! Unit SC (D246): a model's default load list (`#[model(default_load = [rel, ..])]`, Rails
//! `default_scope { includes(..) }`) and a default scope that joins (`requery`). SQL snapshots
//! for SQLite and Postgres; the behaviour runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §134 is `guide_sc_page`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::__private::requery;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Clause;
use loco_orm::Dialect;

/// `has_many :comments`, `default_scope { includes(:comments) }`.
#[model(table_name = "sc_posts", default_load = [comments])]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "sc_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

fn with_approved_comments(q: Query<LivePost>) -> Query<LivePost> {
    // `joins(:comments).where(comments: { body: "ok" })`: a default scope may join; the joined
    // table is read by the scope only, so the query keeps the type of the model.
    requery(q.joins(LivePost::comments).filter(Comment::body.eq("ok")))
}

/// `default_scope { joins(:comments).where(comments: { body: "ok" }) }` over the same table.
#[model(table_name = "sc_posts", default_scope = with_approved_comments)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct LivePost {
    pub id: Id<LivePost>,
    pub title: String,
}

/// `APPLIED` is process-wide and tests run in parallel threads: every test that reads it holds
/// this lock for its whole body.
static COUNTER_LOCK: scratch::Serial =
    scratch::Serial::new("sc_default_load_features_COUNTER_LOCK");

static APPLIED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn counting(q: Query<Note>) -> Query<Note> {
    let n = APPLIED.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    q.filter(Note::id.eq(Id::new(i64::try_from(n).unwrap())))
}

/// `Comment` whose default scope counts how often it is applied.
#[model(table_name = "sc_comments", default_scope = counting)]
pub struct Note {
    pub id: Id<Note>,
    pub post_id: Id<NotedPost>,
    pub body: String,
}

#[model(table_name = "sc_posts")]
#[has_many(notes: Note, foreign_key = post_id)]
pub struct NotedPost {
    pub id: Id<NotedPost>,
    pub title: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE sc_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE sc_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS sc_comments",
    "DROP TABLE IF EXISTS sc_posts",
    "CREATE TABLE sc_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE sc_comments (id bigserial PRIMARY KEY, post_id bigint NOT NULL, body text NOT NULL)",
];

#[test]
fn a_default_scope_that_joins_renders_the_join_and_its_condition() {
    for (dialect, expected) in [
        (
            Dialect::Sqlite,
            r#" INNER JOIN "sc_comments" ON "sc_comments"."post_id" = "sc_posts"."id" WHERE "sc_comments"."body" = ?"#,
        ),
        (
            Dialect::Postgres,
            r#" INNER JOIN "sc_comments" ON "sc_comments"."post_id" = "sc_posts"."id" WHERE "sc_comments"."body" = $1"#,
        ),
    ] {
        let sql = LivePost::query().to_sql(dialect).unwrap();
        assert!(sql.contains(expected), "{dialect:?}: {sql}");
        // `unscoped` reads past the whole default scope, the join included.
        let plain = LivePost::unscoped().to_sql(dialect).unwrap();
        assert!(!plain.contains("INNER JOIN"), "{dialect:?}: {plain}");
    }
}

#[test]
fn a_default_scope_is_applied_once_per_read_and_comes_before_the_owner_key() {
    use std::sync::atomic::Ordering;
    let _guard = COUNTER_LOCK.blocking_lock();
    APPLIED.store(0, Ordering::SeqCst);
    let owner = NotedPost {
        id: Id::new(7),
        title: String::new(),
    };
    for (n, dialect) in [(1, Dialect::Sqlite), (2, Dialect::Postgres)] {
        let sql = owner.related(NotedPost::notes).to_sql(dialect).unwrap();
        let applied = APPLIED.load(Ordering::SeqCst);
        assert_eq!(applied, n, "{dialect:?}: {sql}");
        // Rails: the target's default scope, then the owner's key.
        let (scope, key) = (
            sql.find("\"id\" =").unwrap(),
            sql.find("\"post_id\" =").unwrap(),
        );
        assert!(scope < key, "{dialect:?}: {sql}");
    }
}

/// The same rule for a read from a create shape and for a preload, which build their statements
/// by other paths than `related(&record)` (D246).
#[tokio::test]
#[allow(clippy::await_holding_lock)]
async fn a_default_scope_is_applied_once_for_a_create_shape_and_a_preload() -> Result<()> {
    use std::sync::atomic::Ordering;
    let _guard = COUNTER_LOCK.lock().await;
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    let owner = NotedPost::new()
        .set(NotedPost::title, "t")
        .create()
        .on(&db)
        .await?;
    APPLIED.store(0, Ordering::SeqCst);
    NotedPost::new()
        .set(NotedPost::id, owner.id)
        .set(NotedPost::title, "t")
        .related(NotedPost::notes)
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        APPLIED.load(Ordering::SeqCst),
        1,
        "related from a create shape"
    );
    APPLIED.store(0, Ordering::SeqCst);
    NotedPost::query()
        .includes(NotedPost::notes)
        .all()
        .on(&db)
        .await?;
    assert_eq!(APPLIED.load(Ordering::SeqCst), 1, "a preload");
    Ok(())
}

#[test]
fn a_default_load_list_does_not_change_the_statement() {
    // The relation is loaded by a second statement, so the select itself is the plain one.
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(
            Post::query().to_sql(dialect).unwrap(),
            Post::query().unscope_loads().to_sql(dialect).unwrap()
        );
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let first = Post::new()
        .set(Post::title, "first")
        .create()
        .on(db)
        .await?;
    let second = Post::new()
        .set(Post::title, "second")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, first.id)
        .set(Comment::body, "ok")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, first.id)
        .set(Comment::body, "no")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, second.id)
        .set(Comment::body, "no")
        .create()
        .on(db)
        .await?;

    // The default load list: the rows come back with the comments already read.
    let loaded = Post::query().order(Post::id.asc()).all().on(db).await?;
    let counts: Vec<usize> = loaded.iter().map(|p| p.comments().len()).collect();
    assert_eq!(counts, vec![2, 1]);
    let filtered = Post::filter(Post::title.eq("second"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(filtered.comments().len(), 1);
    let found = Post::query().find(second.id).on(db).await?;
    assert_eq!(found.comments().len(), 1);

    // `unscope(Clause::..)` takes a clause off, never the load list: the accessor is still there.
    let unscoped_where = Post::query()
        .unscope(Clause::Where)
        .order(Post::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(unscoped_where[0].comments().len(), 2);
    // `Model::all` starts from the plain query: plain rows, no accessor.
    let plain_all: Vec<Post> = Post::all().on(db).await?;
    assert_eq!(plain_all.len(), 2);

    // `unscoped` and `unscope_loads` read the rows alone.
    let plain: Vec<Post> = Post::unscoped().order(Post::id.asc()).all().on(db).await?;
    assert_eq!(plain.len(), 2);
    let bare: Vec<Post> = Post::query()
        .unscope_loads()
        .order(Post::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(bare.len(), 2);

    // A default scope that joins: only the posts with an approved comment, written through too.
    assert_eq!(LivePost::query().count().on(db).await?, 1);
    assert_eq!(LivePost::unscoped().count().on(db).await?, 2);
    let titles: Vec<String> = LivePost::query()
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(titles, vec!["first".to_owned()]);
    LivePost::query().delete_all().on(db).await?;
    assert_eq!(LivePost::unscoped().count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn guide_sc_page() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sc_default_load_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE sc_comments").run().on(&db).await?;
    raw::execute("DROP TABLE sc_posts").run().on(&db).await?;
    Ok(())
}
