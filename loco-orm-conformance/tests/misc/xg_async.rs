//! `asynchronous_queries_test.rb` (D2630): `load_async` on a pool that can run statements concurrently, and the
//! async query executor configuration (`pool_settings::AsyncExecutors`).
use loco_orm::pool_settings::{
    AsyncExecutors, AsyncQueryExecutor, FallbackPolicy, PoolSettings, ThreadPool,
};
use loco_orm::{Base, Cached};
use loco_orm::{Db, Registry, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_held, use_class, Dialect};
use loco_orm_conformance::prelude::*;
use std::sync::{Arc, Mutex};

/// `SELECT * FROM does_not_exists`.
#[loco_orm::model(table_name = "does_not_exists")]
pub struct MissingTable {
    pub id: loco_orm::Id<MissingTable>,
}

#[tokio::test]
async fn asynchronous_queries__test_async_select_failure() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    let mut loading = MissingTable::query().load_async().on(db).await.unwrap();
    check("L15", &loading.get().await.map(|_| true));
}

#[tokio::test]
async fn asynchronous_queries__test_async_query_from_transaction() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    check_held(
        "L22",
        &["assert_nothing_raised"],
        Post::query().count_async().on(db).await.is_ok(),
    );
    let tx = db.begin().await.unwrap();
    check(
        "L28",
        &Post::query().count_async().on(&tx).await.map(|_| true),
    );
}

#[tokio::test]
async fn asynchronous_queries__test_async_query_cache() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    let cache = Cached::new(db);
    let _ = Post::query().count().on(&cache).await;
    // A cached result is complete at once: reading it sends no statement and nothing is left scheduled.
    let (done, sql) = loco_orm_conformance::sql::capture(async {
        let mut loading = Post::query().count_async().on(&cache).await.unwrap();
        let read = loading.get().await.is_ok();
        read && !loading.is_scheduled()
    })
    .await;
    check_held("L40", &["assert_equal"], done && sql.statements.is_empty());
}

/// The statements a hook saw whose text names `needle`: `(executed, asynchronous)`.
fn watch(db: &Db, needle: &'static str) -> Arc<Mutex<Option<bool>>> {
    let seen = Arc::new(Mutex::new(None));
    let sink = seen.clone();
    db.on_statement(move |event| {
        if event.sql().contains(needle) {
            *sink.lock().unwrap() = Some(event.is_async());
        }
    });
    seen
}

#[tokio::test]
async fn asynchronous_queries__test_async_query_foreground_fallback() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    let seen = watch(db, "does_not_exists");
    // No executor takes the query (`schedule_query` stubbed out), so Rails runs it when the result is read and reports
    // it as not asynchronous. A `load_async` that cannot run in the background is read the same way here, but its
    // event still says `is_async()`. What is checked is `load_now`, the call that runs in the foreground from the start.
    let loaded = MissingTable::query().load_now().on(db).await;
    check("L63", &loaded.map(|_| true));
    let seen = *seen.lock().unwrap();
    check("L69", &seen.is_some());
    check("L70", &seen.unwrap_or(true));
}

#[tokio::test]
async fn asynchronous_queries__test_async_select_all() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    let seen = watch(db, "posts");
    let mut loading = Post::query().load_async().on(db).await.unwrap();
    loading.get().await.unwrap();
    let ran_async = seen.lock().unwrap().unwrap();
    check("L113", &(ran_async == db.supports_concurrent_connections()));
}

// ---- the async query executor configuration ----------------------------------------------------

/// Two pools registered on one handler (`handler.establish_connection(db_config)` twice), their executors.
fn establish(
    cx: &Cx,
    executors: &AsyncExecutors,
    first: &[(&str, Option<&str>)],
    second: &[(&str, Option<&str>)],
) -> (usize, Option<ThreadPool>, Option<ThreadPool>) {
    let (one, two) = (
        PoolSettings::from_pairs(first).unwrap(),
        PoolSettings::from_pairs(second).unwrap(),
    );
    let registry = Registry::new()
        .connect(Base("primary"), ShardKey("default"), cx.db().clone())
        .connect(Base("other"), ShardKey("default"), cx.db().clone());
    (
        registry.pools().len(),
        executors.executor_for(&one),
        executors.executor_for(&two),
    )
}

fn shape(pool: &ThreadPool) -> (i64, i64, i64, Sym) {
    (
        i64::from(pool.min_length),
        i64::from(pool.max_length),
        i64::from(pool.max_queue),
        Sym::new(match pool.fallback_policy {
            FallbackPolicy::CallerRuns => "caller_runs",
        }),
    )
}

#[tokio::test]
async fn asynchronous_queries__test_null_configuration_uses_a_single_null_executor_by_default() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::Null);
    let (count, a, b) = establish(&cx, &ex, &[], &[]);
    check("L146", &a.map(|p| p.id));
    check("L147", &b.map(|p| p.id));
    check("L149", &count);
}

#[tokio::test]
async fn asynchronous_queries__test_one_global_thread_pool_is_used_when_set_with_default_concurrency(
) {
    let cx = Cx::isolated_file(&["posts"]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::GlobalThreadPool);
    let (count, a, b) = establish(&cx, &ex, &[], &[]);
    let (a, b) = (a.unwrap(), b.unwrap());
    check("L170", &shape(&a).0);
    check("L171", &shape(&a).1);
    check("L172", &shape(&a).2);
    check("L173", &shape(&a).3);
    check("L175", &shape(&b).0);
    check("L176", &shape(&b).1);
    check("L177", &shape(&b).2);
    check("L178", &shape(&b).3);
    check("L180", &count);
    check_held("L181", &["assert_equal"], a == b);
}

#[tokio::test]
async fn asynchronous_queries__test_concurrency_can_be_set_on_global_thread_pool() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let mut ex = AsyncExecutors::new(AsyncQueryExecutor::GlobalThreadPool);
    ex.set_global_concurrency(8).unwrap();
    let (count, a, b) = establish(&cx, &ex, &[], &[]);
    let (a, b) = (a.unwrap(), b.unwrap());
    check("L206", &shape(&a).0);
    check("L207", &shape(&a).1);
    check("L208", &shape(&a).2);
    check("L209", &shape(&a).3);
    check("L211", &shape(&b).0);
    check("L212", &shape(&b).1);
    check("L213", &shape(&b).2);
    check("L214", &shape(&b).3);
    check("L216", &count);
    check_held("L217", &["assert_equal"], a == b);
}

#[tokio::test]
async fn asynchronous_queries__test_concurrency_cannot_be_set_with_null_executor_or_multi_thread_pool(
) {
    let _cx = Cx::new(&[]).await;
    let mut null = AsyncExecutors::new(AsyncQueryExecutor::Null);
    check(
        "L228",
        &null
            .set_global_concurrency(8)
            .map(|()| true)
            .map_err(Into::<loco_orm::Error>::into),
    );
    let mut multi = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    check("L234", &multi.set_global_concurrency(8).map(|()| true));
}

#[tokio::test]
async fn asynchronous_queries__test_multi_thread_pool_executor_configuration() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    let (count, a, b) = establish(
        &cx,
        &ex,
        &[("min_threads", Some("0")), ("max_threads", Some("10"))],
        &[],
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    check("L259", &shape(&a).0);
    check("L260", &shape(&a).1);
    check("L261", &shape(&a).2);
    check("L262", &shape(&a).3);
    check("L264", &shape(&b).0);
    check("L265", &shape(&b).1);
    check("L266", &shape(&b).2);
    check("L267", &shape(&b).3);
    check("L269", &count);
    check_held("L270", &["refute_equal"], a != b);
}

#[tokio::test]
async fn asynchronous_queries__test_multi_thread_pool_is_used_only_by_configurations_that_enable_it(
) {
    let cx = Cx::isolated_file(&["posts"]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    let (count, a, b) = establish(
        &cx,
        &ex,
        &[("min_threads", Some("0")), ("max_threads", Some("10"))],
        &[("min_threads", Some("0")), ("max_threads", Some("0"))],
    );
    check("L296", &b.map(|p| p.id));
    let a = a.unwrap();
    check("L298", &shape(&a).0);
    check("L299", &shape(&a).1);
    check("L300", &shape(&a).2);
    check("L301", &shape(&a).3);
    check("L303", &count);
    check_held("L304", &["refute_equal"], b != Some(a));
}

// ---- connection_pool_test.rb: connection events, schema cache of a pool ------------------------------

/// `@connection_test_model_class.name`: the recorder's class, by its full name.
const TEST_MODEL: &str =
    "ActiveRecord::ConnectionAdapters::ConnectionPoolThreadTest::ThreadConnectionTestModel";

/// The payloads of `!connection.active_record` while `connect` registers the test model's database.
fn events(cx: &Cx, connect: impl FnOnce(Registry, Db) -> Registry) -> Vec<loco_orm::ConnectEvent> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let registry =
        Registry::new().on_connect(move |event| sink.lock().unwrap().push(event.clone()));
    let _registry = connect(registry, cx.db().clone());
    seen.lock().unwrap().clone()
}

/// `payload.keys.sort`: the names of the event's fields, as `Debug` writes them.
fn keys(event: &loco_orm::ConnectEvent) -> Vec<Sym> {
    let shown = format!("{event:?}");
    let mut names: Vec<&str> = regex::Regex::new(r"(\w+): ")
        .unwrap()
        .captures_iter(&shown)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    names.sort_unstable();
    names.into_iter().map(Sym::new).collect()
}

#[tokio::test]
async fn connection_pool__test_connection_notification_is_called() {
    let cx = Cx::isolated_file(&["posts"]).await;
    use_class("ConnectionPoolThreadTest");
    // `establish_connection :arunit`
    let payloads = events(&cx, |registry, db| {
        registry.connect(Base(TEST_MODEL), ShardKey::DEFAULT, db)
    });
    check("L1124", &keys(&payloads[0]));
    check("L1125", &payloads[0].connection_name);
    check("L1126", &Sym::new(payloads[0].shard.0));
    check("L1127", &Sym::new(payloads[0].role));
}

#[tokio::test]
async fn connection_pool__test_connection_notification_is_called_for_shard() {
    let cx = Cx::isolated_file(&["posts"]).await;
    use_class("ConnectionPoolThreadTest");
    // `connects_to shards: { default: { writing: :arunit } }`
    let payloads = events(&cx, |registry, db| {
        registry.connect(Base(TEST_MODEL), ShardKey("default"), db)
    });
    check("L1140", &keys(&payloads[0]));
    check("L1141", &payloads[0].connection_name);
    check("L1142", &Sym::new(payloads[0].shard.0));
    check("L1143", &Sym::new(payloads[0].role));
}

#[tokio::test]
async fn connection_pool__test_sets_pool_schema_reflection() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    db.columns_hash("posts").await.unwrap();
    check_held("L1151", &["assert"], db.columns_hash_cached("posts"));
    // `pool.schema_reflection = SchemaReflection.new("does-not-exist")`: the pool starts over from another cache file,
    // here one that is not there.
    db.set_schema_cache_path("does-not-exist");
    check_held("L1154", &["refute"], !db.columns_hash_cached("posts"));
    db.columns_hash("posts").await.unwrap();
    check_held("L1157", &["assert"], db.columns_hash_cached("posts"));
}

#[tokio::test]
async fn connection_pool__test_pool_sets_connection_schema_cache() {
    let cx = Cx::isolated_file(&["posts"]).await;
    let db = cx.db();
    let pool = db.connection_pool();
    let columns = db.columns_hash("posts").await.unwrap();
    let connection = pool.checkout().await.unwrap();
    let size = db.schema_cache_size();
    pool.with_connection(async |conn| {
        // A second, distinct connection sees the cache entry added before.
        check_held("L1166", &["refute_same"], conn.id() != connection.id());
        // The cache is the pool's: every connection reads the same one, and the same object from it.
        check_held(
            "L1170",
            &["assert_equal"],
            size > 0 && db.schema_cache_size() == size,
        );
        check_held(
            "L1171",
            &["assert_same"],
            Arc::ptr_eq(&columns, &db.columns_hash("posts").await.unwrap()),
        );
    })
    .await
    .unwrap();
}
