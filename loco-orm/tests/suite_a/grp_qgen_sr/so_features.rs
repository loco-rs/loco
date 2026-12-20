//! Unit SO (D215): soft delete (§6.7). `#[soft_delete] deleted_at: Option<Timestamp>` makes
//! every query add `deleted_at IS NULL` (find, query, join, preload, exists/any, count,
//! `update_all`, association load), `delete` and `delete_all` set the marker and
//! `updated_at` in one UPDATE, and `restore`, `force_destroy`, `force_delete_all`,
//! `with_deleted`, `only_deleted` undo or bypass it. Each statement is snapshotted for
//! SQLite and Postgres through `on_statement`; behaviour is reloaded from the database.
//! SQLite always, Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §115 is
//! `guide_soft_delete`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Clock, ConnectOptions, Dialect};

/// The sorted titles of the posts a loaded author carries.
macro_rules! posts_of {
    ($a:expr) => {{
        let mut v: Vec<String> = $a.posts().iter().map(|p| p.title.clone()).collect();
        v.sort();
        v
    }};
}

/// The sorted bodies of the notes a loaded author carries.
macro_rules! notes_of {
    ($a:expr) => {{
        let mut v: Vec<String> = $a.notes().iter().map(|n| n.body.clone()).collect();
        v.sort();
        v
    }};
}

/// A clock a test moves: seconds since the epoch.
#[derive(Clone)]
struct Moving(Arc<AtomicI64>);

impl Clock for Moving {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(self.0.load(Ordering::SeqCst), 0).unwrap()
    }
}

const fn at(seconds: i64) -> Timestamp {
    Timestamp::from_timestamp(seconds, 0).unwrap()
}

const T0: i64 = 1_767_225_600; // 2026-01-01T00:00:00Z
const T1: i64 = T0 + 3600;
const T2: i64 = T0 + 7200;

#[model(table_name = "so_authors")]
#[has_many(posts: Post, dependent = delete)]
#[has_many(notes: Note, through = posts, source = notes)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "so_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, dependent = delete)]
#[has_many(notes: Note, dependent = delete_all)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A plain model: a dependent of a post.
#[model(table_name = "so_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// A soft-deleted dependent of a post (`delete_all`).
#[model(table_name = "so_notes")]
#[belongs_to(post: Post)]
pub struct Note {
    pub id: Id<Note>,
    pub post_id: Id<Post>,
    pub body: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

static SERIAL: scratch::Serial = scratch::Serial::new("so_features_SERIAL");
static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(event: impl Into<String>) {
    HISTORY.lock().unwrap().push(event.into());
}

fn history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().unwrap())
}

#[model(table_name = "so_tallies")]
#[has_many(docs: Doc)]
pub struct Tally {
    pub id: Id<Tally>,
    #[column(default)]
    pub docs_count: i32,
}

/// A soft-delete model with hooks and a counter cache.
#[model(table_name = "so_docs", callbacks)]
#[belongs_to(tally: Tally, counter_cache = docs_count)]
pub struct Doc {
    pub id: Id<Doc>,
    pub tally_id: Id<Tally>,
    pub title: String,
    pub weight: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Doc {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        let _ = changes;
        log("before_update");
        Ok(())
    }

    fn before_destroy(&self) -> Result<()> {
        log("before_destroy");
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        log(format!("after_write:{op:?}"));
        Ok(())
    }
}

/// `dependent = nullify` on a soft child, `dependent = restrict` on another.
#[model(table_name = "so_pens")]
#[has_many(inks: Ink, dependent = nullify)]
#[has_many(caps: Cap, dependent = restrict)]
pub struct Pen {
    pub id: Id<Pen>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "so_inks")]
#[belongs_to(pen: Pen)]
pub struct Ink {
    pub id: Id<Ink>,
    pub pen_id: Option<Id<Pen>>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "so_caps")]
#[belongs_to(pen: Pen)]
pub struct Cap {
    pub id: Id<Cap>,
    pub pen_id: Id<Pen>,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn mine(q: Query<Memo>) -> Query<Memo> {
    q.filter(Memo::owner.eq("me"))
}

/// A soft-delete model with a default scope.
#[model(table_name = "so_memos", default_scope = mine)]
pub struct Memo {
    pub id: Id<Memo>,
    pub owner: String,
    pub body: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

const SQLITE_DDL: &[&str] = &[
    "CREATE TABLE so_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     deleted_at TEXT)",
    "CREATE TABLE so_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     author_id INTEGER NOT NULL REFERENCES so_authors(id), title TEXT NOT NULL, \
     deleted_at TEXT, lock_version INTEGER NOT NULL DEFAULT 0, \
     created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE so_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES so_posts(id), body TEXT NOT NULL)",
    "CREATE TABLE so_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES so_posts(id), body TEXT NOT NULL, deleted_at TEXT)",
    "CREATE TABLE so_memos (id INTEGER PRIMARY KEY AUTOINCREMENT, owner TEXT NOT NULL, \
     body TEXT NOT NULL, deleted_at TEXT)",
    "CREATE TABLE so_tallies (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     docs_count INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE so_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     tally_id INTEGER NOT NULL REFERENCES so_tallies(id), title TEXT NOT NULL, weight INTEGER NOT NULL, \
     deleted_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE so_pens (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     deleted_at TEXT)",
    "CREATE TABLE so_inks (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     pen_id INTEGER REFERENCES so_pens(id), deleted_at TEXT)",
    "CREATE TABLE so_caps (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     pen_id INTEGER NOT NULL REFERENCES so_pens(id), deleted_at TEXT)",
    // The unique key that ignores deleted rows is a partial index (§10.3).
    "CREATE UNIQUE INDEX so_posts_title_live ON so_posts (title) WHERE deleted_at IS NULL",
];

const POSTGRES_DDL: &[&str] = &[
    "DROP TABLE IF EXISTS so_caps",
    "DROP TABLE IF EXISTS so_inks",
    "DROP TABLE IF EXISTS so_pens",
    "DROP TABLE IF EXISTS so_docs",
    "DROP TABLE IF EXISTS so_tallies",
    "DROP TABLE IF EXISTS so_notes",
    "DROP TABLE IF EXISTS so_comments",
    "DROP TABLE IF EXISTS so_posts",
    "DROP TABLE IF EXISTS so_authors",
    "DROP TABLE IF EXISTS so_memos",
    "CREATE TABLE so_authors (id bigserial PRIMARY KEY, name text NOT NULL, \
     deleted_at timestamptz)",
    "CREATE TABLE so_posts (id bigserial PRIMARY KEY, \
     author_id bigint NOT NULL REFERENCES so_authors(id), title text NOT NULL, \
     deleted_at timestamptz, lock_version integer NOT NULL DEFAULT 0, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE so_comments (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES so_posts(id), body text NOT NULL)",
    "CREATE TABLE so_notes (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES so_posts(id), body text NOT NULL, \
     deleted_at timestamptz)",
    "CREATE TABLE so_memos (id bigserial PRIMARY KEY, owner text NOT NULL, \
     body text NOT NULL, deleted_at timestamptz)",
    "CREATE TABLE so_tallies (id bigserial PRIMARY KEY, docs_count integer NOT NULL DEFAULT 0)",
    "CREATE TABLE so_docs (id bigserial PRIMARY KEY, \
     tally_id bigint NOT NULL REFERENCES so_tallies(id), title text NOT NULL, weight integer NOT NULL, \
     deleted_at timestamptz, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE so_pens (id bigserial PRIMARY KEY, name text NOT NULL, deleted_at timestamptz)",
    "CREATE TABLE so_inks (id bigserial PRIMARY KEY, pen_id bigint REFERENCES so_pens(id), \
     deleted_at timestamptz)",
    "CREATE TABLE so_caps (id bigserial PRIMARY KEY, \
     pen_id bigint NOT NULL REFERENCES so_pens(id), deleted_at timestamptz)",
    "CREATE UNIQUE INDEX so_posts_title_live ON so_posts (title) WHERE deleted_at IS NULL",
];

type Log = Arc<Mutex<Vec<String>>>;

/// Every statement the database sends from now on.
fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    log
}

/// The statements sent since the last call.
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// The one statement sent since the last call must be `sqlite` or `postgres`.
#[track_caller]
fn sent(db: &Db, log: &Log, sqlite: &str, postgres: &str) {
    let want = if db.dialect() == Dialect::Sqlite {
        sqlite
    } else {
        postgres
    };
    let got = take(log);
    assert_eq!(got, vec![want.to_owned()], "{:?}", db.dialect());
}

async fn connect(url: &str, clock: &Moving) -> Result<Db> {
    Db::connect_with(ConnectOptions::new(url).clock(clock.clone())).await
}

/// Two authors, three posts, comments and notes; `Cara`'s post is soft-deleted from the start.
struct World {
    ann: Author,
    ben: Author,
    first: Post,
    second: Post,
    third: Post,
}

async fn seed(db: &Db, ddl: &[&str], clock: &Moving) -> Result<World> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    clock.0.store(T0, Ordering::SeqCst);
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let ben = Author::new()
        .set(Author::name, "Ben")
        .create()
        .on(db)
        .await?;
    let first = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "First")
        .create()
        .on(db)
        .await?;
    let second = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "Second")
        .create()
        .on(db)
        .await?;
    let third = Post::new()
        .set(Post::author_id, ben.id)
        .set(Post::title, "Third")
        .create()
        .on(db)
        .await?;
    for (post, body) in [(first.id, "nice"), (first.id, "great"), (third.id, "meh")] {
        Comment::new()
            .set(Comment::post_id, post)
            .set(Comment::body, body)
            .create()
            .on(db)
            .await?;
    }
    for (post, body) in [(first.id, "n1"), (first.id, "n2"), (second.id, "n3")] {
        Note::new()
            .set(Note::post_id, post)
            .set(Note::body, body)
            .create()
            .on(db)
            .await?;
    }
    Ok(World {
        ann,
        ben,
        first,
        second,
        third,
    })
}

fn titles(posts: &[Post]) -> Vec<&str> {
    posts.iter().map(|p| p.title.as_str()).collect()
}

async fn snapshots(db: &Db, world: &World) -> Result<()> {
    let log = record(db);
    let key = world.first.id;
    // find
    assert_eq!(Post::find(key).on(db).await?.title, "First");
    sent(
        db,
        &log,
        r#"SELECT "so_posts"."id", "so_posts"."author_id", "so_posts"."title", "so_posts"."deleted_at", "so_posts"."lock_version", "so_posts"."created_at", "so_posts"."updated_at" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."id" = ? LIMIT ?"#,
        r#"SELECT "so_posts"."id", "so_posts"."author_id", "so_posts"."title", "so_posts"."deleted_at", "so_posts"."lock_version", "so_posts"."created_at", "so_posts"."updated_at" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."id" = $1 LIMIT $2"#,
    );
    // query, with_deleted, only_deleted (compiled, not run)
    for (name, sqlite, pg) in [
        (
            "query",
            Post::query().select(Post::id).to_sql(Dialect::Sqlite)?,
            Post::query().select(Post::id).to_sql(Dialect::Postgres)?,
        ),
        (
            "with_deleted",
            Post::query()
                .with_deleted()
                .select(Post::id)
                .to_sql(Dialect::Sqlite)?,
            Post::query()
                .with_deleted()
                .select(Post::id)
                .to_sql(Dialect::Postgres)?,
        ),
        (
            "only_deleted",
            Post::query()
                .only_deleted()
                .select(Post::id)
                .to_sql(Dialect::Sqlite)?,
            Post::query()
                .only_deleted()
                .select(Post::id)
                .to_sql(Dialect::Postgres)?,
        ),
    ] {
        let (want_s, want_p) = match name {
            "query" => (
                r#"SELECT "so_posts"."id" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
                r#"SELECT "so_posts"."id" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
            ),
            "with_deleted" => (
                r#"SELECT "so_posts"."id" FROM "so_posts""#,
                r#"SELECT "so_posts"."id" FROM "so_posts""#,
            ),
            _ => (
                r#"SELECT "so_posts"."id" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NOT NULL"#,
                r#"SELECT "so_posts"."id" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NOT NULL"#,
            ),
        };
        assert_eq!((sqlite.as_str(), pg.as_str()), (want_s, want_p), "{name}");
    }
    // join target: the target's filter is in the ON clause
    for (d, want) in [
        (
            Dialect::Sqlite,
            r#"SELECT "so_authors"."id" FROM "so_authors" INNER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
        ),
        (
            Dialect::Postgres,
            r#"SELECT "so_authors"."id" FROM "so_authors" INNER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
        ),
    ] {
        assert_eq!(
            Author::query()
                .joins(Author::posts)
                .select(Author::id)
                .to_sql(d)?,
            want,
            "join {d:?}"
        );
    }
    // exists / any: the subquery filters the target too
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let text = Author::filter(Author::posts.any(Post::title.eq("First")))
            .select(Author::id)
            .to_sql(d)?;
        assert!(
            text.contains(r#""so_posts"."deleted_at" IS NULL"#) && text.contains("EXISTS"),
            "any {d:?}: {text}"
        );
        let text = Author::filter(Author::posts.exists())
            .select(Author::id)
            .to_sql(d)?;
        assert!(
            text.contains(r#""so_posts"."deleted_at" IS NULL"#),
            "exists {d:?}: {text}"
        );
    }
    // preload and association load: the target's filter is in the loading statement
    take(&log);
    let authors = Author::query()
        .includes(Author::posts)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].posts().len(), 2);
    let statements = take(&log);
    assert_eq!(statements.len(), 2, "{statements:?}");
    let marks = if db.dialect() == Dialect::Sqlite {
        "(?, ?)"
    } else {
        "($1, $2)"
    };
    assert_eq!(
        statements[1],
        format!(
            r#"SELECT "so_posts"."id", "so_posts"."author_id", "so_posts"."title", "so_posts"."deleted_at", "so_posts"."lock_version", "so_posts"."created_at", "so_posts"."updated_at" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" IN {marks}"#
        ),
        "{:?}",
        db.dialect()
    );
    Ok(())
}

async fn behaviour_a(db: &Db, world: &World, clock: &Moving) -> Result<()> {
    let log = record(db);
    // -- count, find, query, aggregates see live rows only
    assert_eq!(Post::query().count().on(db).await?, 3);
    sent(
        db,
        &log,
        r#"SELECT COUNT(*) FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
        r#"SELECT COUNT(*) FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
    );

    // -- soft delete: one lock-checked UPDATE of deleted_at, updated_at, lock_version
    clock.0.store(T1, Ordering::SeqCst);
    take(&log);
    world.second.clone().destroy().on(db).await?;
    let statements = take(&log);
    let update = statements
        .iter()
        .find(|s| s.starts_with("UPDATE \"so_posts\""))
        .unwrap_or_else(|| panic!("no soft-delete UPDATE in {statements:?}"));
    let (s_want, p_want) = (
        r#"UPDATE "so_posts" SET "deleted_at" = ?, "updated_at" = ?, "lock_version" = "so_posts"."lock_version" + ? WHERE "so_posts"."id" = ? AND "so_posts"."deleted_at" IS NULL"#,
        r#"UPDATE "so_posts" SET "deleted_at" = $1, "updated_at" = $2, "lock_version" = "so_posts"."lock_version" + $3 WHERE "so_posts"."id" = $4 AND "so_posts"."deleted_at" IS NULL"#,
    );
    assert_eq!(
        update,
        if db.dialect() == Dialect::Sqlite {
            s_want
        } else {
            p_want
        }
    );
    assert!(!statements
        .iter()
        .any(|s| s.starts_with("DELETE FROM \"so_posts\"")));
    // Reload checked: the row is still there, marked at the clock, version up by one.
    let stored = Post::query()
        .with_deleted()
        .filter(Post::id.eq(world.second.id))
        .sole()
        .on(db)
        .await?;
    assert_eq!(stored.deleted_at, Some(at(T1)));
    assert_eq!(stored.updated_at, at(T1));
    assert_eq!(stored.created_at, at(T0));
    assert_eq!(stored.lock_version, 1);
    assert_eq!(Post::query().count().on(db).await?, 2);
    assert_eq!(Post::query().with_deleted().count().on(db).await?, 3);
    assert_eq!(Post::query().only_deleted().count().on(db).await?, 1);
    assert!(matches!(
        Post::find(world.second.id).on(db).await,
        Err(Error::NotFound { .. })
    ));
    // A stale copy cannot soft delete: the lock is checked.
    assert!(matches!(
        world.second.clone().destroy().on(db).await,
        Err(Error::Stale { .. } | Error::NotFound { .. })
    ));
    // `reload` reads the row whatever its marker.
    assert_eq!(world.second.reload().on(db).await?.deleted_at, Some(at(T1)));

    // -- dependents of a soft delete: soft children soft, plain children left alone
    //    (`first` has two comments and two notes).
    clock.0.store(T2, Ordering::SeqCst);
    world.first.clone().destroy().on(db).await?;
    assert_eq!(
        Comment::query().count().on(db).await?,
        3,
        "a soft-deleted post keeps its plain comments"
    );
    assert_eq!(
        Note::query().count().on(db).await?,
        0,
        "every note is marked by now"
    );
    let notes = Note::query()
        .only_deleted()
        .order(Note::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        notes
            .iter()
            .map(|n| (n.body.as_str(), n.deleted_at))
            .collect::<Vec<_>>(),
        vec![
            ("n1", Some(at(T2))),
            ("n2", Some(at(T2))),
            ("n3", Some(at(T1)))
        ],
        "`second`'s note went with it at T1, `first`'s two at T2"
    );

    // -- the partial unique index (§10.3) frees a deleted post's title, and holds a live one's
    let again = Post::new()
        .set(Post::author_id, world.ann.id)
        .set(Post::title, "Second")
        .create()
        .on(db)
        .await?;
    assert_eq!(again.title, "Second");
    assert!(matches!(
        Post::new()
            .set(Post::author_id, world.ann.id)
            .set(Post::title, "Second")
            .create()
            .on(db)
            .await,
        Err(Error::UniqueViolation(_))
    ));
    again.force_destroy().on(db).await?;
    assert_eq!(
        Post::query()
            .only_deleted()
            .filter(Post::title.eq("Second"))
            .count()
            .on(db)
            .await?,
        1
    );
    assert_eq!(
        Post::query()
            .with_deleted()
            .filter(Post::title.eq("Second"))
            .count()
            .on(db)
            .await?,
        1
    );
    // -- restore clears the marker and sets updated_at; the version is bumped again
    clock.0.store(T2 + 60, Ordering::SeqCst);
    let restored = world
        .second
        .clone()
        .reload()
        .on(db)
        .await?
        .restore()
        .on(db)
        .await?;
    assert_eq!(restored.deleted_at, None);
    let stored = Post::find(world.second.id).on(db).await?;
    assert_eq!(stored.deleted_at, None);
    assert_eq!(stored.updated_at, at(T2 + 60));
    assert_eq!(stored.lock_version, 2);
    assert_eq!(Post::query().count().on(db).await?, 2);

    Ok(())
}

async fn behaviour_b(db: &Db, world: &World, clock: &Moving) -> Result<()> {
    let log = record(db);
    // -- delete_all: one UPDATE of the live rows that match
    clock.0.store(T2 + 120, Ordering::SeqCst);
    take(&log);
    let n = Post::filter(Post::author_id.eq(world.ann.id))
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(n, 1, "`first` is already marked; only `second` is");
    sent(
        db,
        &log,
        r#"UPDATE "so_posts" SET "deleted_at" = ?, "updated_at" = ?, "lock_version" = "so_posts"."lock_version" + ? WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" = ?"#,
        r#"UPDATE "so_posts" SET "deleted_at" = $1, "updated_at" = $2, "lock_version" = "so_posts"."lock_version" + $3 WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" = $4"#,
    );
    let marked = Post::query()
        .only_deleted()
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(&marked), ["First", "Second"]);
    assert_eq!(marked[1].deleted_at, Some(at(T2 + 120)));
    assert_eq!(marked[1].updated_at, at(T2 + 120));
    assert_eq!(
        marked[0].deleted_at,
        Some(at(T2)),
        "the earlier marker is not overwritten"
    );

    // -- delete_all with no filter needs all_rows even though the soft term is on the query
    assert!(matches!(
        Post::query().delete_all().on(db).await,
        Err(Error::UnfilteredWrite { .. })
    ));
    assert!(matches!(
        Post::query()
            .change()
            .set(Post::title, "x")
            .update_all()
            .on(db)
            .await,
        Err(Error::UnfilteredWrite { .. })
    ));

    // -- update_all touches live rows only
    take(&log);
    let n = Post::filter(Post::author_id.eq(world.ann.id))
        .change()
        .set(Post::title, "changed")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 0, "both of Ann's posts are soft-deleted");
    let n = Post::filter(Post::author_id.eq(world.ben.id))
        .change()
        .set(Post::title, "Third!")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1);
    let statements = take(&log);
    assert_eq!(statements.len(), 2);
    assert!(
        statements[1].contains(r#""so_posts"."deleted_at" IS NULL"#)
            && statements[1].starts_with("UPDATE"),
        "{}",
        statements[1]
    );
    assert_eq!(Post::find(world.third.id).on(db).await?.title, "Third!");
    assert_eq!(
        Post::query()
            .only_deleted()
            .change()
            .set(Post::title, "zombie")
            .update_all()
            .on(db)
            .await?,
        2,
        "only_deleted lifts the filter for a write too"
    );
    assert_eq!(
        Post::query()
            .with_deleted()
            .filter(Post::title.eq("zombie"))
            .count()
            .on(db)
            .await?,
        2
    );

    // -- preload, association load, count of a relation
    let ann = Author::query()
        .includes(Author::posts)
        .filter(Author::id.eq(world.ann.id))
        .sole()
        .on(db)
        .await?;
    assert!(ann.posts().is_empty(), "both posts are soft-deleted");
    let with = Author::query()
        .includes(Author::posts.with_deleted())
        .filter(Author::id.eq(world.ann.id))
        .sole()
        .on(db)
        .await?;
    assert_eq!(with.posts().len(), 2);
    assert_eq!(world.ann.related(Author::posts).count().on(db).await?, 0);
    assert_eq!(
        world
            .ann
            .related(Author::posts)
            .with_deleted()
            .count()
            .on(db)
            .await?,
        2
    );
    // join and any/exists
    let joined = Author::query()
        .joins(Author::posts)
        .select(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(joined, vec![world.ben.id], "only Ben has a live post");
    assert_eq!(
        Author::filter(Author::posts.exists())
            .select(Author::name)
            .all()
            .on(db)
            .await?,
        vec!["Ben".to_owned()]
    );
    assert_eq!(
        Author::filter(Author::posts.any(Post::title.eq("zombie")))
            .count()
            .on(db)
            .await?,
        0
    );

    Ok(())
}

async fn behaviour_c(db: &Db, world: &World, _clock: &Moving) -> Result<()> {
    let log = record(db);
    // -- force_destroy really deletes (a marked row too); dependents go for real
    let doomed = Post::query()
        .with_deleted()
        .filter(Post::id.eq(world.first.id))
        .sole()
        .on(db)
        .await?;
    doomed.force_destroy().on(db).await?;
    assert_eq!(
        Post::query()
            .with_deleted()
            .filter(Post::id.eq(world.first.id))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Note::query()
            .with_deleted()
            .filter(Note::post_id.eq(world.first.id))
            .count()
            .on(db)
            .await?,
        0,
        "the soft-deleted notes of a force-deleted post go too"
    );
    // force_delete_all keeps the query's filter: live rows only, a real DELETE.
    assert_eq!(
        Note::query().with_deleted().count().on(db).await?,
        1,
        "n3 is left: `first`'s notes went with their post"
    );
    Note::new()
        .set(Note::post_id, world.second.id)
        .set(Note::body, "n4")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Note::filter(Note::body.eq("n4"))
            .delete_all()
            .on(db)
            .await?,
        1
    );
    assert_eq!(Note::query().count().on(db).await?, 0);
    assert_eq!(Note::query().only_deleted().count().on(db).await?, 2);
    take(&log);
    assert_eq!(
        Note::filter(Note::body.eq("n4"))
            .force_delete_all()
            .on(db)
            .await?,
        0,
        "marked rows are outside the query"
    );
    sent(
        db,
        &log,
        r#"DELETE FROM "so_notes" WHERE "so_notes"."deleted_at" IS NULL AND "so_notes"."body" = ?"#,
        r#"DELETE FROM "so_notes" WHERE "so_notes"."deleted_at" IS NULL AND "so_notes"."body" = $1"#,
    );
    assert_eq!(Note::query().with_deleted().count().on(db).await?, 2);
    assert_eq!(
        Note::filter(Note::body.eq("n4"))
            .with_deleted()
            .force_delete_all()
            .on(db)
            .await?,
        1
    );
    assert_eq!(Note::query().with_deleted().count().on(db).await?, 1);
    Ok(())
}

/// `#[model(default_scope = f)]` and the soft-delete filter compose: both apply, and
/// `unscoped()` lifts the default scope only (D215).
async fn composition(db: &Db) -> Result<()> {
    for (owner, body) in [("me", "a"), ("me", "b"), ("you", "c")] {
        Memo::new()
            .set(Memo::owner, owner)
            .set(Memo::body, body)
            .create()
            .on(db)
            .await?;
    }
    assert_eq!(Memo::query().count().on(db).await?, 2);
    assert_eq!(
        Memo::filter(Memo::body.eq("a")).delete_all().on(db).await?,
        1
    );
    assert_eq!(Memo::query().count().on(db).await?, 1);
    assert_eq!(
        Memo::query().with_deleted().count().on(db).await?,
        2,
        "still `mine`"
    );
    assert_eq!(
        Memo::unscoped().count().on(db).await?,
        2,
        "unscoped keeps `deleted_at IS NULL`"
    );
    assert_eq!(Memo::unscoped().with_deleted().count().on(db).await?, 3);
    assert_eq!(Memo::query().only_deleted().count().on(db).await?, 1);
    assert_eq!(
        Memo::query()
            .with_deleted()
            .order(Memo::id)
            .select(Memo::body)
            .all()
            .on(db)
            .await?,
        vec!["a".to_owned(), "b".to_owned()]
    );
    Ok(())
}

/// The guide's page (§115): delete, find, with/only deleted, restore, force delete.
async fn guide_soft_delete(db: &Db, world: &World) -> Result<()> {
    let note = Note::new()
        .set(Note::post_id, world.third.id)
        .set(Note::body, "guide")
        .create()
        .on(db)
        .await?;
    note.clone().destroy().on(db).await?;
    assert!(matches!(
        Note::find(note.id).on(db).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(
        Note::filter(Note::post_id.eq(world.third.id))
            .with_deleted()
            .count()
            .on(db)
            .await?,
        1
    );
    let marked = Note::filter(Note::post_id.eq(world.third.id))
        .only_deleted()
        .sole()
        .on(db)
        .await?;
    assert!(marked.deleted_at.is_some());
    let back = marked.restore().on(db).await?;
    assert_eq!(back.deleted_at, None);
    assert_eq!(Note::find(note.id).on(db).await?.body, "guide");
    back.force_destroy().on(db).await?;
    assert_eq!(
        Note::filter(Note::post_id.eq(world.third.id))
            .with_deleted()
            .count()
            .on(db)
            .await?,
        0
    );
    Ok(())
}

alias!(pub Wrote = Post as "wrote_posts");

/// The statements of the join forms, in order: `join_on`, `left_join_on`, `join_as`,
/// `left_join_as`, `eager_load` plain / `with_deleted` / `only_deleted`.
fn join_statements(d: Dialect) -> Result<Vec<String>> {
    Ok(vec![
        Author::query()
            .join_on::<Post, _, _>(Post::author_id.eq(Author::id))
            .select(Author::id)
            .to_sql(d)?,
        Author::query()
            .left_join_on::<Post, _, _>(Post::author_id.eq(Author::id))
            .select(Author::id)
            .to_sql(d)?,
        Author::query()
            .join_as::<Wrote, _, _>(Author::id.eq(Wrote::col(Post::author_id)))
            .select(Author::id)
            .to_sql(d)?,
        Author::query()
            .left_join_as::<Wrote, _, _>(Author::id.eq(Wrote::col(Post::author_id)))
            .select(Author::id)
            .to_sql(d)?,
        Author::query().eager_load(Author::posts).to_sql(d)?,
        Author::query()
            .eager_load(Author::posts.with_deleted())
            .to_sql(d)?,
        Author::query()
            .eager_load(Author::posts.only_deleted())
            .to_sql(d)?,
    ])
}

/// The join forms' statements, exactly; the same text on both dialects (no placeholders).
const JOIN_STATEMENTS: [&str; 7] = [
    r#"SELECT "so_authors"."id" FROM "so_authors" INNER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" FROM "so_authors" LEFT OUTER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" FROM "so_authors" INNER JOIN "so_posts" AS "wrote_posts" ON "so_authors"."id" = "wrote_posts"."author_id" AND "wrote_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" FROM "so_authors" LEFT OUTER JOIN "so_posts" AS "wrote_posts" ON "so_authors"."id" = "wrote_posts"."author_id" AND "wrote_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" AS "t0_r0", "so_authors"."name" AS "t0_r1", "so_authors"."deleted_at" AS "t0_r2", "so_posts"."id" AS "t1_r0", "so_posts"."author_id" AS "t1_r1", "so_posts"."title" AS "t1_r2", "so_posts"."deleted_at" AS "t1_r3", "so_posts"."lock_version" AS "t1_r4", "so_posts"."created_at" AS "t1_r5", "so_posts"."updated_at" AS "t1_r6" FROM "so_authors" LEFT OUTER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NULL WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" AS "t0_r0", "so_authors"."name" AS "t0_r1", "so_authors"."deleted_at" AS "t0_r2", "so_posts"."id" AS "t1_r0", "so_posts"."author_id" AS "t1_r1", "so_posts"."title" AS "t1_r2", "so_posts"."deleted_at" AS "t1_r3", "so_posts"."lock_version" AS "t1_r4", "so_posts"."created_at" AS "t1_r5", "so_posts"."updated_at" AS "t1_r6" FROM "so_authors" LEFT OUTER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" WHERE "so_authors"."deleted_at" IS NULL"#,
    r#"SELECT "so_authors"."id" AS "t0_r0", "so_authors"."name" AS "t0_r1", "so_authors"."deleted_at" AS "t0_r2", "so_posts"."id" AS "t1_r0", "so_posts"."author_id" AS "t1_r1", "so_posts"."title" AS "t1_r2", "so_posts"."deleted_at" AS "t1_r3", "so_posts"."lock_version" AS "t1_r4", "so_posts"."created_at" AS "t1_r5", "so_posts"."updated_at" AS "t1_r6" FROM "so_authors" LEFT OUTER JOIN "so_posts" ON "so_posts"."author_id" = "so_authors"."id" AND "so_posts"."deleted_at" IS NOT NULL WHERE "so_authors"."deleted_at" IS NULL"#,
];

#[test]
fn join_statements_snapshot() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(join_statements(d).unwrap(), JOIN_STATEMENTS, "{d:?}");
    }
}

/// `eager_load`, `join_on` and a `through` chain read soft rows as every other read does, and
/// `with_deleted` / `only_deleted` reach every soft link they name.
async fn relations(db: &Db, clock: &Moving) -> Result<()> {
    clock.0.store(T2 + 1000, Ordering::SeqCst);
    let yan = Author::new()
        .set(Author::name, "Yan")
        .create()
        .on(db)
        .await?;
    let y1 = Post::new()
        .set(Post::author_id, yan.id)
        .set(Post::title, "Y1")
        .create()
        .on(db)
        .await?;
    let y2 = Post::new()
        .set(Post::author_id, yan.id)
        .set(Post::title, "Y2")
        .create()
        .on(db)
        .await?;
    Note::new()
        .set(Note::post_id, y1.id)
        .set(Note::body, "n-y1")
        .create()
        .on(db)
        .await?;
    Note::new()
        .set(Note::post_id, y2.id)
        .set(Note::body, "n-y2")
        .create()
        .on(db)
        .await?;
    clock.0.store(T2 + 2000, Ordering::SeqCst);
    // y2 and its note are marked: the post by `delete` (which marks its note too).
    y2.clone().destroy().on(db).await?;
    let by_yan = || Author::filter(Author::id.eq(yan.id));

    // eager_load: the join's ON carries the filter, `with_deleted` lifts it, `only_deleted` flips it.
    let live = by_yan().eager_load(Author::posts).sole().on(db).await?;
    assert_eq!(posts_of!(live), ["Y1"]);
    let all = by_yan()
        .eager_load(Author::posts.with_deleted())
        .sole()
        .on(db)
        .await?;
    assert_eq!(posts_of!(all), ["Y1", "Y2"]);
    let only = by_yan()
        .eager_load(Author::posts.only_deleted())
        .sole()
        .on(db)
        .await?;
    assert_eq!(posts_of!(only), ["Y2"]);
    // A filter, an order or a pool on an eager_load relation is not a join: refused, not ignored.
    for refused in [
        by_yan()
            .eager_load(Author::posts.filter(Post::title.eq("Y1")))
            .all()
            .on(db)
            .await,
        by_yan()
            .eager_load(Author::posts.order(Post::title))
            .all()
            .on(db)
            .await,
    ] {
        assert!(
            matches!(refused, Err(Error::Configuration(ref why)) if why.contains("`eager_load` reads the join")),
            "{refused:?}"
        );
    }
    let pooled = Post::query()
        .eager_load(Post::author.available(vec![yan.clone()]))
        .all()
        .on(db)
        .await;
    assert!(
        matches!(pooled, Err(Error::Configuration(ref why)) if why.contains("`eager_load` reads the join")),
        "{pooled:?}"
    );

    // join_on / join_as on a soft model: the statements are in `JOIN_STATEMENTS`.
    assert_eq!(
        Author::query()
            .join_on::<Post, _, _>(Post::author_id.eq(Author::id))
            .filter(Author::id.eq(yan.id))
            .count()
            .on(db)
            .await?,
        1,
        "only Y1 is a live post to join"
    );

    // through chain: authors -> posts (soft) -> notes (soft).
    let live = by_yan().includes(Author::notes).sole().on(db).await?;
    assert_eq!(notes_of!(live), ["n-y1"]);
    let lifted = by_yan()
        .includes(Author::notes.with_deleted())
        .sole()
        .on(db)
        .await?;
    assert_eq!(notes_of!(lifted), ["n-y1", "n-y2"], "both soft links lift");
    let marked = by_yan()
        .includes(Author::notes.only_deleted())
        .sole()
        .on(db)
        .await?;
    assert!(
        notes_of!(marked).is_empty(),
        "only_deleted flips the target link; the post link stays live"
    );
    assert_eq!(
        Author::query()
            .joins(Author::notes)
            .filter(Author::id.eq(yan.id))
            .count()
            .on(db)
            .await?,
        1
    );
    // only_deleted through a LIVE post reaches a marked note: the post link stays live.
    let xan = Author::new()
        .set(Author::name, "Xan")
        .create()
        .on(db)
        .await?;
    let x1 = Post::new()
        .set(Post::author_id, xan.id)
        .set(Post::title, "X1")
        .create()
        .on(db)
        .await?;
    let x2 = Post::new()
        .set(Post::author_id, xan.id)
        .set(Post::title, "X2")
        .create()
        .on(db)
        .await?;
    let n1 = Note::new()
        .set(Note::post_id, x1.id)
        .set(Note::body, "n-x1")
        .create()
        .on(db)
        .await?;
    let n2 = Note::new()
        .set(Note::post_id, x2.id)
        .set(Note::body, "n-x2")
        .create()
        .on(db)
        .await?;
    n1.destroy().on(db).await?;
    n2.destroy().on(db).await?;
    x2.destroy().on(db).await?;
    let of_xan = || Author::filter(Author::id.eq(xan.id));
    assert!(notes_of!(of_xan().includes(Author::notes).sole().on(db).await?).is_empty());
    assert_eq!(
        notes_of!(
            of_xan()
                .includes(Author::notes.only_deleted())
                .sole()
                .on(db)
                .await?
        ),
        ["n-x1"],
        "the marked note of the live post; n-x2 hangs off a marked post"
    );
    assert_eq!(
        notes_of!(
            of_xan()
                .includes(Author::notes.with_deleted())
                .sole()
                .on(db)
                .await?
        ),
        ["n-x1", "n-x2"]
    );
    assert_eq!(y1.title, "Y1");
    Ok(())
}

/// Delete and restore run the model's hooks, move the counter cache, and a record in hand
/// is written by key whatever its marker.
async fn hooks_and_counters(db: &Db, clock: &Moving) -> Result<()> {
    clock.0.store(T2 + 3000, Ordering::SeqCst);
    let tally = Tally::new().create().on(db).await?;
    let a = Doc::new()
        .set(Doc::tally_id, tally.id)
        .set(Doc::title, "a")
        .set(Doc::weight, 5)
        .create()
        .on(db)
        .await?;
    let b = Doc::new()
        .set(Doc::tally_id, tally.id)
        .set(Doc::title, "b")
        .set(Doc::weight, 1000)
        .create()
        .on(db)
        .await?;
    let count = async || -> Result<i32> { Ok(tally.reload().on(db).await?.docs_count) };
    assert_eq!(count().await?, 2);
    history();

    // delete: the delete hooks run, as for a plain delete, and the counter moves down
    clock.0.store(T2 + 3100, Ordering::SeqCst);
    b.clone().destroy().on(db).await?;
    assert_eq!(history(), ["before_destroy", "after_write:Delete"]);
    assert_eq!(count().await?, 1);
    let marked = Doc::query().only_deleted().sole().on(db).await?;
    assert_eq!(marked.title, "b");
    assert_eq!(marked.deleted_at, Some(at(T2 + 3100)));

    // a record in hand is written by key: update and touch work on a marked row and leave
    // the marker (ruling: the marker hides a row from queries, not from its own record)
    clock.0.store(T2 + 3200, Ordering::SeqCst);
    let renamed = marked
        .clone()
        .change()
        .set(Doc::title, "b2")
        .update()
        .on(db)
        .await?;
    assert_eq!(history(), ["before_update", "after_write:Update"]);
    assert_eq!(renamed.deleted_at, Some(at(T2 + 3100)));
    clock.0.store(T2 + 3300, Ordering::SeqCst);
    let touched = renamed.touch().on(db).await?;
    assert_eq!(touched.updated_at, at(T2 + 3300));
    let stored = Doc::query()
        .with_deleted()
        .filter(Doc::id.eq(b.id))
        .sole()
        .on(db)
        .await?;
    assert_eq!(
        (stored.title.as_str(), stored.deleted_at),
        ("b2", Some(at(T2 + 3100)))
    );
    assert_eq!(stored.updated_at, at(T2 + 3300));
    assert_eq!(
        count().await?,
        1,
        "update and touch do not move the counter"
    );

    // restore: update hooks (no validation), the counter moves back up
    history();
    clock.0.store(T2 + 3400, Ordering::SeqCst);
    let back = stored.restore().on(db).await?;
    assert_eq!(history(), ["before_update", "after_write:Update"]);
    assert_eq!((back.deleted_at, back.updated_at), (None, at(T2 + 3400)));
    assert_eq!(count().await?, 2);
    assert_eq!(Doc::find(b.id).on(db).await?.deleted_at, None);

    // force_destroy of a marked row: a real delete, the counter is not moved a second time
    a.clone().destroy().on(db).await?;
    assert_eq!(count().await?, 1);
    let marked_a = Doc::query().only_deleted().sole().on(db).await?;
    history();
    marked_a.force_destroy().on(db).await?;
    assert_eq!(history(), ["before_destroy", "after_write:Delete"]);
    assert_eq!(
        count().await?,
        1,
        "its counter moved down at the soft delete"
    );
    assert_eq!(
        Doc::query()
            .with_deleted()
            .filter(Doc::id.eq(a.id))
            .count()
            .on(db)
            .await?,
        0
    );
    // force_destroy of a live row does move it
    back.force_destroy().on(db).await?;
    assert_eq!(count().await?, 0);
    Ok(())
}

/// What a soft delete takes with it, what `restore` leaves, `nullify` and `restrict` read live
/// children only, and a force delete takes everything.
async fn cascades(db: &Db, clock: &Moving) -> Result<()> {
    // soft cascade: Yan's live post goes soft (its note too); restore does not bring them back
    clock.0.store(T2 + 4000, Ordering::SeqCst);
    let yan = Author::find_by(Author::name.eq("Yan"))
        .on(db)
        .await?
        .unwrap();
    yan.clone().destroy().on(db).await?;
    let posts = Post::query()
        .with_deleted()
        .filter(Post::author_id.eq(yan.id))
        .order(Post::title)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        posts
            .iter()
            .map(|p| (p.title.as_str(), p.deleted_at))
            .collect::<Vec<_>>(),
        vec![("Y1", Some(at(T2 + 4000))), ("Y2", Some(at(T2 + 2000)))],
        "Y1 went with its author; Y2 keeps its own, earlier marker"
    );
    let notes = Note::query()
        .with_deleted()
        .filter(Note::body.like("n-y%"))
        .order(Note::body)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        notes.iter().map(|n| n.deleted_at).collect::<Vec<_>>(),
        vec![Some(at(T2 + 4000)), Some(at(T2 + 2000))],
        "n-y1 went with Y1 (grandchild), n-y2 with Y2 earlier"
    );
    clock.0.store(T2 + 4100, Ordering::SeqCst);
    let restored = Author::query()
        .only_deleted()
        .filter(Author::id.eq(yan.id))
        .sole()
        .on(db)
        .await?
        .restore()
        .on(db)
        .await?;
    assert_eq!(restored.deleted_at, None);
    assert_eq!(Author::find(yan.id).on(db).await?.name, "Yan");
    assert_eq!(
        Post::query()
            .filter(Post::author_id.eq(yan.id))
            .count()
            .on(db)
            .await?,
        0,
        "restore leaves the children soft-deleted"
    );
    assert_eq!(
        Post::query()
            .only_deleted()
            .filter(Post::author_id.eq(yan.id))
            .count()
            .on(db)
            .await?,
        2
    );

    // nullify reads live children only; restrict ignores marked ones
    clock.0.store(T2 + 4200, Ordering::SeqCst);
    let pen = Pen::new().set(Pen::name, "a").create().on(db).await?;
    let live_ink = Ink::new().set(Ink::pen_id, pen.id).create().on(db).await?;
    let dead_ink = Ink::new().set(Ink::pen_id, pen.id).create().on(db).await?;
    dead_ink.clone().destroy().on(db).await?;
    let dead_cap = Cap::new().set(Cap::pen_id, pen.id).create().on(db).await?;
    dead_cap.destroy().on(db).await?;
    pen.clone().destroy().on(db).await?;
    assert_eq!(
        Ink::query()
            .with_deleted()
            .filter(Ink::id.eq(live_ink.id))
            .sole()
            .on(db)
            .await?
            .pen_id,
        Some(pen.id),
        "a soft delete does not nullify: the pen row is still there"
    );
    assert_eq!(
        Ink::query()
            .with_deleted()
            .filter(Ink::id.eq(dead_ink.id))
            .sole()
            .on(db)
            .await?
            .pen_id,
        Some(pen.id),
        "nullify did not reach the marked ink"
    );
    assert_eq!(Pen::query().only_deleted().count().on(db).await?, 1);
    // a force delete nullifies
    let quill = Pen::new().set(Pen::name, "c").create().on(db).await?;
    let ink = Ink::new()
        .set(Ink::pen_id, quill.id)
        .create()
        .on(db)
        .await?;
    quill.clone().destroy().on(db).await?;
    assert_eq!(ink.reload().on(db).await?.pen_id, Some(quill.id));
    Pen::query()
        .only_deleted()
        .filter(Pen::id.eq(quill.id))
        .sole()
        .on(db)
        .await?
        .force_destroy()
        .on(db)
        .await?;
    assert_eq!(ink.reload().on(db).await?.pen_id, None);
    let busy = Pen::new().set(Pen::name, "b").create().on(db).await?;
    Cap::new().set(Cap::pen_id, busy.id).create().on(db).await?;
    assert!(matches!(
        busy.clone().destroy().on(db).await,
        Err(Error::ForeignKeyViolation(_))
    ));
    assert_eq!(
        busy.reload().on(db).await?.deleted_at,
        None,
        "a refused delete leaves the row live"
    );

    // force_destroy takes every dependent for real, marked ones and grandchildren included
    clock.0.store(T2 + 4300, Ordering::SeqCst);
    let zed = Author::new()
        .set(Author::name, "Zed")
        .create()
        .on(db)
        .await?;
    let z1 = Post::new()
        .set(Post::author_id, zed.id)
        .set(Post::title, "Z1")
        .create()
        .on(db)
        .await?;
    let z2 = Post::new()
        .set(Post::author_id, zed.id)
        .set(Post::title, "Z2")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, z1.id)
        .set(Comment::body, "zc1")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, z2.id)
        .set(Comment::body, "zc2")
        .create()
        .on(db)
        .await?;
    Note::new()
        .set(Note::post_id, z1.id)
        .set(Note::body, "zn1")
        .create()
        .on(db)
        .await?;
    z1.destroy().on(db).await?;
    assert_eq!(
        Comment::filter(Comment::body.like("zc%"))
            .count()
            .on(db)
            .await?,
        2,
        "a soft-deleted Z1 keeps zc1"
    );
    zed.clone().force_destroy().on(db).await?;
    assert_eq!(
        Author::query()
            .with_deleted()
            .filter(Author::id.eq(zed.id))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Post::query()
            .with_deleted()
            .filter(Post::author_id.eq(zed.id))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Comment::filter(Comment::body.like("zc%"))
            .count()
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        Note::query()
            .with_deleted()
            .filter(Note::body.like("zn%"))
            .count()
            .on(db)
            .await?,
        0
    );
    Ok(())
}

/// pluck, aggregates, `exists` and `find_by` over a table with marked rows.
async fn read_paths(db: &Db) -> Result<()> {
    let tally = Tally::new().create().on(db).await?;
    for (title, weight) in [("p", 5), ("q", 1000), ("r", 100)] {
        Doc::new()
            .set(Doc::tally_id, tally.id)
            .set(Doc::title, title)
            .set(Doc::weight, weight)
            .create()
            .on(db)
            .await?;
    }
    Doc::filter(Doc::title.eq("q")).delete_all().on(db).await?;
    let docs = || Doc::filter(Doc::tally_id.eq(tally.id));
    assert_eq!(
        docs()
            .order(Doc::id)
            .select(Doc::title)
            .all()
            .on(db)
            .await?,
        ["p", "r"]
    );
    assert_eq!(
        docs()
            .with_deleted()
            .order(Doc::id)
            .select(Doc::title)
            .all()
            .on(db)
            .await?,
        ["p", "q", "r"]
    );
    assert_eq!(
        docs()
            .only_deleted()
            .select(Doc::title)
            .all()
            .on(db)
            .await?,
        ["q"]
    );
    assert_eq!(docs().sum(Doc::weight).on(db).await?, Some(105));
    assert_eq!(
        docs().with_deleted().sum(Doc::weight).on(db).await?,
        Some(1105)
    );
    assert_eq!(
        docs().only_deleted().sum(Doc::weight).on(db).await?,
        Some(1000)
    );
    assert_eq!(docs().minimum(Doc::weight).on(db).await?, Some(5));
    assert_eq!(docs().maximum(Doc::weight).on(db).await?, Some(100));
    assert_eq!(
        docs().with_deleted().maximum(Doc::weight).on(db).await?,
        Some(1000)
    );
    assert_eq!(
        docs().only_deleted().minimum(Doc::weight).on(db).await?,
        Some(1000)
    );
    assert!(!Doc::filter(Doc::title.eq("q")).exists().on(db).await?);
    assert!(
        Doc::filter(Doc::title.eq("q"))
            .with_deleted()
            .exists()
            .on(db)
            .await?
    );
    assert!(Doc::filter(Doc::title.eq("p")).exists().on(db).await?);
    assert!(
        !Doc::filter(Doc::title.eq("p"))
            .only_deleted()
            .exists()
            .on(db)
            .await?
    );
    assert!(Doc::find_by(Doc::title.eq("q")).on(db).await?.is_none());
    let found = Doc::query()
        .with_deleted()
        .find_by(Doc::title.eq("q"))
        .on(db)
        .await?
        .unwrap();
    assert_eq!((found.weight, found.deleted_at.is_some()), (1000, true));
    assert_eq!(
        Doc::find_by(Doc::title.eq("r"))
            .on(db)
            .await?
            .unwrap()
            .weight,
        100
    );
    // Grouped delete_all marks, Grouped force_delete_all deletes (the live rows of the groups).
    let grouped = || {
        docs()
            .group(Doc::id)
            .having(loco_orm::sql::max(Doc::weight).ge(100))
    };
    assert_eq!(
        grouped().delete_all().on(db).await?,
        1,
        "r is the live row with weight >= 100"
    );
    assert_eq!(docs().only_deleted().count().on(db).await?, 2);
    assert_eq!(docs().with_deleted().count().on(db).await?, 3);
    assert_eq!(
        grouped().force_delete_all().on(db).await?,
        0,
        "r is marked now: outside the query"
    );
    assert_eq!(
        docs()
            .with_deleted()
            .group(Doc::id)
            .having(loco_orm::sql::max(Doc::weight).ge(100))
            .force_delete_all()
            .on(db)
            .await?,
        2,
        "q and r, whatever their markers"
    );
    assert_eq!(
        docs()
            .with_deleted()
            .select(Doc::title)
            .all()
            .on(db)
            .await?,
        ["p"]
    );
    Ok(())
}

/// Each phase is boxed: their debug-build futures are large, and awaiting them
/// inline in one frame overflows the 2 MiB test-thread stack.
async fn every_check(db: &Db, ddl: &[&str], clock: &Moving) -> Result<()> {
    let world = seed(db, ddl, clock).await?;
    snapshots(db, &world).await?;
    // Each step is boxed: in a debug build one inlined future of all of them outgrows a
    // test thread's stack (the `behaviour` parts alone were 1.2 MB).
    Box::pin(behaviour_a(db, &world, clock)).await?;
    Box::pin(behaviour_b(db, &world, clock)).await?;
    Box::pin(behaviour_c(db, &world, clock)).await?;
    Box::pin(composition(db)).await?;
    Box::pin(guide_soft_delete(db, &world)).await?;
    Box::pin(relations(db, clock)).await?;
    Box::pin(hooks_and_counters(db, clock)).await?;
    Box::pin(cascades(db, clock)).await?;
    Box::pin(read_paths(db)).await
}

/// The checks are one long async fn, whose unoptimized future is larger than a test thread's default
/// stack in a debug build (D771, D2104): run it on a thread with room for it.
fn on_big_stack<F, Fut>(make: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<()>>,
{
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(make())
        })
        .expect("thread")
        .join()
        .expect("the checks panicked")
}

#[test]
fn sqlite() -> Result<()> {
    on_big_stack(sqlite_run)
}

async fn sqlite_run() -> Result<()> {
    let _serial = SERIAL.lock().await;
    let clock = Moving(Arc::new(AtomicI64::new(T0)));
    let db = connect("sqlite::memory:", &clock).await?;
    every_check(&db, SQLITE_DDL, &clock).await
}

#[test]
fn postgres() -> Result<()> {
    on_big_stack(postgres_run)
}

async fn postgres_run() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("so_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let _serial = SERIAL.lock().await;
    let clock = Moving(Arc::new(AtomicI64::new(T0)));
    let db = connect(&url, &clock).await?;
    every_check(&db, POSTGRES_DDL, &clock).await?;
    for statement in [
        "DROP TABLE so_caps",
        "DROP TABLE so_inks",
        "DROP TABLE so_pens",
        "DROP TABLE so_docs",
        "DROP TABLE so_tallies",
        "DROP TABLE so_notes",
        "DROP TABLE so_comments",
        "DROP TABLE so_posts",
        "DROP TABLE so_authors",
        "DROP TABLE so_memos",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
