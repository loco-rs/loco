//! KPI 12 relation coverage (D924): every relation feature once, on one executor, run in the
//! contexts that matter for connection handling: the pool, a transaction, savepoints, a pool
//! of one connection and a current-thread runtime. SQLite always; PostgreSQL when
//! `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Isolation, TxOptions};

#[model(table_name = "kr_authors")]
#[has_many(posts: Post, dependent = delete)]
#[has_many(tags: Tag, through = posts, source = tags)]
#[has_one(profile: Profile, dependent = nullify)]
#[has_one(badge: Badge, through = profile)]
pub struct Author {
    pub id: Id<Author>,
    pub owner: String,
    pub name: String,
    #[column(default)]
    pub posts_count: i64,
}

#[model(table_name = "kr_posts")]
#[belongs_to(author: Author, counter_cache = posts_count)]
#[has_many(taggings: Tagging, dependent = delete_all)]
#[has_many(tags: Tag, through = taggings)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "kr_tags")]
#[has_many(taggings: Tagging, dependent = restrict)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "kr_taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "kr_profiles")]
#[belongs_to(author: Author)]
#[has_one(badge: Badge)]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Option<Id<Author>>,
    pub bio: String,
}

#[model(table_name = "kr_badges")]
#[belongs_to(profile: Profile)]
pub struct Badge {
    pub id: Id<Badge>,
    pub profile_id: Id<Profile>,
    pub label: String,
}

fn ddl(sqlite: bool) -> Vec<String> {
    let (pk, int, text) = if sqlite {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT")
    } else {
        ("bigserial PRIMARY KEY", "bigint", "text")
    };
    vec![
        format!("CREATE TABLE kr_authors (id {pk}, owner {text} NOT NULL, name {text} NOT NULL, posts_count {int} NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE kr_posts (id {pk}, author_id {int} NOT NULL REFERENCES kr_authors(id), title {text} NOT NULL)"),
        format!("CREATE TABLE kr_tags (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE kr_taggings (id {pk}, post_id {int} NOT NULL REFERENCES kr_posts(id), tag_id {int} NOT NULL REFERENCES kr_tags(id))"),
        format!("CREATE TABLE kr_profiles (id {pk}, author_id {int} REFERENCES kr_authors(id), bio {text} NOT NULL)"),
        format!("CREATE TABLE kr_badges (id {pk}, profile_id {int} NOT NULL REFERENCES kr_profiles(id), label {text} NOT NULL)"),
    ]
}

trait Rel:
    Writes<Author>
    + Writes<Post>
    + Writes<Tag>
    + Writes<Tagging>
    + Writes<Profile>
    + Writes<Badge>
    + Executor
{
}
impl<E> Rel for E where
    E: Writes<Author>
        + Writes<Post>
        + Writes<Tag>
        + Writes<Tagging>
        + Writes<Profile>
        + Writes<Badge>
        + Executor
{
}

/// Every relation feature once. `owner` keeps this run's authors apart from any other run.
async fn battery(ex: &impl Rel, owner: &str) -> Result<()> {
    let mine = || Author::filter(Author::owner.eq(owner));

    let ann = Author::new()
        .set(Author::owner, owner)
        .set(Author::name, "ann")
        .create()
        .on(ex)
        .await?;
    let bob = Author::new()
        .set(Author::owner, owner)
        .set(Author::name, "bob")
        .create()
        .on(ex)
        .await?;
    assert_eq!(ann.posts_count, 0);

    // rel.create_child + rel.counter_cache
    let p1 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "p1")
        .create()
        .on(ex)
        .await?;
    let p2 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "p2")
        .create()
        .on(ex)
        .await?;
    let p3 = Post::new()
        .set(Post::author_id, bob.id)
        .set(Post::title, "p3")
        .create()
        .on(ex)
        .await?;
    assert_eq!(Author::find(ann.id).on(ex).await?.posts_count, 2);
    assert_eq!(Author::find(bob.id).on(ex).await?.posts_count, 1);
    assert_eq!(
        mine()
            .filter(Author::posts.related_count().eq(2))
            .count()
            .on(ex)
            .await?,
        1
    );

    // rel.attach (a join row) for the many-to-many and has_many through
    let red = Tag::new().set(Tag::name, "red").create().on(ex).await?;
    let blue = Tag::new().set(Tag::name, "blue").create().on(ex).await?;
    for (p, t) in [
        (p1.id, red.id),
        (p1.id, blue.id),
        (p2.id, red.id),
        (p3.id, blue.id),
    ] {
        Tagging::new()
            .set(Tagging::post_id, p)
            .set(Tagging::tag_id, t)
            .create()
            .on(ex)
            .await?;
    }

    // rel.has_one + rel.has_one_through
    let profile = Profile::new()
        .set(Profile::author_id, Some(ann.id))
        .set(Profile::bio, "hi")
        .create()
        .on(ex)
        .await?;
    Badge::new()
        .set(Badge::profile_id, profile.id)
        .set(Badge::label, "gold")
        .create()
        .on(ex)
        .await?;

    // rel.has_many, rel.has_many_through, rel.has_one, rel.has_one_through preloads
    let authors = Author::query()
        .filter(Author::owner.eq(owner))
        .includes(Author::posts.order(Post::id))
        .includes(Author::tags)
        .includes(Author::profile)
        .includes(Author::badge)
        .order(Author::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(authors.len(), 2);
    assert_eq!(
        authors[0]
            .posts()
            .iter()
            .map(|p| p.title.as_str())
            .collect::<Vec<_>>(),
        ["p1", "p2"]
    );
    assert_eq!(authors[0].tags().len(), 3);
    assert_eq!(authors[0].profile().map(|p| p.bio.as_str()), Some("hi"));
    assert_eq!(authors[0].badge().map(|b| b.label.as_str()), Some("gold"));
    assert!(authors[1].profile().is_none());
    assert!(authors[1].badge().is_none());

    // rel.belongs_to, rel.many_to_many preloads
    let posts = Post::query()
        .filter(Post::author_id.in_list([ann.id, bob.id]))
        .includes(Post::author)
        .includes(Post::tags.order(Tag::name))
        .order(Post::id)
        .all()
        .on(ex)
        .await?;
    assert_eq!(posts[0].author().name, "ann");
    assert_eq!(posts[2].author().name, "bob");
    assert_eq!(
        posts[0]
            .tags()
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>(),
        ["blue", "red"]
    );

    // rel.where_has: authors that have a post tagged red
    let mut red_authors = mine()
        .joins(Author::tags)
        .filter(Tag::name.eq("red"))
        .ids()
        .on(ex)
        .await?;
    red_authors.dedup();
    assert_eq!(red_authors, [ann.id]);

    // rel.counter_cache on delete, rel.detach (drop a join row through its post)
    p2.clone().destroy().on(ex).await?;
    assert_eq!(Author::find(ann.id).on(ex).await?.posts_count, 1);
    assert_eq!(
        Tagging::filter(Tagging::post_id.eq(p2.id))
            .count()
            .on(ex)
            .await?,
        0
    );

    // rel.dependent_nullify: the profile survives its author, unlinked
    // rel.dependent_delete: the author's posts (and their taggings) go with it
    Author::find(ann.id).on(ex).await?.destroy().on(ex).await?;
    assert_eq!(
        Post::filter(Post::author_id.eq(ann.id))
            .count()
            .on(ex)
            .await?,
        0
    );
    assert_eq!(
        Tagging::filter(Tagging::post_id.eq(p1.id))
            .count()
            .on(ex)
            .await?,
        0
    );
    let profile = Profile::find(profile.id).on(ex).await?;
    assert_eq!(profile.author_id, None);

    // clean up what the dependents did not
    Badge::filter(Badge::profile_id.eq(profile.id))
        .delete_all()
        .on(ex)
        .await?;
    profile.destroy().on(ex).await?;
    Author::find(bob.id).on(ex).await?.destroy().on(ex).await?;
    Tag::filter(Tag::id.in_list([red.id, blue.id]))
        .delete_all()
        .on(ex)
        .await?;
    assert_eq!(mine().count().on(ex).await?, 0);
    let _ = (p1, p3);
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12r_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    if name != "stmt" && name != "tz" {
        let db = Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap();
        for s in ddl(true) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("sqlite", db));
    }
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kr_{name}");
        raw::execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {schema}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        for s in ddl(false) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    // Boxed: an unoptimized build lays the whole battery future out in every enclosing
    // poll frame, and five nested transactions outgrow a test thread's 2 MiB stack (D1831).
    ($ex:expr, $owner:expr;) => { Box::pin(battery($ex, $owner)).await };
    ($ex:expr, $owner:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x, $owner; $($rest)*) }).await
    };
}

#[tokio::test]
async fn rel_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        battery(&db, d).await.unwrap();
    }
}

#[tokio::test]
async fn rel_tx() {
    for (d, db) in each_db("tx", |o| o).await {
        nest!(&db, d; t).unwrap();
    }
}

#[tokio::test]
async fn rel_savepoint_d1() {
    for (d, db) in each_db("sp1", |o| o).await {
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test]
async fn rel_savepoint_d2() {
    for (d, db) in each_db("sp2", |o| o).await {
        nest!(&db, d; t s1 s2).unwrap();
    }
}

#[tokio::test]
async fn rel_savepoint_d5() {
    for (d, db) in each_db("sp5", |o| o).await {
        nest!(&db, d; t s1 s2 s3 s4 s5).unwrap();
    }
}

#[tokio::test]
async fn rel_pool_size_1() {
    for (d, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn rel_rt_current_thread() {
    for (d, db) in each_db("rtc", |o| o).await {
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

// ---- the remaining contexts of the maturity space (D2026)

async fn at_isolation(name: &str, level: Isolation) {
    for (d, db) in each_db(name, |o| o).await {
        if d != "postgres" {
            continue;
        }
        db.transaction_with(
            TxOptions::new().isolation(level),
            async |tx| -> Result<()> { battery(tx, d).await },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn rel_tx_repeatable_read() {
    at_isolation("rr", Isolation::RepeatableRead).await;
}

#[tokio::test]
async fn rel_tx_serializable() {
    at_isolation("ser", Isolation::Serializable).await;
}

#[tokio::test]
async fn rel_stmt_timeout() {
    let opts = |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_secs(20)));
    for (d, db) in each_db("stmt", opts).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test]
async fn rel_sqlite_wal() {
    for (d, db) in each_db("wal", |o| o).await {
        if d != "sqlite" {
            continue;
        }
        let (mode,) = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, "wal");
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test]
async fn rel_sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    battery(&db, "sqlite").await.unwrap();
    nest!(&db, "sqlite"; t s1).unwrap();
}

#[tokio::test]
async fn rel_pg_schema() {
    for (d, db) in each_db("pgs", |o| o).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        let (schema,) = raw::query::<(String,)>("SELECT current_schema()")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(schema, "kr_pgs");
    }
}

#[tokio::test]
async fn rel_tz_non_utc() {
    let tz = |o: ConnectOptions| {
        o.session_variable(
            "TimeZone",
            loco_orm::SessionValue::Text("Asia/Kolkata".into()),
        )
    };
    for (d, db) in each_db("tz", tz).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        nest!(&db, d; t s1).unwrap();
    }
}

#[tokio::test]
async fn rel_stmt_cache_evict() {
    for (d, db) in each_db("evict", |o| o.statement_cache_capacity(8)).await {
        for i in 0..200i64 {
            let (n,) = raw::query::<(i64,)>(&format!(
                "SELECT count(*) FROM kr_tags WHERE id > {}",
                -i - 1
            ))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
            assert_eq!(n, 0);
        }
        battery(&db, d).await.unwrap();
    }
}

async fn concurrent(n: usize, name: &str) {
    for (d, db) in each_db(name, |o| o).await {
        let mut tasks = Vec::new();
        for i in 0..n {
            let db = db.clone();
            let owner = format!("{d}-{i}");
            tasks.push(tokio::spawn(async move {
                battery(&db, &owner).await?;
                db.transaction(async |tx| battery(tx, &format!("{owner}-tx")).await)
                    .await
            }));
        }
        for t in tasks {
            t.await.unwrap().unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rel_conc_2() {
    concurrent(2, "c2").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rel_conc_8() {
    concurrent(8, "c8").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rel_conc_32() {
    concurrent(32, "c32").await;
}

// ---- D2027: the relation battery after a failed statement, and under a cancelled transaction

#[tokio::test]
async fn rel_tx_failed() {
    for (d, db) in each_db("txf", |o| o).await {
        // a failing statement inside a savepoint is isolated; the outer transaction carries on
        db.transaction(async |tx| -> Result<()> {
            let inner: Result<()> = tx
                .transaction(async |sp| {
                    raw::execute("SELECT * FROM kr_no_such_table")
                        .run()
                        .on(sp)
                        .await?;
                    Ok(())
                })
                .await;
            assert!(inner.is_err());
            battery(tx, d).await
        })
        .await
        .unwrap();
        // and a failure that is not isolated rolls the whole transaction back
        let before = Author::all().on(&db).await.unwrap().len();
        let outcome: Result<()> = db
            .transaction(async |tx| {
                Author::new()
                    .set(Author::owner, "kr-gone")
                    .set(Author::name, "x")
                    .create()
                    .on(tx)
                    .await?;
                raw::execute("SELECT * FROM kr_no_such_table")
                    .run()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await;
        assert!(outcome.is_err());
        assert_eq!(Author::all().on(&db).await.unwrap().len(), before);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rel_cancel() {
    for (d, db) in each_db("cancel", |o| o.max_connections(1)).await {
        for k in 0..20u32 {
            let mut body = Box::pin(db.transaction(async |tx| -> Result<()> {
                battery(tx, &format!("{d}c")).await?;
                raw::execute("SELECT * FROM kr_no_such_table")
                    .run()
                    .on(tx)
                    .await?;
                Ok(())
            }));
            let mut polls = 0u32;
            std::future::poll_fn(|cx| {
                use std::future::Future;
                if polls >= k {
                    return std::task::Poll::Ready(());
                }
                polls += 1;
                match body.as_mut().poll(cx) {
                    std::task::Poll::Ready(_) => std::task::Poll::Ready(()),
                    std::task::Poll::Pending => {
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    }
                }
            })
            .await;
            drop(body);
            // the single connection is back and nothing half-written survives
            assert_eq!(
                Author::filter(Author::owner.eq(format!("{d}c")))
                    .count()
                    .on(&db)
                    .await
                    .unwrap(),
                0,
                "{d} k={k}"
            );
        }
        battery(&db, d).await.unwrap();
    }
}
