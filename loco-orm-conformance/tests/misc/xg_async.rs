//! `asynchronous_queries_test.rb` (D2630): `load_async` on a pool that can run statements concurrently, and the
//! async query executor configuration (`pool_settings::AsyncExecutors`).
use loco_orm::pool_settings::{AsyncExecutors, AsyncQueryExecutor, PoolSettings, ThreadPool};
use loco_orm::{Base, Cached};
use loco_orm::{ConnectOptions, Db, Registry, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_held, Dialect};
use loco_orm_conformance::prelude::*;
use std::sync::{Arc, Mutex};

/// A pool that can run statements concurrently: a file for SQLite, the run's database for PostgreSQL.
async fn file_pool(tag: &str) -> Db {
    let url = match Dialect::current() {
        Dialect::Sqlite => {
            let dir = std::env::temp_dir().join(format!("loco_aq_{}_{tag}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            format!("sqlite://{}?mode=rwc", dir.join("db.sqlite3").display())
        }
        Dialect::Postgres => std::env::var("ORM_PG_URL").expect("ORM_PG_URL"),
    };
    Db::connect_with(ConnectOptions::new(url).lazy_pool(true))
        .await
        .unwrap()
}

/// `SELECT * FROM does_not_exists`.
#[loco_orm::model(table = "does_not_exists")]
pub struct MissingTable {
    pub id: loco_orm::Id<MissingTable>,
}

#[tokio::test]
async fn asynchronous_queries__test_async_select_failure() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("fail").await;
    let mut loading = MissingTable::query().load_async(&db);
    check("L15", &loading.get().await.map(|_| true));
}

#[tokio::test]
async fn asynchronous_queries__test_async_query_from_transaction() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("tx").await;
    check_held(
        "L22",
        &["assert_nothing_raised"],
        Post::query().count_async(&db).is_ok(),
    );
    let tx = db.begin().await.unwrap();
    check("L28", &Post::query().count_async(&tx).map(|_| true));
}

#[tokio::test]
async fn asynchronous_queries__test_async_query_cache() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("cache").await;
    let cache = Cached::new(&db);
    let _ = Post::query().count(&cache).await;
    let loading = Post::query().count_async(&cache).unwrap();
    // A cached result is complete at once: nothing is scheduled.
    check_held("L40", &["assert_equal"], !loading.is_scheduled());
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
    let _cx = Cx::new(&[]).await;
    let db = file_pool("fallback").await;
    let seen = watch(&db, "does_not_exists");
    // No executor takes the query (`schedule_query` stubbed out): it runs in the foreground.
    let loaded = MissingTable::query().load_now(&db).await;
    check("L63", &loaded.map(|_| true));
    let seen = *seen.lock().unwrap();
    check("L69", &seen.is_some());
    check("L70", &seen.unwrap_or(true));
}

#[tokio::test]
async fn asynchronous_queries__test_async_select_all() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("selectall").await;
    let seen = watch(&db, "posts");
    let mut loading = Post::query().load_async(&db);
    check_held(
        "L113",
        &["assert_equal"],
        loading.get().await.is_ok()
            && *seen.lock().unwrap() == Some(db.supports_concurrent_connections()),
    );
}

// ---- the async query executor configuration ----------------------------------------------------

/// Two pools registered on one handler (`handler.establish_connection(db_config)` twice), their executors.
async fn establish(
    executors: &AsyncExecutors,
    first: &[(&str, Option<&str>)],
    second: &[(&str, Option<&str>)],
) -> (usize, Option<ThreadPool>, Option<ThreadPool>) {
    let (one, two) = (
        PoolSettings::from_pairs(first).unwrap(),
        PoolSettings::from_pairs(second).unwrap(),
    );
    let registry = Registry::new()
        .connect(Base("primary"), ShardKey("default"), file_pool("ex1").await)
        .connect(Base("other"), ShardKey("default"), file_pool("ex2").await);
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
        Sym::new("caller_runs"),
    )
}

#[tokio::test]
async fn asynchronous_queries__test_null_configuration_uses_a_single_null_executor_by_default() {
    let _cx = Cx::new(&[]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::Null);
    let (count, a, b) = establish(&ex, &[], &[]).await;
    check("L146", &a.is_none());
    check("L147", &b.is_none());
    check("L149", &count);
}

#[tokio::test]
async fn asynchronous_queries__test_one_global_thread_pool_is_used_when_set_with_default_concurrency(
) {
    let _cx = Cx::new(&[]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::GlobalThreadPool);
    let (count, a, b) = establish(&ex, &[], &[]).await;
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
    let _cx = Cx::new(&[]).await;
    let mut ex = AsyncExecutors::new(AsyncQueryExecutor::GlobalThreadPool);
    ex.set_global_concurrency(8).unwrap();
    let (count, a, b) = establish(&ex, &[], &[]).await;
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
    let _cx = Cx::new(&[]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    let (count, a, b) = establish(
        &ex,
        &[("min_threads", Some("0")), ("max_threads", Some("10"))],
        &[],
    )
    .await;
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
    let _cx = Cx::new(&[]).await;
    let ex = AsyncExecutors::new(AsyncQueryExecutor::MultiThreadPool);
    let (count, a, b) = establish(
        &ex,
        &[("min_threads", Some("0")), ("max_threads", Some("10"))],
        &[("min_threads", Some("0")), ("max_threads", Some("0"))],
    )
    .await;
    check("L296", &b.is_none());
    let a = a.unwrap();
    check("L298", &shape(&a).0);
    check("L299", &shape(&a).1);
    check("L300", &shape(&a).2);
    check("L301", &shape(&a).3);
    check("L303", &count);
    check_held("L304", &["refute_equal"], b != Some(a));
}

// ---- connection_pool_test.rb: connection events, schema cache of a pool ------------------------------

fn events(shard: ShardKey) -> Vec<loco_orm::ConnectEvent> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let db = futures_block(file_pool("ev"));
    let _registry = Registry::new()
        .on_connect(move |event| sink.lock().unwrap().push(event.clone()))
        .connect(Base("ConnectionTestModel"), shard, db);
    let out = seen.lock().unwrap().clone();
    out
}

fn futures_block<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_pool__test_connection_notification_is_called() {
    let _cx = Cx::new(&[]).await;
    let payloads = events(ShardKey::DEFAULT);
    check_held(
        "L1124",
        &["assert_equal"],
        payloads.len() == 1 && !format!("{:?}", payloads[0].config).is_empty(),
    );
    check("L1125", &payloads[0].connection_name);
    check("L1126", &Sym::new(payloads[0].shard.0));
    check("L1127", &Sym::new(payloads[0].role));
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_pool__test_connection_notification_is_called_for_shard() {
    let _cx = Cx::new(&[]).await;
    let payloads = events(ShardKey::DEFAULT);
    check_held(
        "L1140",
        &["assert_equal"],
        payloads.len() == 1 && !format!("{:?}", payloads[0].config).is_empty(),
    );
    check("L1141", &payloads[0].connection_name);
    check("L1142", &Sym::new(payloads[0].shard.0));
    check("L1143", &Sym::new(payloads[0].role));
}

#[tokio::test]
async fn connection_pool__test_sets_pool_schema_reflection() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("reflect").await;
    db.columns_hash("posts").await.unwrap();
    check_held("L1151", &["assert"], db.columns_hash_cached("posts"));
    // A pool with another schema reflection starts with an empty cache.
    db.clear_schema_cache();
    check_held("L1154", &["refute"], db.columns_hash_cached("posts"));
    db.columns_hash("posts").await.unwrap();
    check_held("L1157", &["assert"], db.columns_hash_cached("posts"));
}

#[tokio::test]
async fn connection_pool__test_pool_sets_connection_schema_cache() {
    let _cx = Cx::new(&[]).await;
    let db = file_pool("cachesz").await;
    let pool = db.connection_pool();
    db.columns_hash("posts").await.unwrap();
    let connection = pool.checkout().await.unwrap();
    let size = db.schema_cache_size();
    pool.with_connection(async |conn| {
        // A second, distinct connection sees the cache entry added before.
        check_held("L1166", &["refute_same"], conn.id() != connection.id());
        check("L1170", &(db.schema_cache_size() == size));
        check_held("L1171", &["assert_same"], db.columns_hash_cached("posts"));
    })
    .await
    .unwrap();
}
