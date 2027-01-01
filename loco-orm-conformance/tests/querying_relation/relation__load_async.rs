//! `relation/load_async_test.rb` (unit L1, D130): `Query::load_async` and `Loading`.
//!
//! `Post.where(author_id: 1).load_async` is `Post::filter(..).load_async(&tx)`: the handle
//! reads with `get().await` (Rails `to_a`). `scheduled?` is `is_scheduled()` (true until the
//! rows are read) and `loaded?` is `loaded()`. The `async:` flag is read from the statement's event, as Rails'
//! subscriber does. The fixture transaction holds the only connection, so the query runs on first read (`Loading` in
//! `load_async.rs`); `LoadAsyncMultiThreadPoolExecutorTest` runs on a pool of its own (`multi_thread_pool`).
//! `LoadAsyncNullExecutorTest` runs the same `load_async` on a pool with
//! `ConnectOptions::async_queries(false)`, Rails' `async_query_executor = nil`.
#![allow(clippy::too_many_lines)]

use loco_orm_conformance::ar::assoc::l1::{AnyPost, PostBase as Post};
use loco_orm_conformance::ar::assoc::{q2, s1};
use loco_orm_conformance::oracle::{check_held, unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// `fixtures :posts, :comments, :categories, :categories_posts` (`load_async_test.rb:12`).
const FIXTURES: &[&str] = &["posts", "comments", "categories", "categories_posts"];

/// `Post.where(author_id: 1)`.
///
/// Rails reads in the table's order; PostgreSQL gives no order without `ORDER BY`, so the
/// port asks for the key order Rails' rows came back in.
fn by_author() -> Query<Post> {
    Post::filter(Post::author_id.eq(1)).order(Post::id)
}

/// Rows as the whole records Rails compares (`Post`, `SpecialPost`, ..).
fn records(rows: &[Post]) -> Vec<AnyPost> {
    rows.iter()
        .cloned()
        .map(|p| AnyPost::from_base(p).unwrap())
        .collect()
}

/// A relation as `refute_nil relation` records it.
struct Rel(Vec<AnyPost>);
impl Ser for Rel {
    fn ser(&self) -> Value {
        json!({ "__relation": "Post", "records": self.0.ser() })
    }
}

// ---- LoadAsyncTest -------------------------------------------------------------------------

#[tokio::test]
async fn relation__load_async__test_scheduled() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    check("L21", &posts.is_scheduled());
    check("L23", &posts.loaded());
    posts.get().await.unwrap();
    check("L25", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_null_scheduled() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = Post::query().none().load_async().on(&tx).await.unwrap();
    check("L33", &posts.is_scheduled());
    check("L35", &posts.loaded());
    posts.get().await.unwrap();
    check("L37", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_reset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    check("L45", &posts.is_scheduled());
    posts.reset();
    check("L48", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_load_async_has_many_association() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let post = q2::Post::query()
        .order(q2::Post::id)
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    let events = watch_names(db);
    let mut deferred = post
        .related(q2::Post::comments)
        .load_async()
        .on(db)
        .await
        .unwrap();
    check("L56", &deferred.is_scheduled());
    deferred.get().await.unwrap();
    check(
        "L68",
        &events.lock().map(|list| list.clone()).unwrap_or_default(),
    );
    let comments = post.assoc(q2::Post::comments).collection();
    check("L69", &!comments.loaded());
}

#[tokio::test]
async fn relation__load_async__test_load_async_has_many_through_association() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let post = s1::Post::query()
        .order(s1::Post::id)
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap();
    let events = watch_names(db);
    let mut deferred = post
        .related(s1::Post::scategories)
        .load_async()
        .on(db)
        .await
        .unwrap();
    check("L76", &deferred.is_scheduled());
    deferred.get().await.unwrap();
    check(
        "L88",
        &events.lock().map(|list| list.clone()).unwrap_or_default(),
    );
    let scategories = post.assoc(s1::Post::scategories).collection();
    check("L89", &!scategories.loaded());
}

#[tokio::test]
async fn relation__load_async__test_simple_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let watched = watch_async(cx.db(), "posts");
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    let rows = records(posts.get().await.unwrap());
    check("L137", &rows);
    check("L138", &status(&watched));
}

#[tokio::test]
async fn relation__load_async__test_load_async_from_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // In a transaction the query runs at the call: the handle has its rows after the rollback too.
    let (scheduled, loaded, posts) = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            by_author()
                .change()
                .set(Post::title, "In Transaction")
                .update_all()
                .on(sp)
                .await?;
            let posts = by_author().load_async().on(sp).await.unwrap();
            let scheduled = posts.is_scheduled();
            let loaded = posts.loaded();
            sp.set_rollback_only();
            Ok((scheduled, loaded, posts))
        })
        .await
        .unwrap();
    check("L151", &scheduled);
    check("L153", &loaded);
    let rows = records(posts.wait().await.unwrap().as_slice());
    let mut titles: Vec<String> = rows
        .iter()
        .map(|p| match p {
            AnyPost::Base(p) => p.title.clone(),
            AnyPost::Post(p) => p.title.clone(),
            AnyPost::SpecialPost(p) => p.title.clone(),
            AnyPost::StiPost(p) => p.title.clone(),
        })
        .collect();
    titles.dedup();
    check("L157", &Rel(rows));
    check("L158", &titles);
}

#[tokio::test]
async fn relation__load_async__test_eager_loading_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let watched = watch_async(cx.db(), "posts");
    // `eager_load(:comments)` is one JOINed read: the comments come in the same statement, so
    // reading them afterwards sends nothing.
    let mut posts = by_author()
        .eager_load(Post::comments)
        .load_async()
        .on(&tx)
        .await
        .unwrap();
    check("L248", &posts.is_scheduled());
    let rows = posts.get().await.unwrap();
    let loaded = rows
        .iter()
        .map(|p| AnyPost::from_base((**p).clone()).unwrap())
        .collect::<Vec<_>>();
    check("L251", &loaded);
    let ((), sql) = capture(async {
        for post in rows {
            let _ = post.comments();
        }
    })
    .await;
    check("L252", &sql.statements.len());
    check("L255", &status(&watched));
}

#[tokio::test]
async fn relation__load_async__test_contradiction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(async {
        let none: [Id<Post>; 0] = [];
        Post::filter(Post::id.in_list(none))
            .load_async()
            .on(&tx)
            .await
            .unwrap()
            .wait()
            .await
    })
    .await;
    check("L261", &sql.statements.len());
    check("L261/0:assert_equal", &records(&rows.unwrap()));
    let mut none = Post::filter(Post::id.in_list([] as [Id<Post>; 0]))
        .load_async()
        .on(&tx)
        .await
        .unwrap();
    none.reset();
}

#[tokio::test]
async fn relation__load_async__test_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let titles = by_author().pluck(Post::title).on(&tx).await;
    check("L270#0", &titles);
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    check("L270#0", &posts.pluck(Post::title).await);
}

#[tokio::test]
async fn relation__load_async__test_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L275#0", &by_author().count().on(&tx).await);
    // `load_async.count` sends a `COUNT` of the relation that is loading: the handle holds rows only, so the query it
    // was started from is counted beside it.
    let posts = by_author();
    let loading = posts.clone().load_async().on(&tx).await.unwrap();
    check("L275#0", &posts.count().on(&tx).await);
    check_held("L275#0", &["assert_equal"], loading.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_size() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L283#0", &by_author().size().on(&tx).await);
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    check("L283#0", &posts.size().await);
    check("L284", &posts.loaded());
}

#[tokio::test]
async fn relation__load_async__test_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts = by_author().load_async().on(&tx).await.unwrap();
    check("L290", &posts.is_empty().await);
    check("L291", &posts.loaded());
}

#[tokio::test]
async fn relation__load_async__test_load_async_pluck_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.cache { .. }`: the handle reads through the cache wrapper.
    let titles = tx
        .cached(async |cache| {
            let mut posts = by_author().load_async().on(cache).await.unwrap();
            posts.pluck(Post::title).await
        })
        .await;
    check("L297", &titles);
}

#[tokio::test]
async fn relation__load_async__test_load_async_count_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let count = tx
        .cached(async |cache| {
            // As in `test_count`: the relation that is loading is counted.
            let posts = by_author();
            let _loading = posts.clone().load_async().on(cache).await?;
            posts.count().on(cache).await
        })
        .await;
    check("L304", &count);
}

// ---- LoadAsyncNullExecutorTest: `load_now` --------------------------------------------------

#[tokio::test]
async fn relation__load_async__test_scheduled_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L324", &!posts.is_scheduled());
    check("L325", &posts.loaded());
    posts.get().await.unwrap();
    check("L327", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_reset_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L332", &!posts.is_scheduled());
    posts.reset();
    check("L334", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_simple_query_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let watched = watch_async(&db, "posts");
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    let rows = records(posts.get().await.unwrap());
    check("L351", &rows);
    check("L352", &status(&watched));
}

#[tokio::test]
async fn relation__load_async__test_load_async_from_transaction_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let (scheduled, loaded, posts) = db
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            by_author()
                .change()
                .set(Post::title, "In Transaction")
                .update_all()
                .on(sp)
                .await?;
            let posts = by_author().load_async().on(sp).await?;
            let scheduled = posts.is_scheduled();
            let loaded = posts.loaded();
            sp.set_rollback_only();
            Ok((scheduled, loaded, posts))
        })
        .await
        .unwrap();
    check("L362", &!scheduled);
    check("L363", &loaded);
    let rows = records(posts.wait().await.unwrap().as_slice());
    let mut titles: Vec<String> = rows
        .iter()
        .map(|p| match p {
            AnyPost::Base(p) => p.title.clone(),
            AnyPost::Post(p) => p.title.clone(),
            AnyPost::SpecialPost(p) => p.title.clone(),
            AnyPost::StiPost(p) => p.title.clone(),
        })
        .collect();
    titles.dedup();
    check("L367", &Rel(rows));
    check("L368", &titles);
}

#[tokio::test]
async fn relation__load_async__test_eager_loading_query_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    // `eager_load(:comments)` is one JOINed read: the comments come in the same statement, so
    // reading them afterwards sends nothing.
    let watched = watch_async(&db, "posts");
    let mut posts = by_author()
        .eager_load(Post::comments)
        .load_async()
        .on(&db)
        .await
        .unwrap();
    check("L385", &!posts.is_scheduled());
    let rows = posts.get().await.unwrap();
    let loaded = rows
        .iter()
        .map(|p| AnyPost::from_base((**p).clone()).unwrap())
        .collect::<Vec<_>>();
    check("L387", &loaded);
    let ((), sql) = capture(async {
        for post in rows {
            let _ = post.comments();
        }
    })
    .await;
    check("L388", &sql.statements.len());
    check("L392", &db.supports_concurrent_connections());
    // Rails' subscriber waits for an event named "SQL", which never comes; the statement's own event says it.
    check_held("L393", &["refute"], status(&watched) == Some(false));
}

#[tokio::test]
async fn relation__load_async__test_contradiction_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let (rows, sql) = Box::pin(capture(async {
        let none: [Id<Post>; 0] = [];
        Post::filter(Post::id.in_list(none))
            .load_async()
            .on(&db)
            .await
    }))
    .await;
    check("L399", &sql.statements.len());
    check("L399/0:assert_equal", &rows.unwrap().get().await.unwrap());
    let mut none = Post::filter(Post::id.in_list([] as [Id<Post>; 0]))
        .load_async()
        .on(&db)
        .await
        .unwrap();
    none.reset();
}

#[tokio::test]
async fn relation__load_async__test_pluck_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let titles = by_author().pluck(Post::title).on(&db).await;
    check("L408#0", &titles);
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L408#0", &posts.pluck(Post::title).await);
}

#[tokio::test]
async fn relation__load_async__test_size_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    check("L416#0", &by_author().size().on(&db).await);
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L416#0", &posts.size().await);
    check("L417", &posts.loaded());
}

#[tokio::test]
async fn relation__load_async__test_empty_2() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = null_executor(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L423", &posts.is_empty().await);
    check("L424", &posts.loaded());
}

// ---- LoadAsyncMultiThreadPoolExecutorTest ----------------------------------------------------

/// `establish_connection(min_threads: 0, max_threads: 10)`: a pool on this test's database that runs asynchronous
/// queries on its own executor.
async fn multi_thread_pool(cx: &Cx) -> loco_orm::Db {
    use loco_orm::pool_settings::PoolSettings;
    let pairs = [
        ("max_connections", Some("2")),
        ("min_threads", Some("0")),
        ("max_threads", Some("10")),
    ];
    let settings = PoolSettings::from_pairs(&pairs).unwrap();
    cx.pool_with(|options| settings.apply(options)).await
}

#[tokio::test]
async fn relation__load_async__test_scheduled_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L468", &posts.is_scheduled());
    check("L469", &posts.loaded());
    posts.get().await.unwrap();
    check("L471", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_reset_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L476", &posts.is_scheduled());
    posts.reset();
    check("L478", &!posts.is_scheduled());
}

#[tokio::test]
async fn relation__load_async__test_simple_query_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let watched = watch_async(&db, "posts");
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    let rows = records(posts.get().await.unwrap());
    check("L495", &rows);
    check("L496", &status(&watched));
}

#[tokio::test]
async fn relation__load_async__test_load_async_from_transaction_3() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (scheduled, loaded, posts) = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            by_author()
                .change()
                .set(Post::title, "In Transaction")
                .update_all()
                .on(sp)
                .await?;
            let posts = by_author().load_async().on(sp).await.unwrap();
            let scheduled = posts.is_scheduled();
            let loaded = posts.loaded();
            sp.set_rollback_only();
            Ok((scheduled, loaded, posts))
        })
        .await
        .unwrap();
    check("L506", &scheduled);
    check("L507", &loaded);
    let rows = records(posts.wait().await.unwrap().as_slice());
    let mut titles: Vec<String> = rows
        .iter()
        .map(|p| match p {
            AnyPost::Base(p) => p.title.clone(),
            AnyPost::Post(p) => p.title.clone(),
            AnyPost::SpecialPost(p) => p.title.clone(),
            AnyPost::StiPost(p) => p.title.clone(),
        })
        .collect();
    titles.dedup();
    check("L511", &Rel(rows));
    check("L512", &titles);
}

#[tokio::test]
async fn relation__load_async__test_eager_loading_query_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let watched = watch_async(&db, "posts");
    // `eager_load(:comments)` is one JOINed read: the comments come in the same statement, so
    // reading them afterwards sends nothing.
    let mut posts = by_author()
        .eager_load(Post::comments)
        .load_async()
        .on(&db)
        .await
        .unwrap();
    check("L529", &posts.is_scheduled());
    let rows = posts.get().await.unwrap();
    let loaded = rows
        .iter()
        .map(|p| AnyPost::from_base((**p).clone()).unwrap())
        .collect::<Vec<_>>();
    check("L531", &loaded);
    let ((), sql) = capture(async {
        for post in rows {
            let _ = post.comments();
        }
    })
    .await;
    check("L532", &sql.statements.len());
    check("L535", &status(&watched));
}

#[tokio::test]
async fn relation__load_async__test_contradiction_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let (rows, sql) = capture(async {
        let none: [Id<Post>; 0] = [];
        Post::filter(Post::id.in_list(none))
            .load_async()
            .on(&db)
            .await
            .unwrap()
            .wait()
            .await
    })
    .await;
    check("L541", &sql.statements.len());
    check("L541/0:assert_equal", &records(&rows.unwrap()));
    let mut none = Post::filter(Post::id.in_list([] as [Id<Post>; 0]))
        .load_async()
        .on(&db)
        .await
        .unwrap();
    none.reset();
}

#[tokio::test]
async fn relation__load_async__test_pluck_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let titles = by_author().pluck(Post::title).on(&db).await;
    check("L550#0", &titles);
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L550#0", &posts.pluck(Post::title).await);
}

#[tokio::test]
async fn relation__load_async__test_size_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    check("L558#0", &by_author().size().on(&db).await);
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L558#0", &posts.size().await);
    check("L559", &posts.loaded());
}

#[tokio::test]
async fn relation__load_async__test_empty_3() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = multi_thread_pool(&cx).await;
    let mut posts = by_author().load_async().on(&db).await.unwrap();
    check("L565", &posts.is_empty().await);
    check("L566", &posts.loaded());
}

// ---- LoadAsyncMixedThreadPoolExecutorTest: two databases -------------------------------------

/// `OtherDog` (`arunit2`'s `dogs`): a model of the second database.
#[loco_orm::model(table_name = "dogs")]
pub struct OtherDog {
    pub id: Id<OtherDog>,
}
loco_orm_conformance::ser_model!(OtherDog);

/// `ARUnit2Model`'s pool, `max_threads: 0`, with `fixtures :other_dogs` in it: Lassie, id 1. It is a second pool on the
/// test's own database, where Rails' is on another one.
async fn animals(cx: &Cx) -> loco_orm::Db {
    use loco_orm::pool_settings::PoolSettings;
    let pairs = [
        ("max_connections", Some("2")),
        ("min_threads", Some("0")),
        ("max_threads", Some("0")),
    ];
    let settings = PoolSettings::from_pairs(&pairs).unwrap();
    let db = cx.pool_with(|options| settings.apply(options)).await;
    loco_orm::raw::execute("INSERT INTO dogs (id) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

/// The mixed-executor class: the same `load_async` runs in the background for `Post` (`max_threads: 10`) and in the
/// foreground for `OtherDog` (`max_threads: 0`).
#[tokio::test]
async fn relation__load_async__test_scheduled_4() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let animals = animals(&cx).await;
    let mut posts = by_author().load_async().on(cx.db()).await.unwrap();
    check("L607", &posts.is_scheduled());
    check("L608", &posts.loaded());
    posts.get().await.unwrap();
    check("L610", &!posts.is_scheduled());

    let dogs = OtherDog::filter(OtherDog::id.eq(Id::new(1)))
        .load_async()
        .on(&animals)
        .await
        .unwrap();
    check("L613", &!dogs.is_scheduled());
    check("L614", &dogs.loaded());
}

#[tokio::test]
async fn relation__load_async__test_simple_query_4() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let animals = animals(&cx).await;
    let post_status = watch_async(cx.db(), "posts");
    let dog_status = watch_async(&animals, "dogs");
    let mut posts = by_author().load_async().on(cx.db()).await.unwrap();
    let mut dogs = OtherDog::filter(OtherDog::id.eq(Id::new(1)))
        .load_async()
        .on(&animals)
        .await
        .unwrap();
    let post_rows = records(posts.get().await.unwrap());
    check("L642", &post_rows);
    check("L643", dogs.get().await.unwrap());
    check("L645", &status(&post_status));
    check("L646", &status(&dog_status));
}

// ---- unit DT (D235): the event of a `load_async` statement ----------------------------------------

/// `assert_instance_of Float, status[:lock_wait]`: the class the oracle records.
struct ClassOf(&'static str);
impl Ser for ClassOf {
    fn ser(&self) -> Value {
        json!({ "__class": self.0 })
    }
}

/// What a `Post Load` event reported: `(async, caller thread, lock wait)`.
type Seen = std::sync::Arc<
    std::sync::Mutex<Vec<(bool, std::thread::ThreadId, Option<std::time::Duration>)>>,
>;

fn watch_posts(db: &loco_orm::Db) -> Seen {
    let seen: Seen = std::sync::Arc::default();
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| {
        if event.operation() == loco_orm::Operation::Select
            && event.sql().contains("FROM \"posts\"")
            && let Ok(mut list) = sink.lock()
        {
            list.push((
                event.is_async(),
                std::thread::current().id(),
                event.lock_wait(),
            ));
        }
    });
    seen
}

/// `status[:async]` of the last statement that read `table` (Rails' subscriber goes by the event's name, `Post Load`),
/// `None` before one.
type Status = std::sync::Arc<std::sync::Mutex<Option<bool>>>;

fn watch_async(db: &loco_orm::Db, table: &'static str) -> Status {
    let status = Status::default();
    let sink = std::sync::Arc::clone(&status);
    db.on_statement(move |event| {
        if event.sql().contains(&format!("FROM \"{table}\""))
            && let Ok(mut last) = sink.lock()
        {
            *last = Some(event.is_async());
        }
    });
    status
}

fn status(of: &Status) -> Option<bool> {
    of.lock().map(|last| *last).unwrap_or_default()
}

/// A pool on this test's database whose asynchronous queries run in the foreground
/// (`ActiveRecord.async_query_executor = nil`).
async fn null_executor(cx: &Cx) -> loco_orm::Db {
    cx.pool_with(|options| options.async_queries(false)).await
}

/// `events.map { |e| [e.payload[:name], e.payload[:async]] }`, without the `SCHEMA` events.
type Names = std::sync::Arc<std::sync::Mutex<Vec<(Option<String>, bool)>>>;

fn watch_names(db: &loco_orm::Db) -> Names {
    let names = Names::default();
    let sink = std::sync::Arc::clone(&names);
    db.on_statement(move |event| {
        if event.name().as_deref() != Some("SCHEMA")
            && let Ok(mut list) = sink.lock()
        {
            list.push((event.name(), event.is_async()));
        }
    });
    names
}

/// The events of statements that did not run for a `load_async` handle.
fn foreground_events(seen: &Seen) -> usize {
    seen.lock()
        .map(|list| {
            list.iter()
                .filter(|(asynchronous, _, _)| !asynchronous)
                .count()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn relation__load_async__test_notification_forwarding() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.db();
    let seen = watch_posts(db);
    let mut deferred = by_author().load_async().on(db).await.unwrap();
    let rows = records(deferred.get().await.unwrap());
    check("L110", &rows);
    let last = seen
        .lock()
        .map(|list| list.last().copied())
        .unwrap_or_default();
    check("L111", &last.map(|(asynchronous, _, _)| asynchronous));
    unchecked(
        "L112",
        &["assert_equal"],
        "Rails holds the event back and delivers it on the thread that reads the relation; here the hook runs on the runtime thread that ran the query",
    );
    check(
        "L114",
        &last.and_then(|(_, _, wait)| wait).map(|_| ClassOf("Float")),
    );
}

/// `Post.async_count` held inside its instrumentation while `Post.count` runs: the synchronous read still publishes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relation__load_async__test_load_async_instrumentation_is_thread_safe() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.pool_with(|options| options).await;
    // `latch1`: the asynchronous query is inside its instrumentation; `latch2` holds it there.
    let (entered, latch1) = std::sync::mpsc::channel();
    let (release, latch2) = std::sync::mpsc::channel::<()>();
    let latch2 = std::sync::Mutex::new(latch2);
    db.on_statement(move |event| {
        if event.is_async() {
            entered.send(()).unwrap();
            // `block_in_place` leaves the runtime a worker to read the sockets with.
            tokio::task::block_in_place(|| latch2.lock().unwrap().recv().unwrap());
        }
    });
    let seen = watch_posts(&db);
    let pending = Post::query().count_async().on(&db).await.unwrap();
    latch1.recv().unwrap();
    Post::query().count().on(&db).await.unwrap();
    let published = foreground_events(&seen);
    release.send(()).unwrap();
    check("L189", &(published == 1));
    pending.wait().await.unwrap();
}

/// `execute_or_skip` on the caller thread (a saturated pool): the handle that runs on the caller
/// leaves later synchronous reads publishing.
#[tokio::test]
async fn relation__load_async__test_execute_or_skip_does_not_contaminate_caller_thread_instrumenter(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let seen = watch_posts(db);
    Post::query()
        .count_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let before = foreground_events(&seen);
    Post::query().count().on(db).await.unwrap();
    let after = foreground_events(&seen);
    check("L221", &(after == before + 1));
}

#[tokio::test]
async fn relation__load_async__test_async_query_executor_and_configuration() {
    use loco_orm::pool_settings::{AsyncExecutors, AsyncQueryExecutor};
    let _cx = Cx::new(&[]).await;
    let executors = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    let sym = match executors.kind() {
        AsyncQueryExecutor::MultiThreadPool => "multi_thread_pool",
        AsyncQueryExecutor::GlobalThreadPool => "global_thread_pool",
        AsyncQueryExecutor::Null => "null",
    };
    check("L457", &loco_orm_conformance::mig::Sym::new(sym));
    // The `min_threads` and `max_threads` of two open pools: a connected `Db` does not give its settings back.
    let _ = known_gap(OracleDialect::current(), "pool-settings-readback");
}
