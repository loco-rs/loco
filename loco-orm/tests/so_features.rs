//! Unit SO (D215): soft delete (§6.7). `#[soft_delete] deleted_at: Option<Timestamp>` makes
//! every query add `deleted_at IS NULL` (find, query, join, preload, exists/any, count,
//! `update_all`, association load), `delete` and `delete_all` set the marker and
//! `updated_at` in one UPDATE, and `restore`, `force_delete`, `force_delete_all`,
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

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Clock, ConnectOptions, Dialect};

/// A clock a test moves: seconds since the epoch.
#[derive(Clone)]
struct Moving(Arc<AtomicI64>);

impl Clock for Moving {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(self.0.load(Ordering::SeqCst), 0).unwrap()
    }
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_timestamp(seconds, 0).unwrap()
}

const T0: i64 = 1_767_225_600; // 2026-01-01T00:00:00Z
const T1: i64 = T0 + 3600;
const T2: i64 = T0 + 7200;

#[model(table = "so_authors")]
#[has_many(posts: Post, dependent = delete)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table = "so_posts")]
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
#[model(table = "so_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// A soft-deleted dependent of a post (`delete_all`).
#[model(table = "so_notes")]
#[belongs_to(post: Post)]
pub struct Note {
    pub id: Id<Note>,
    pub post_id: Id<Post>,
    pub body: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

fn mine(q: Query<Memo>) -> Query<Memo> {
    q.filter(Memo::owner.eq("me"))
}

/// A soft-delete model with a default scope.
#[model(table = "so_memos", default_scope = mine)]
pub struct Memo {
    pub id: Id<Memo>,
    pub owner: String,
    pub body: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

const SQLITE_DDL: [&str; 6] = [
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
    // The unique key that ignores deleted rows is a partial index (§10.3).
    "CREATE UNIQUE INDEX so_posts_title_live ON so_posts (title) WHERE deleted_at IS NULL",
];

const POSTGRES_DDL: [&str; 11] = [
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
    let want = if db.dialect() == Dialect::Sqlite { sqlite } else { postgres };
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
        raw::execute(statement).run(db).await?;
    }
    clock.0.store(T0, Ordering::SeqCst);
    let ann = Author::new().name("Ann").create(db).await?;
    let ben = Author::new().name("Ben").create(db).await?;
    let first = Post::new().author_id(ann.id).title("First").create(db).await?;
    let second = Post::new().author_id(ann.id).title("Second").create(db).await?;
    let third = Post::new().author_id(ben.id).title("Third").create(db).await?;
    for (post, body) in [(first.id, "nice"), (first.id, "great"), (third.id, "meh")] {
        Comment::new().post_id(post).body(body).create(db).await?;
    }
    for (post, body) in [(first.id, "n1"), (first.id, "n2"), (second.id, "n3")] {
        Note::new().post_id(post).body(body).create(db).await?;
    }
    Ok(World { ann, ben, first, second, third })
}

fn titles(posts: &[Post]) -> Vec<&str> {
    posts.iter().map(|p| p.title.as_str()).collect()
}

async fn snapshots(db: &Db, world: &World) -> Result<()> {
    let log = record(db);
    let key = world.first.id;
    // find
    assert_eq!(Post::find(key, db).await?.title, "First");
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
            Post::query().with_deleted().select(Post::id).to_sql(Dialect::Sqlite)?,
            Post::query().with_deleted().select(Post::id).to_sql(Dialect::Postgres)?,
        ),
        (
            "only_deleted",
            Post::query().only_deleted().select(Post::id).to_sql(Dialect::Sqlite)?,
            Post::query().only_deleted().select(Post::id).to_sql(Dialect::Postgres)?,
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
            Author::query().join(Author::posts).select(Author::id).to_sql(d)?,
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
        let text = Author::filter(Author::posts.exists()).select(Author::id).to_sql(d)?;
        assert!(text.contains(r#""so_posts"."deleted_at" IS NULL"#), "exists {d:?}: {text}");
    }
    // preload and association load: the target's filter is in the loading statement
    take(&log);
    let authors = Author::query().with(Author::posts).order_by(Author::id).all(db).await?;
    assert_eq!(authors[0].posts().len(), 2);
    let statements = take(&log);
    assert_eq!(statements.len(), 2, "{statements:?}");
    let marks = if db.dialect() == Dialect::Sqlite { "(?, ?)" } else { "($1, $2)" };
    assert_eq!(
        statements[1],
        format!(r#"SELECT "so_posts"."id", "so_posts"."author_id", "so_posts"."title", "so_posts"."deleted_at", "so_posts"."lock_version", "so_posts"."created_at", "so_posts"."updated_at", "so_posts"."author_id" FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" IN {marks}"#),
        "{:?}",
        db.dialect()
    );
    Ok(())
}

async fn behaviour(db: &Db, world: &World, clock: &Moving) -> Result<()> {
    let log = record(db);
    // -- count, find, query, aggregates see live rows only
    assert_eq!(Post::query().count(db).await?, 3);
    sent(
        db,
        &log,
        r#"SELECT COUNT(*) FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
        r#"SELECT COUNT(*) FROM "so_posts" WHERE "so_posts"."deleted_at" IS NULL"#,
    );

    // -- soft delete: one lock-checked UPDATE of deleted_at, updated_at, lock_version
    clock.0.store(T1, Ordering::SeqCst);
    take(&log);
    world.second.clone().delete(db).await?;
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
        if db.dialect() == Dialect::Sqlite { s_want } else { p_want }
    );
    assert!(!statements.iter().any(|s| s.starts_with("DELETE FROM \"so_posts\"")));
    // Reload checked: the row is still there, marked at the clock, version up by one.
    let stored = Post::query().with_deleted().filter(Post::id.eq(world.second.id)).one(db).await?;
    assert_eq!(stored.deleted_at, Some(at(T1)));
    assert_eq!(stored.updated_at, at(T1));
    assert_eq!(stored.created_at, at(T0));
    assert_eq!(stored.lock_version, 1);
    assert_eq!(Post::query().count(db).await?, 2);
    assert_eq!(Post::query().with_deleted().count(db).await?, 3);
    assert_eq!(Post::query().only_deleted().count(db).await?, 1);
    assert!(matches!(Post::find(world.second.id, db).await, Err(Error::NotFound { .. })));
    // A stale copy cannot soft delete: the lock is checked.
    assert!(matches!(world.second.clone().delete(db).await, Err(Error::Stale { .. } | Error::NotFound { .. })));
    // `reload` reads the row whatever its marker.
    assert_eq!(world.second.reload(db).await?.deleted_at, Some(at(T1)));

    // -- dependents of a soft delete: soft children soft, plain children really deleted
    //    (`first` has two comments and two notes).
    clock.0.store(T2, Ordering::SeqCst);
    world.first.clone().delete(db).await?;
    assert_eq!(Comment::query().count(db).await?, 1, "plain dependent is deleted for real");
    assert_eq!(Note::query().count(db).await?, 0, "every note is marked by now");
    let notes = Note::query().only_deleted().order_by(Note::id).all(db).await?;
    assert_eq!(
        notes.iter().map(|n| (n.body.as_str(), n.deleted_at)).collect::<Vec<_>>(),
        vec![("n1", Some(at(T2))), ("n2", Some(at(T2))), ("n3", Some(at(T1)))],
        "`second`'s note went with it at T1, `first`'s two at T2"
    );

    // -- the partial unique index (§10.3) frees a deleted post's title, and holds a live one's
    let again = Post::new().author_id(world.ann.id).title("Second").create(db).await?;
    assert_eq!(again.title, "Second");
    assert!(matches!(
        Post::new().author_id(world.ann.id).title("Second").create(db).await,
        Err(Error::UniqueViolation(_))
    ));
    again.force_delete(db).await?;
    assert_eq!(Post::query().only_deleted().filter(Post::title.eq("Second")).count(db).await?, 1);
    assert_eq!(Post::query().with_deleted().filter(Post::title.eq("Second")).count(db).await?, 1);
    // -- restore clears the marker and sets updated_at; the version is bumped again
    clock.0.store(T2 + 60, Ordering::SeqCst);
    let restored = world.second.clone().reload(db).await?.restore(db).await?;
    assert_eq!(restored.deleted_at, None);
    let stored = Post::find(world.second.id, db).await?;
    assert_eq!(stored.deleted_at, None);
    assert_eq!(stored.updated_at, at(T2 + 60));
    assert_eq!(stored.lock_version, 2);
    assert_eq!(Post::query().count(db).await?, 2);

    // -- delete_all: one UPDATE of the live rows that match
    clock.0.store(T2 + 120, Ordering::SeqCst);
    take(&log);
    let n = Post::filter(Post::author_id.eq(world.ann.id)).delete_all(db).await?;
    assert_eq!(n, 1, "`first` is already marked; only `second` is");
    sent(
        db,
        &log,
        r#"UPDATE "so_posts" SET "deleted_at" = ?, "updated_at" = ?, "lock_version" = "so_posts"."lock_version" + ? WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" = ?"#,
        r#"UPDATE "so_posts" SET "deleted_at" = $1, "updated_at" = $2, "lock_version" = "so_posts"."lock_version" + $3 WHERE "so_posts"."deleted_at" IS NULL AND "so_posts"."author_id" = $4"#,
    );
    let marked = Post::query().only_deleted().order_by(Post::id).all(db).await?;
    assert_eq!(titles(&marked), ["First", "Second"]);
    assert_eq!(marked[1].deleted_at, Some(at(T2 + 120)));
    assert_eq!(marked[1].updated_at, at(T2 + 120));
    assert_eq!(marked[0].deleted_at, Some(at(T2)), "the earlier marker is not overwritten");

    // -- delete_all with no filter needs all_rows even though the soft term is on the query
    assert!(matches!(
        Post::query().delete_all(db).await,
        Err(Error::UnfilteredWrite { .. })
    ));
    assert!(matches!(
        Post::query().change().title("x").update_all(db).await,
        Err(Error::UnfilteredWrite { .. })
    ));

    // -- update_all touches live rows only
    take(&log);
    let n = Post::filter(Post::author_id.eq(world.ann.id)).change().title("changed").update_all(db).await?;
    assert_eq!(n, 0, "both of Ann's posts are soft-deleted");
    let n = Post::filter(Post::author_id.eq(world.ben.id)).change().title("Third!").update_all(db).await?;
    assert_eq!(n, 1);
    let statements = take(&log);
    assert_eq!(statements.len(), 2);
    assert!(
        statements[1].contains(r#""so_posts"."deleted_at" IS NULL"#) && statements[1].starts_with("UPDATE"),
        "{}",
        statements[1]
    );
    assert_eq!(Post::find(world.third.id, db).await?.title, "Third!");
    assert_eq!(
        Post::query().only_deleted().change().title("zombie").update_all(db).await?,
        2,
        "only_deleted lifts the filter for a write too"
    );
    assert_eq!(
        Post::query().with_deleted().filter(Post::title.eq("zombie")).count(db).await?,
        2
    );

    // -- preload, association load, count of a relation
    let ann = Author::query().with(Author::posts).filter(Author::id.eq(world.ann.id)).one(db).await?;
    assert!(ann.posts().is_empty(), "both posts are soft-deleted");
    let with = Author::query()
        .with(Author::posts.with_deleted())
        .filter(Author::id.eq(world.ann.id))
        .one(db)
        .await?;
    assert_eq!(with.posts().len(), 2);
    assert_eq!(world.ann.related(Author::posts).count(db).await?, 0);
    assert_eq!(
        world.ann.related(Author::posts).with_deleted().count(db).await?,
        2
    );
    // join and any/exists
    let joined = Author::query().join(Author::posts).select(Author::id).all(db).await?;
    assert_eq!(joined, vec![world.ben.id], "only Ben has a live post");
    assert_eq!(
        Author::filter(Author::posts.exists()).select(Author::name).all(db).await?,
        vec!["Ben".to_owned()]
    );
    assert_eq!(
        Author::filter(Author::posts.any(Post::title.eq("zombie"))).count(db).await?,
        0
    );

    // -- force_delete really deletes (a marked row too); dependents go for real
    let doomed = Post::query().with_deleted().filter(Post::id.eq(world.first.id)).one(db).await?;
    doomed.force_delete(db).await?;
    assert_eq!(Post::query().with_deleted().filter(Post::id.eq(world.first.id)).count(db).await?, 0);
    assert_eq!(
        Note::query().with_deleted().filter(Note::post_id.eq(world.first.id)).count(db).await?,
        0,
        "the soft-deleted notes of a force-deleted post go too"
    );
    // force_delete_all keeps the query's filter: live rows only, a real DELETE.
    assert_eq!(
        Note::query().with_deleted().count(db).await?,
        1,
        "n3 is left: `first`'s notes went with their post"
    );
    Note::new().post_id(world.second.id).body("n4").create(db).await?;
    assert_eq!(Note::filter(Note::body.eq("n4")).delete_all(db).await?, 1);
    assert_eq!(Note::query().count(db).await?, 0);
    assert_eq!(Note::query().only_deleted().count(db).await?, 2);
    take(&log);
    assert_eq!(Note::filter(Note::body.eq("n4")).force_delete_all(db).await?, 0, "marked rows are outside the query");
    sent(
        db,
        &log,
        r#"DELETE FROM "so_notes" WHERE "so_notes"."deleted_at" IS NULL AND "so_notes"."body" = ?"#,
        r#"DELETE FROM "so_notes" WHERE "so_notes"."deleted_at" IS NULL AND "so_notes"."body" = $1"#,
    );
    assert_eq!(Note::query().with_deleted().count(db).await?, 2);
    assert_eq!(
        Note::filter(Note::body.eq("n4")).with_deleted().force_delete_all(db).await?,
        1
    );
    assert_eq!(Note::query().with_deleted().count(db).await?, 1);
    Ok(())
}

/// `#[model(default_scope = f)]` and the soft-delete filter compose: both apply, and
/// `unscoped()` lifts the default scope only (D215).
async fn composition(db: &Db) -> Result<()> {
    for (owner, body) in [("me", "a"), ("me", "b"), ("you", "c")] {
        Memo::new().owner(owner).body(body).create(db).await?;
    }
    assert_eq!(Memo::query().count(db).await?, 2);
    assert_eq!(Memo::filter(Memo::body.eq("a")).delete_all(db).await?, 1);
    assert_eq!(Memo::query().count(db).await?, 1);
    assert_eq!(Memo::query().with_deleted().count(db).await?, 2, "still `mine`");
    assert_eq!(Memo::unscoped().count(db).await?, 2, "unscoped keeps `deleted_at IS NULL`");
    assert_eq!(Memo::unscoped().with_deleted().count(db).await?, 3);
    assert_eq!(Memo::query().only_deleted().count(db).await?, 1);
    assert_eq!(
        Memo::query().with_deleted().order_by(Memo::id).select(Memo::body).all(db).await?,
        vec!["a".to_owned(), "b".to_owned()]
    );
    Ok(())
}

/// The guide's page (§115): delete, find, with/only deleted, restore, force delete.
async fn guide_soft_delete(db: &Db, world: &World) -> Result<()> {
    let note = Note::new().post_id(world.third.id).body("guide").create(db).await?;
    note.clone().delete(db).await?;
    assert!(matches!(Note::find(note.id, db).await, Err(Error::NotFound { .. })));
    assert_eq!(Note::filter(Note::post_id.eq(world.third.id)).with_deleted().count(db).await?, 1);
    let marked = Note::filter(Note::post_id.eq(world.third.id)).only_deleted().one(db).await?;
    assert!(marked.deleted_at.is_some());
    let back = marked.restore(db).await?;
    assert_eq!(back.deleted_at, None);
    assert_eq!(Note::find(note.id, db).await?.body, "guide");
    back.force_delete(db).await?;
    assert_eq!(Note::filter(Note::post_id.eq(world.third.id)).with_deleted().count(db).await?, 0);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], clock: &Moving) -> Result<()> {
    let world = seed(db, ddl, clock).await?;
    snapshots(db, &world).await?;
    behaviour(db, &world, clock).await?;
    composition(db).await?;
    guide_soft_delete(db, &world).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let clock = Moving(Arc::new(AtomicI64::new(T0)));
    let db = connect("sqlite::memory:", &clock).await?;
    every_check(&db, &SQLITE_DDL, &clock).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("so_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let clock = Moving(Arc::new(AtomicI64::new(T0)));
    let db = connect(&url, &clock).await?;
    every_check(&db, &POSTGRES_DDL, &clock).await?;
    for statement in [
        "DROP TABLE so_notes",
        "DROP TABLE so_comments",
        "DROP TABLE so_posts",
        "DROP TABLE so_authors",
        "DROP TABLE so_memos",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
