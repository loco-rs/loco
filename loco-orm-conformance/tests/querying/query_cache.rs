//! `query_cache_test.rb`.
//!
//! Rails' `Task.cache { .. }` is a `Cached` over the test's transaction (D119): the cache
//! is the handle, not the thread. `assert_queries_count(n) { .. }` is the number of
//! statements `capture` saw: a cache hit sends none.

use loco_orm::migrate::{Direction, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm::{ConnectOptions, QueryCacheSetting};
use loco_orm_conformance::ar::assoc::q2;
use loco_orm_conformance::mig::Step;
use loco_orm_conformance::models::{Post, Task, Topic};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use std::sync::{Arc, Mutex};

/// `fixtures :tasks, :topics, :categories, :posts, :categories_posts` (`query_cache_test.rb:10`).
const FIXTURES: &[&str] = &["tasks", "topics", "categories", "posts", "categories_posts"];

fn size<E: Executor>(cache: &Cached<'_, E>) -> i64 {
    i64::try_from(cache.len()).unwrap_or(-1)
}

macro_rules! new_post {
    ($c:expr) => {
        Post::new()
            .set(Post::title, "a new post")
            .set(Post::body, "and a body")
            .create()
            .on($c)
    };
}

const fn queries(sql: &Sql) -> usize {
    sql.statements.len()
}

#[tokio::test]
async fn query_cache__test_execute_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    // `Post.first`, then `execute("SELECT 1")` empties the cache.
    let _ = Post::query().first().on(&cache).await;
    check("L48", &size(&cache));
    raw::execute("SELECT 1").run().on(&cache).await.unwrap();
    check("L51", &size(&cache));
    assert_off_after(cache, &tx).await;
}

#[tokio::test]
async fn query_cache__test_writes_should_always_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    let _ = Post::query().first().on(&cache).await;
    check("L80", &size(&cache));
    // `Post.lease_connection.uncached { Post.create!(..) }`: a write inside `uncached` still
    // empties the cache.
    let made = cache
        .uncached(async |c| {
            Post::new()
                .set(Post::title, "a new post")
                .set(Post::body, "and a body")
                .create()
                .on(c)
                .await
        })
        .await;
    made.unwrap();
    check("L86", &size(&cache));
    assert_off_after(cache, &tx).await;
}

#[tokio::test]
async fn query_cache__test_reads_dont_clear_disabled_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    let _ = Post::query().first().on(&cache).await;
    check("L99", &size(&cache));
    cache
        .uncached(async |c| Post::query().count().on(c).await)
        .await
        .unwrap();
    check("L104", &size(&cache));
    assert_off_after(cache, &tx).await;
}

#[tokio::test]
async fn query_cache__test_find_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // No cache: two finds, two statements.
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&tx).await;
        Task::query().find(1).on(&tx).await
    }))
    .await;
    check("L385", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&cache).await;
        Task::query().find(1).on(&cache).await
    }))
    .await;
    check("L390", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_cache_multi_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&cache).await;
        let _ = Task::query().find(1).on(&cache).await;
        Task::query().find(2).on(&cache).await
    }))
    .await;
    check("L396", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_multi_cache_blocks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // The inner `Task.cache` is the same cache: nothing is dropped when it ends.
    let (_, sql) = Box::pin(capture(cache.cached(async |c| {
        let _ = Task::query().find(1).on(c).await;
        Task::query().find(2).on(c).await
    })))
    .await;
    check("L403", &queries(&sql));
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&cache).await;
        let _ = Task::query().find(1).on(&cache).await;
        Task::query().find(2).on(&cache).await
    }))
    .await;
    check("L405", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_count_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().count().on(&cache).await;
        Task::query().count().on(&cache).await
    }))
    .await;
    check("L411", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_exists_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Post::query().exists().on(&cache).await;
        Post::query().exists().on(&cache).await
    }))
    .await;
    check("L417", &queries(&sql));
}

/// `Post.lease_connection.<method>(Post.all)` twice through the cache: the two results and the statements sent.
async fn post_all_twice(cx: &Cx, tx: &Transaction<'_>) -> ([raw::ResultSet; 2], Sql) {
    let cache = Cached::new(tx);
    let text = Post::query().to_sql_inline(cx.db().dialect()).unwrap();
    let select = || raw::select_all(&text).run().on(&cache);
    let (results, sql) = Box::pin(capture(async {
        let first = select().await?;
        Ok::<_, loco_orm::Error>([first, select().await?])
    }))
    .await;
    (results.unwrap(), sql)
}

/// The statements sent, when both results say the same and it is something.
fn sent_for<T: PartialEq>(
    sql: &Sql,
    results: &[raw::ResultSet; 2],
    of: impl Fn(&raw::ResultSet) -> Option<T>,
) -> Option<usize> {
    let [first, second] = results.each_ref().map(of);
    (first.is_some() && first == second).then(|| queries(sql))
}

#[tokio::test]
async fn query_cache__test_select_all_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (results, sql) = post_all_twice(&cx, &tx).await;
    check("L423", &sent_for(&sql, &results, |r| Some(r.rows().len())));
}

#[tokio::test]
async fn query_cache__test_select_one_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (results, sql) = post_all_twice(&cx, &tx).await;
    // `select_one` is the first row of the result.
    let one = |r: &raw::ResultSet| r.first().map(|row| format!("{row:?}"));
    check("L431", &sent_for(&sql, &results, one));
}

#[tokio::test]
async fn query_cache__test_select_value_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (results, sql) = post_all_twice(&cx, &tx).await;
    // `select_value` is the first column of the first row.
    let value = |r: &raw::ResultSet| Some(format!("{:?}", r.rows().first()?.first()?));
    check("L439", &sent_for(&sql, &results, value));
}

#[tokio::test]
async fn query_cache__test_select_values_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (results, sql) = post_all_twice(&cx, &tx).await;
    // `select_values` is the first column of every row.
    let values = |r: &raw::ResultSet| {
        let first = |row: &Vec<_>| Some(format!("{:?}", row.first()?));
        r.rows().iter().map(first).collect::<Option<Vec<_>>>()
    };
    check("L447", &sent_for(&sql, &results, values));
}

#[tokio::test]
async fn query_cache__test_select_rows_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (results, sql) = post_all_twice(&cx, &tx).await;
    // `select_rows` is the rows without their column names.
    let rows = |r: &raw::ResultSet| Some(format!("{:?}", r.rows()));
    check("L455", &sent_for(&sql, &results, rows));
}

#[tokio::test]
async fn query_cache__test_query_cache_dups_results_correctly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // A row read from the cache is the caller's own: what is set on it does not reach the stored
    // result, so `reload`, answered from the cache, gives the stored value again.
    let mut task = Task::query().find(1).on(&cache).await.unwrap();
    check("L465", &task.starting);
    task.starting = Some(cx.db().now().naive_utc());
    let task = task.reload().on(&cache).await.unwrap();
    check("L468", &task.starting);
}

#[tokio::test]
async fn query_cache__test_cache_does_not_raise_exceptions() {
    let cx = Cx::new(FIXTURES).await;
    // `ShouldNotHaveExceptionsLogger`: it sees every `sql.active_record` event, the cache's hit too.
    let events = Arc::new(Mutex::new((0, 0, 0)));
    let seen = Arc::clone(&events);
    cx.db().on_statement_with_cached(move |event| {
        let mut seen = seen.lock().unwrap();
        seen.0 += 1;
        seen.1 += i32::from(event.cached());
        seen.2 += i32::from(event.error().is_some());
    });
    let tx = cx.tx().await;
    *events.lock().unwrap() = (0, 0, 0);
    let cache = Cached::new(&tx);
    let (found, sql) = Box::pin(capture(async {
        let first = Task::query().find(1).on(&cache).await;
        let second = Task::query().find(1).on(&cache).await;
        first.and(second)
    }))
    .await;
    check("L497", &queries(&sql));
    found.unwrap();
    // `assert_not_predicate logger, :exception?`: one read sent, one from the cache, none failed.
    let events = *events.lock().unwrap();
    check("L500", &(events == (2, 1, 0)));
}

#[tokio::test]
async fn query_cache__test_cache_is_flat() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Topic::query().find(1).on(&cache).await;
        Topic::query().find(1).on(&cache).await
    }))
    .await;
    check("L523", &queries(&sql));
    // `ActiveRecord::Base.cache` and `Task.cache` are one cache: another model, the same block.
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&cache).await;
        Task::query().find(1).on(&cache).await
    }))
    .await;
    check("L527", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_cache_does_not_wrap_results_in_arrays() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (n,) = raw::query::<(i64,)>("SELECT count(*) AS count_all FROM tasks")
        .one()
        .on(&cache)
        .await
        .unwrap();
    check("L533", &n);
}

#[tokio::test]
async fn query_cache__test_cache_is_ignored_for_locked_relations() {
    // SQLite has no row locks; the lock clause renders as nothing there, as in Rails (SPEC §4.9).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let task = Task::query().find(1).on(&tx).await.unwrap();
    let cache = Cached::new(&tx);
    // `task.lock!; task.lock!`
    let (_, sql) = Box::pin(capture(async {
        task.lock().on(&cache).await.unwrap();
        task.lock().on(&cache).await.unwrap();
    }))
    .await;
    check("L541", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_cache_is_available_when_connection_is_connected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Task::query().find(1).on(&cache).await;
        Task::query().find(1).on(&cache).await
    }))
    .await;
    check("L550", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_executes_new_queries_within_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let titled = || Post::query().filter(Post::title.eq("test"));
    let (found, sql) = capture(titled().all().on(&cache)).await;
    check("L576", &queries(&sql));
    check("L576/0:assert_equal", &found.unwrap().len());
    let (found, sql) = capture(titled().all().on(&cache)).await;
    check("L581", &queries(&sql));
    check("L581/0:assert_equal", &found.unwrap().len());
    let (found, sql) = Box::pin(capture(
        cache.uncached(async |c| titled().all().on(c).await),
    ))
    .await;
    check("L587", &queries(&sql));
    check("L587/0:assert_equal", &found.unwrap().len());
}

#[tokio::test]
async fn query_cache__test_query_cache_doesnt_leak_cached_results_of_rolled_back_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let rollback = || Post::query().filter(Post::title.eq("rollback"));
    let post = Post::query().first().on(&cache).await.unwrap().unwrap();
    for (inside, outside, plain) in [("L599", "L603", "L606"), ("L612", "L618", "L621")] {
        let seen = cache
            .transaction(async |sp| {
                post.clone()
                    .change()
                    .set(Post::title, "rollback")
                    .update()
                    .on(sp)
                    .await?;
                let n = rollback().all().on(sp).await?.len();
                check(inside, &n);
                // `raise ActiveRecord::Rollback` (first block) / `raise "broken"` (second).
                Err::<(), _>(Error::Configuration("rollback".to_owned()))
            })
            .await;
        seen.unwrap_err();
        check(outside, &rollback().all().on(&cache).await.unwrap().len());
        let direct = cache
            .uncached(async |c| rollback().all().on(c).await)
            .await
            .unwrap();
        check(plain, &direct.len());
    }
}

#[tokio::test]
async fn query_cache__test_query_cached_even_when_types_are_reset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Warm, then read again: column information is not a runtime cache here, so nothing
    // the test resets exists; the read is still answered from the cache.
    let _ = Task::query().find(1).on(&cache).await;
    let (_, sql) = capture(Task::query().find(1).on(&cache)).await;
    check("L638", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_uncached_dirties() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first().on(&cache).await;
    let before = size(&cache);
    let _ = cache.uncached_clean(async |c| new_post!(c).await).await;
    check_held("L794", &["assert_no_changes"], size(&cache) == before);
    let held = size(&cache);
    let _ = cache.uncached(async |c| new_post!(c).await).await;
    check(
        "L798",
        &serde_json::json!({ "from": held, "to": size(&cache) }),
    );
}

#[tokio::test]
async fn query_cache__test_query_cache_connection_uncached_dirties() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first().on(&cache).await;
    let before = size(&cache);
    let _ = cache.uncached_clean(async |c| new_post!(c).await).await;
    check_held("L808", &["assert_no_changes"], size(&cache) == before);
    let held = size(&cache);
    let _ = cache.uncached(async |c| new_post!(c).await).await;
    check(
        "L812",
        &serde_json::json!({ "from": held, "to": size(&cache) }),
    );
}

#[tokio::test]
async fn query_cache__test_query_cache_uncached_dirties_disabled_with_nested_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first().on(&cache).await;
    // `uncached(dirties: false) { cache { create } }`: the inner `cache` dirties again.
    let held = size(&cache);
    let _ = cache
        .uncached_clean(async |c| c.cached(async |c| new_post!(c).await).await)
        .await;
    check(
        "L822",
        &serde_json::json!({ "from": held, "to": size(&cache) }),
    );
    let _ = Post::query().first().on(&cache).await;
    let held = size(&cache);
    let _ = cache
        .uncached_clean(async |c| c.cached(async |c| new_post!(c).await).await)
        .await;
    check(
        "L831",
        &serde_json::json!({ "from": held, "to": size(&cache) }),
    );
}

#[tokio::test]
async fn query_cache__test_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L992", &Box::pin(reads_cached(&tx)).await);
    // `Task.cache { find; Task.uncached { find } }` empties the cache once: when the block ends.
    let cache = Cached::new(&tx);
    check("L994", &cache.is_enabled());
    Task::query().find(1).on(&cache).await.unwrap();
    let inside = cache
        .uncached(async |c| {
            Task::query().find(1).on(c).await.unwrap();
            c.is_enabled()
        })
        .await;
    check("L998", &inside);
    check("L1002", &cache.is_enabled());
    let clears = cache.finish().clears;
    check("L1004", &Box::pin(reads_cached(&tx)).await);
    check("L991", &i64::try_from(clears).unwrap_or(-1));
}

#[tokio::test]
async fn query_cache__test_enable_disable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L1009",
        &i64::try_from(Cached::new(&tx).finish().clears).unwrap_or(-1),
    );
    let nested = Cached::new(&tx);
    nested.cached(async |_| {}).await;
    check(
        "L1013",
        &i64::try_from(nested.finish().clears).unwrap_or(-1),
    );
}

/// How many times `cache` was emptied while `write` ran.
async fn clears_during<E: Executor, T>(
    cache: &Cached<'_, E>,
    write: impl std::future::IntoFuture<Output = loco_orm::Result<T>>,
) -> i64 {
    let before = cache.stats().clears;
    write.await.map(drop).expect("the write is sent");
    i64::try_from(cache.stats().clears - before).unwrap_or(-1)
}

#[tokio::test]
async fn query_cache__test_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = Box::pin(clears_during(&cache, async {
        let task = Task::query().find(1).on(&cache).await?;
        task.change()
            .set(Task::starting, tx.now().naive_utc())
            .update()
            .on(&cache)
            .await
    }))
    .await;
    check("L1020", &n);
}

#[tokio::test]
async fn query_cache__test_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = Box::pin(clears_during(&cache, async {
        let task = Task::query().find(1).on(&cache).await?;
        task.destroy().on(&cache).await
    }))
    .await;
    check("L1030", &n);
}

#[tokio::test]
async fn query_cache__test_insert() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = clears_during(&cache, Task::new().create().on(&cache)).await;
    check("L1038", &n);
}

#[tokio::test]
async fn query_cache__test_insert_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    // `Task.insert({..})` is the call with one row, named as such.
    let one = clears_during(
        &cache,
        Task::insert_all([Task::new().set(Task::starting, now)])
            .insert()
            .on_conflict_ignore()
            .run()
            .on(&cache),
    )
    .await;
    check("L1048", &one);
    let many = clears_during(
        &cache,
        Task::insert_all([Task::new().set(Task::starting, now)])
            .on_conflict_ignore()
            .run()
            .on(&cache),
    )
    .await;
    check("L1052", &many);
}

#[tokio::test]
async fn query_cache__test_insert_all_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    let one = clears_during(
        &cache,
        Task::new().set(Task::starting, now).insert().on(&cache),
    )
    .await;
    check("L1060", &one);
    let many = clears_during(
        &cache,
        Task::insert_all([Task::new().set(Task::starting, now)])
            .run()
            .on(&cache),
    )
    .await;
    check("L1064", &many);
}

#[tokio::test]
async fn query_cache__test_upsert_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    let one = clears_during(
        &cache,
        Task::upsert(Task::new().set(Task::starting, now))
            .on_conflict(Task::id)
            .update_all_columns()
            .run()
            .on(&cache),
    )
    .await;
    check("L1074", &one);
    let many = clears_during(
        &cache,
        Task::upsert_all([Task::new().set(Task::starting, now)])
            .on_conflict(Task::id)
            .update_all_columns()
            .run()
            .on(&cache),
    )
    .await;
    check("L1078", &many);
}

#[tokio::test]
async fn query_cache__test_query_cache_lru_eviction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `QueryCache::Store.new(.., 2)`: a cache that keeps two statements.
    let cache = Cached::with_capacity(&tx, 2);
    let select = |n: i64| {
        let cache = &cache;
        async move {
            let sql = match n {
                1 => "SELECT 1",
                2 => "SELECT 2",
                _ => "SELECT 3",
            };
            raw::query::<(i64,)>(sql).all().on(cache).await
        }
    };
    let (_, sql) = capture(async {
        let _ = select(1).await;
        let _ = select(2).await;
        select(1).await
    })
    .await;
    check("L1112", &queries(&sql));
    let (_, sql) = capture(async {
        let _ = select(3).await;
        select(3).await
    })
    .await;
    check("L1118", &queries(&sql));
    let (_, sql) = capture(select(1)).await;
    check("L1123", &queries(&sql));
    let (_, sql) = capture(select(2)).await;
    check("L1127", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_cache_is_expired_by_habtm_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = Box::pin(clears_during(&cache, async {
        let c = q2::Category::query()
            .first()
            .on(&cache)
            .await?
            .expect("a category");
        let p = q2::Post::query().first().on(&cache).await?.expect("a post");
        p.assoc(q2::Post::categories).push(&c).on(&cache).await
    }))
    .await;
    check("L1086", &n);
}

#[tokio::test]
async fn query_cache__test_cache_is_expired_by_habtm_delete() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let p = q2::Post::query().find(1).on(&cache).await.unwrap();
    check(
        "L1098",
        &p.related(q2::Post::categories).exists().on(&cache).await,
    );
    // `p.categories.delete_all`: one DELETE on the join table.
    let categories = p.assoc(q2::Post::categories);
    let n = clears_during(&cache, categories.clear().on(&cache)).await;
    check("L1096", &n);
}

#[tokio::test]
async fn query_cache__test_cache_passing_a_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let post = q2::Post::query().first().on(&cache).await.unwrap().unwrap();
    // `post.categories.select(:post_id)`: `post_id` is a column of the join table.
    let query = post
        .related(q2::Post::categories)
        .select(raw_expr::<i64>("post_id"));
    let query = query.to_sql_inline(cx.db().dialect()).unwrap();
    let result = raw::select_all(&query).run().on(&cache).await.unwrap();
    check("L380", &(result.columns() == ["post_id"]));
}

#[tokio::test]
async fn query_cache__test_cache_gets_cleared_after_migration() {
    let cx = Cx::isolated(FIXTURES).await;
    let cache = Cached::new(cx.db());
    // Warm the cache: the second read sends nothing.
    Post::query().find(1).on(&cache).await.unwrap();
    let (_, warm) = capture(async { Post::query().find(1).on(&cache).await.unwrap() }).await;
    // `change_column :posts, :title, :string, limit: 80`. A `Migrator` runs on the database, and the
    // cache is this handle: the statements the migration would send are sent through it.
    let migrations = Migrations::new()
        .add(1, "create_posts", Step::new(create_posts))
        .add(
            2,
            "limit_title",
            Step::new(|s| {
                s.change_column("posts", "title", |c| {
                    c.string().limit(80);
                });
            }),
        );
    let plan = Migrator::new(cx.db(), migrations)
        .plan(Direction::Up, cx.db().dialect())
        .unwrap();
    let change = plan.iter().skip_while(|sql| !sql.contains("limit_title"));
    for sql in change.filter(|sql| !sql.starts_with("--")) {
        raw::execute(sql.as_str()).run().on(&cache).await.unwrap();
    }
    let (again, sql) = capture(async { Post::query().find(1).on(&cache).await }).await;
    let read_again = (warm.statements.len(), sql.statements.len()) == (0, 1);
    check("L984", &read_again.then_some(again.unwrap()));
}

/// `create_table :posts` of Rails' `schema.rb`, for the plan of a change to it.
fn create_posts(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.bigint("author_id").null();
        t.string("title");
        t.text("body");
        t.string("type").null();
        for count in [
            "legacy_comments_count",
            "taggings_with_delete_all_count",
            "taggings_with_destroy_count",
            "tags_count",
            "indestructible_tags_count",
            "tags_with_destroy_count",
            "tags_with_nullify_count",
        ] {
            t.integer(count).null().default(0);
        }
        t.datetime("deleted_at").null();
    });
}

#[tokio::test]
async fn query_cache__test_payload_without_open_transaction() {
    let cx = Cx::new(FIXTURES).await;
    // `Task.cache { 2.times { Task.count } }` on the pool: a hit is reported, outside a transaction.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let cache = Cached::new(cx.db());
    let sink = std::sync::Arc::clone(&seen);
    cache.on_hit(move |hit| sink.lock().unwrap().push(hit.in_transaction()));
    for _ in 0..2 {
        let _ = Task::query().count().on(&cache).await;
    }
    let hits = seen.lock().unwrap().clone();
    check("L1158", &hits.first().copied().filter(|&open| open));
    check("L1166", &!hits.is_empty());
}

#[tokio::test]
async fn query_cache__test_payload_with_open_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let cache = Cached::new(&tx);
    let sink = std::sync::Arc::clone(&seen);
    cache.on_hit(move |hit| sink.lock().unwrap().push(hit.in_transaction()));
    for _ in 0..2 {
        let _ = Task::query().count().on(&cache).await;
    }
    let hits = seen.lock().unwrap().clone();
    // `assert_same expected_transaction, payload[:transaction]`: a hit says that a transaction is open and does
    // not hand it over; that it is this one is left out.
    check_held("L1177", &["assert_same"], hits.iter().all(|&open| open));
    check("L1190", &!hits.is_empty());
}

#[tokio::test]
async fn query_cache__test_exec_query_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    // `Post.first` fills the cache; `exec_query("SELECT 1")` reads, but is a write as far as
    // the cache goes.
    let _ = Post::query().first().on(&cache).await;
    check("L64", &size(&cache));
    raw::exec_query("SELECT 1").run().on(&cache).await.unwrap();
    check("L67", &size(&cache));
    assert_off_after(cache, &tx).await;
}

/// `serialize :payload, coder: YAML`: `--- text\n` in the column.
pub struct YamlText;

impl Codec for YamlText {
    type Value = String;
    fn dump(value: &String) -> Option<String> {
        Some(format!("--- {value}\n"))
    }
    fn load(text: Option<&str>) -> Result<String, String> {
        let text = text.ok_or_else(|| "NULL payload".to_owned())?;
        text.strip_prefix("--- ")
            .and_then(|t| t.strip_suffix('\n'))
            .map(str::to_owned)
            .ok_or_else(|| format!("not a YAML scalar: {text:?}"))
    }
}

/// `QuerySerializedParamTest::YAMLObj` (`yaml_objs`: `payload text`).
#[model(table_name = "yaml_objs")]
pub struct YamlObj {
    pub id: Id<YamlObj>,
    pub payload: Option<Coded<YamlText>>,
}

#[tokio::test]
async fn query_cache__test_query_serialized_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create_table :yaml_objs { |t| t.text :payload }` (the test's own `setup`).
    let ddl = match OracleDialect::current() {
        OracleDialect::Sqlite => {
            "CREATE TABLE yaml_objs (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, payload text)"
        }
        OracleDialect::Postgres => "CREATE TABLE yaml_objs (id serial PRIMARY KEY, payload text)",
    };
    raw::execute(ddl).run().on(&tx).await.unwrap();
    // `YAMLObj.create!(payload: "payload")`, then `YAMLObj.find_by!(payload: "payload")`: the
    // string is bound as its YAML text, both on the INSERT and in the WHERE.
    let _made = YamlObj::new()
        .set(YamlObj::payload, Coded::<YamlText>("payload".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = YamlObj::filter(YamlObj::payload.eq(Coded::<YamlText>("payload".to_owned())))
        .first()
        .on(&tx)
        .await
        .unwrap();
    let record = |o: &YamlObj| {
        serde_json::json!({
            "__record": "QuerySerializedParamTest::YAMLObj",
            "attributes": {"id": o.id.get(), "payload": o.payload.as_ref().map(|p| p.0.clone())},
        })
    };
    check("L967", &found.as_ref().map(record));
}

#[tokio::test]
async fn query_cache__test_middleware_delegates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails' `QueryCache` middleware wraps a call in `cache { .. }`: here that is the
    // closure handed to `Cached::cached`, which must run.
    let cache = Cached::new(&tx);
    let called = cache.cached(async |_| true).await;
    check("L352", &called);
}

#[tokio::test]
async fn query_cache__test_middleware_caches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let held = cache
        .cached(async |c| {
            let _ = Task::query().find(1).on(c).await;
            let _ = Task::query().find(1).on(c).await;
            size(c)
        })
        .await;
    check("L360", &held);
}

// ---- the middleware's cache: the pool's configuration, and what it is applied to (D2929) ------

/// `ActiveRecord::ConnectionAdapters::QueryCache::Store`, as the oracle records the opaque object.
struct Store;

impl Ser for Store {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::QueryCache::Store" })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Off,
    Clean,
    Dirty,
}

/// `assert_cache(state)` (`query_cache_test.rb:849`) for a cache that answers `enabled` and holds `held`.
fn assert_state(enabled: bool, held: usize, state: State) {
    match state {
        State::Off => {
            check("L852", &enabled);
            check("L856", &(held == 0));
        }
        State::Clean | State::Dirty => {
            if state == State::Clean {
                check("L859", &enabled);
                check_held("L860", &["refute_nil"], enabled);
                check("L861", &(held == 0));
            } else {
                check("L863", &enabled);
                check_held("L864", &["refute_nil"], enabled);
                check("L865", &(held != 0));
            }
        }
    }
}

fn assert_cache<E: Executor>(cache: &Cached<'_, E>, state: State) {
    assert_state(cache.is_enabled(), cache.len(), state);
}

/// `assert_cache :off` after the request: the cache ended empty, and reads are not cached.
async fn assert_off_after<E: Executor>(cache: Cached<'_, E>, plain: &E) {
    let left = cache.finish().size;
    assert_state(Box::pin(reads_cached(plain)).await, left, State::Off);
}

/// Whether two identical reads through `e` sent one statement: `query_cache_enabled`, as the
/// statements show it.
async fn reads_cached<E: Executor>(e: &E) -> bool {
    let ((), sql) = Box::pin(capture(async {
        Task::query().find(1).on(e).await.unwrap();
        Task::query().find(1).on(e).await.unwrap();
    }))
    .await;
    queries(&sql) < 2
}

/// A pool of Rails' second kind of configuration: `query_cache: <setting>`.
async fn pool(setting: QueryCacheSetting) -> Db {
    Db::connect_with(ConnectOptions::new("sqlite::memory:").query_cache(setting))
        .await
        .unwrap()
}

/// The size limit as the oracle records `@max_size`: `nil` is no limit.
fn max_size<E: Executor>(cache: &Cached<'_, E>) -> Option<i64> {
    cache.max_size().and_then(|n| i64::try_from(n).ok())
}

#[tokio::test]
async fn query_cache__test_cache_is_not_applied_when_config_is_false() {
    let _cx = Cx::new(&[]).await;
    let db = pool(QueryCacheSetting::Disabled).await;
    let cache = db.query_cache();
    assert_cache(&cache, State::Off);
    check("L152", &max_size(&cache));
}

#[tokio::test]
async fn query_cache__test_cache_is_applied_when_config_is_string() {
    let _cx = Cx::new(&[]).await;
    let db = pool(QueryCacheSetting::Unlimited).await;
    let cache = db.query_cache();
    assert_cache(&cache, State::Clean);
    check("L170", &max_size(&cache));
}

#[tokio::test]
async fn query_cache__test_cache_is_applied_when_config_is_integer() {
    let _cx = Cx::new(&[]).await;
    let db = pool(QueryCacheSetting::Size(42)).await;
    let cache = db.query_cache();
    assert_cache(&cache, State::Clean);
    check("L188", &max_size(&cache));
}

#[tokio::test]
async fn query_cache__test_cache_is_applied_when_config_is_nil() {
    let _cx = Cx::new(&[]).await;
    let db = pool(QueryCacheSetting::Default).await;
    let cache = db.query_cache();
    assert_cache(&cache, State::Clean);
    check("L206", &max_size(&cache));
}

#[tokio::test(flavor = "multi_thread")]
async fn query_cache__test_query_cache_is_applied_to_all_connections() {
    let _cx = Cx::new(&[]).await;
    // `connection_pool_list(:all)`: the writing pool, the reading pool established in the test, and the other.
    let registry = [
        ("primary", "default"),
        ("primary", "reading"),
        ("other", "default"),
    ]
    .into_iter()
    .fold(Registry::new(), |r, (base, shard)| {
        let db = futures_lite_block(pool(QueryCacheSetting::Default));
        r.connect(Base(base), ShardKey(shard), db)
    });
    for db in registry.pools() {
        check("L134", &db.query_cache().is_enabled());
    }
}

/// `block_on` for a setup closure that cannot be `async`.
fn futures_lite_block<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

#[tokio::test(flavor = "multi_thread")]
async fn query_cache__test_query_cache_is_enabled_on_all_connection_pools() {
    let _cx = Cx::new(&[]).await;
    let registry = [("primary", "default"), ("other", "default")]
        .into_iter()
        .fold(Registry::new(), |r, (base, shard)| {
            r.connect(
                Base(base),
                ShardKey(shard),
                futures_lite_block(pool(QueryCacheSetting::Default)),
            )
        });
    for db in registry.pools() {
        let cache = db.query_cache();
        // `pool.query_cache_enabled` and `pool.with_connection(&:query_cache_enabled)`.
        check("L684", &cache.is_enabled());
        check("L685", &cache.cached(async |c| c.is_enabled()).await);
    }
}

#[tokio::test]
async fn query_cache__test_cache_enabled_during_call() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    cache.cached(async |c| assert_cache(c, State::Clean)).await;
}

#[tokio::test]
async fn query_cache__test_query_cache_is_enabled_on_connections_established_after_middleware_runs()
{
    let cx = Cx::isolated_file(FIXTURES).await;
    // `clear_active_connections!`: a pool that has no connection yet.
    let db = cx.pool_with(|options| options.lazy_pool(true)).await;
    check("L657", &(db.pool_status().size > 0));
    // The cache is on before the first connection is made, and holds for the reads on it.
    let cache = Cached::new(&db);
    check("L660", &Box::pin(reads_cached(&cache)).await);
    cache.clear();
    check("L662", &!Box::pin(reads_cached(&db)).await);
}

#[tokio::test]
async fn query_cache__test_query_caching_is_local_to_the_current_thread() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.db();
    let cached = db
        .cached(async |c| {
            check("L669", &c.is_enabled());
            check("L670", &Box::pin(reads_cached(c)).await);
            // Another task, while this one's cache is on, reads the pool with no cache.
            let other = db.clone();
            tokio::spawn(async move {
                let first = Box::pin(reads_cached(&other)).await;
                (first, Box::pin(reads_cached(&other)).await)
            })
            .await
            .unwrap()
        })
        .await;
    check("L673", &cached.0);
    check("L674", &cached.1);
}

#[tokio::test]
async fn query_cache__test_exceptional_middleware_clears_and_disables_cache_on_error() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let cache = Cached::new(&tx);
    let run: loco_orm::Result<()> = async {
        Task::query().find(1).on(&cache).await?;
        Task::query().find(1).on(&cache).await?;
        // `assert_equal 1, query_cache.size` (a wrong size changes the error the oracle compares).
        let held = cache.len();
        Err(loco_orm::Error::Configuration(if held == 1 {
            "lol borked".to_owned()
        } else {
            format!("query cache held {held} statements")
        }))
    }
    .await;
    check_err("L121", &run);
    // The middleware's ensure: the cache is emptied and the pool's cache turned off.
    let stats = cache.finish();
    assert_state(Box::pin(reads_cached(&tx)).await, stats.size, State::Off);
}

// ---- bind values the cache keys on (QueryCacheMutableParamTest, D2929) ----------------------------

#[model(table_name = "json_objs")]
pub struct JsonObj {
    pub id: Id<JsonObj>,
    pub payload: Option<Json<serde_json::Value>>,
}

/// A hash used as a bind is read when the query is built: changing it afterwards cannot reach a
/// query that was already cached, and a query built from the changed hash is a different key.
#[tokio::test]
async fn query_cache__test_query_cache_handles_mutated_binds() {
    let mut m = loco_orm_conformance::mig::Mig::new().await;
    m.apply(|s| {
        s.create_table("json_objs", |t| {
            t.id();
            // `t.jsonb` on PostgreSQL (`query_cache_test.rb:880`); SQLite has one JSON type.
            t.jsonb("payload").null();
        });
    })
    .await
    .unwrap();
    let cache = Cached::new(m.db());
    JsonObj::new()
        .set(JsonObj::payload, Some(Json(serde_json::json!({"a": 1}))))
        .create()
        .on(&cache)
        .await
        .unwrap();
    let mut search = serde_json::json!({"a": 1});
    let _ = JsonObj::filter(JsonObj::payload.eq(Json(search.clone())))
        .first()
        .on(&cache)
        .await
        .unwrap();
    search["b"] = serde_json::json!(2);
    let found = JsonObj::filter(JsonObj::payload.eq(Json(search.clone())))
        .first()
        .on(&cache)
        .await
        .unwrap();
    check("L908", &found.map(|o| i64::from(*o.id.get())));
}

/// `QueryCache` does not lease a connection for a pool nobody used: turning the cache on, running the
/// request and turning it off leave the pool without one in use (`active_connections?`).
#[tokio::test]
async fn query_cache__test_query_cache_does_not_establish_connection_if_unconnected() {
    let _cx = Cx::new(&[]).await;
    let db = pool(QueryCacheSetting::Default).await;
    check("L646", &(db.pool_status().busy() > 0));
    let cache = db.query_cache();
    check(
        "L649",
        &cache.cached(async |_| db.pool_status().busy() > 0).await,
    );
    cache.clear();
    check("L652", &(db.pool_status().busy() > 0));
}

// ---- caches that share a connection or a pool (D2929) ---------------------------------------------

/// A write through one cache empties the caches of the other handles of the connection: the
/// background thread's `Post.delete_all` leaves the main thread's cache clean.
#[tokio::test]
async fn query_cache__test_query_cache_is_cleared_for_all_thread_when_a_connection_is_shared() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let main = Cached::new(&tx);
    assert_cache(&main, State::Clean);
    let _ = Post::query().first().on(&main).await;
    assert_cache(&main, State::Dirty);
    // The thread's request: its own cache over the shared connection.
    let thread = Cached::new(&tx);
    assert_cache(&thread, State::Clean);
    let _ = Post::query().first().on(&thread).await;
    assert_cache(&thread, State::Dirty);
    Post::query()
        .all_rows()
        .delete_all()
        .on(&thread)
        .await
        .unwrap();
    assert_cache(&thread, State::Clean);
    assert_cache(&main, State::Clean);
}

/// Each thread's cache is its own object (stable across calls), though the connection is shared.
#[tokio::test]
async fn query_cache__test_query_cache_is_enabled_in_threads_with_shared_connection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    assert_state(Box::pin(reads_cached(&tx)).await, 0, State::Off);
    let main = Cached::new(&tx);
    assert_cache(&main, State::Clean);
    check_held(
        "L733",
        &["assert_same"],
        main.cached(async |c| c.shares_cache_with(&main)).await,
    );
    let thread = Cached::new(&tx);
    assert_cache(&thread, State::Clean);
    check_held(
        "L742",
        &["assert_same"],
        thread.cached(async |c| c.shares_cache_with(&thread)).await,
    );
    check_held("L743", &["refute_same"], !thread.shares_cache_with(&main));
    check_held(
        "L750",
        &["assert_same"],
        main.cached(async |c| c.shares_cache_with(&main)).await,
    );
    check_held(
        "L753",
        &["assert_same"],
        main.cached(async |c| c.shares_cache_with(&main)).await,
    );
}

/// A `Topic` as the oracle recorded it: `content` is the YAML-serialized column, read back as its value,
/// and the timestamps are masked.
fn rails_topic(topic: &Topic) -> serde_json::Value {
    let mut value = topic.ser();
    if let Some(attributes) = value.get_mut("attributes") {
        if let Some(content) = attributes
            .get("content")
            .and_then(serde_json::Value::as_str)
            .map(|c| {
                c.trim_start_matches("--- ")
                    .trim_end_matches("\n...\n")
                    .to_owned()
            })
        {
            attributes["content"] = serde_json::Value::String(content);
        }
        for column in ["created_at", "updated_at"] {
            attributes[column] = serde_json::json!({ "__masked": true });
        }
    }
    value
}

/// A write through the writing pool empties the reading pool's cache, so the next read there sees it.
#[tokio::test]
async fn query_cache__test_clear_query_cache_is_called_on_all_connections() {
    let cx = Cx::isolated_file(FIXTURES).await;
    // The reading role has a pool of its own, on the database the writing role writes.
    let url = database_url(cx.db()).await;
    let db = cx.pool_with(|options| options.replica_url(url)).await;
    let base = Base("primary");
    let registry = Registry::new().connect(base, ShardKey::DEFAULT, db);
    let role = |role| registry.route(base, &Scope::new().role(role)).unwrap();
    let (reading, writing) = (role(Role::Reading), role(Role::Writing));
    let two_pools = reading.pool_id() != writing.pool_id();
    let (reading, writing) = (Cached::new(&reading), Cached::new(&writing));
    let topic = Topic::query().first().on(&reading).await.unwrap();
    check("L703", &topic.as_ref().map(rails_topic));
    let topic = topic
        .unwrap()
        .change()
        .set(Topic::title, "Topic title")
        .update()
        .on(&writing)
        .await
        .unwrap();
    check("L710", &topic.title);
    let again = Topic::query().first().on(&reading).await.unwrap();
    check("L714", &again.filter(|_| two_pools).map(|t| t.title));
}

/// The URL of the database `db` is connected to, for a second pool on it.
async fn database_url(db: &Db) -> String {
    match OracleDialect::current() {
        OracleDialect::Sqlite => {
            let sql = "SELECT file FROM pragma_database_list WHERE name = 'main'";
            let (file,) = raw::query::<(String,)>(sql).one().on(db).await.unwrap();
            format!("sqlite://{file}?mode=rw")
        }
        OracleDialect::Postgres => {
            let sql = "SELECT current_database()::text";
            let (name,) = raw::query::<(String,)>(sql).one().on(db).await.unwrap();
            let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
            let (server, _) = url.rsplit_once('/').expect("a database in ORM_PG_URL");
            format!("{server}/{name}")
        }
    }
}

/// A cache over a pool that has not opened a connection yet: the first read sends one statement, the second
/// none.
#[tokio::test]
async fn query_cache__test_cache_is_available_when_using_a_not_connected_connection() {
    let cx = Cx::isolated_file(FIXTURES).await;
    // `establish_connection(db_config)`: a new pool, which opens nothing until it is used.
    let db = cx.pool_with(|options| options.lazy_pool(true)).await;
    // `assert_not_predicate Task, :connected?`
    check("L562", &(db.pool_status().size == 0));
    let cache = Cached::new(&db);
    let (found, sql) = capture(Task::query().find(1).on(&cache)).await;
    found.unwrap();
    check("L565", &queries(&sql));
    let (found, sql) = capture(Task::query().find(1).on(&cache)).await;
    found.unwrap();
    check("L566", &queries(&sql));
}

// ---- connection identity across tasks (query_cache_test.rb:274, :1136) ----------------------------

/// The pool a Rails thread test runs on: a file for SQLite (separate connections to `:memory:` are separate
/// databases), the run's database for PostgreSQL.
async fn thread_pool(tag: &str) -> Db {
    let url = match OracleDialect::current() {
        OracleDialect::Sqlite => {
            let dir = std::env::temp_dir().join(format!("loco_qc_{}_{tag}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            format!("sqlite://{}?mode=rwc", dir.join("db.sqlite3").display())
        }
        OracleDialect::Postgres => std::env::var("ORM_PG_URL").expect("ORM_PG_URL"),
    };
    Db::connect_with(ConnectOptions::new(url).lazy_pool(true))
        .await
        .unwrap()
}

/// A Rails identity comparison (`assert_equal` / `refute_equal` of connection objects).
fn same_conn(key: &str, kind: &str, held: bool) {
    loco_orm_conformance::oracle::check_held(key, &[kind], held);
}

/// Two tasks asking for a connection while the first has let its lease go get the one idle slot; while the first
/// holds another lease, a second task's slot is a different one.
#[tokio::test]
async fn query_cache__test_query_cache_across_threads() {
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.pool_with(|options| options.lazy_pool(true)).await;
    let pool = db.connection_pool();
    let thread_1 = pool.lease_connection().await.unwrap().id();
    same_conn("L292", "refute_predicate", thread_1 > 0);
    pool.release_connection();
    // The plain pool is not cached; each request's cache is its own handle over it.
    assert_state(Box::pin(reads_cached(&db)).await, 0, State::Off);
    let cache = db.query_cache();
    assert_cache(&cache, State::Clean);
    Task::query().find(1).on(&cache).await.unwrap();
    assert_cache(&cache, State::Dirty);
    assert_uncached(&db).await;
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let (checked_tx, checked_rx) = tokio::sync::oneshot::channel::<()>();
    let (other, p) = (db.clone(), pool.clone());
    let worker = tokio::spawn(async move {
        let thread_2 = p.lease_connection().await.unwrap().id();
        same_conn("L312", "assert_equal", thread_2 == thread_1);
        assert_state(Box::pin(reads_cached(&other)).await, 0, State::Off);
        let cache = other.query_cache();
        assert_cache(&cache, State::Clean);
        Task::query().find(1).on(&cache).await.unwrap();
        assert_cache(&cache, State::Dirty);
        started_tx.send(thread_2).unwrap();
        checked_rx.await.unwrap();
        // The other task's lease and reads leave this task's cache as it was.
        assert_cache(&cache, State::Dirty);
        p.release_connection();
        cache.finish();
    });
    let thread_2 = started_rx.await.unwrap();
    let thread_1_again = pool.lease_connection().await.unwrap().id();
    same_conn("L331", "refute_equal", thread_1_again != thread_2);
    checked_tx.send(()).unwrap();
    worker.await.unwrap();
    assert_uncached(&db).await;
    let left = cache.finish().size;
    pool.release_connection();
    assert_uncached(&db).await;
    assert_state(Box::pin(reads_cached(&db)).await, left, State::Off);
}

/// `assert_cache :off` on a connection given back to the pool, which has no cache at all (`nil`).
async fn assert_uncached(db: &Db) {
    let on = Box::pin(reads_cached(db)).await;
    check("L852", &on.then_some(true));
    check("L854", &on.then_some(Store));
}

/// A pinned pool (the transactional test's) hands every task the same connection.
#[tokio::test]
async fn query_cache__test_threads_use_the_same_connection() {
    let _cx = Cx::new(&[]).await;
    let db = thread_pool("sameconn").await;
    let pool = db.connection_pool();
    pool.pin_connection(true).await.unwrap();
    let connection_1 = pool.lease_connection().await.unwrap().id();
    let p = pool.clone();
    let connection_2 = tokio::spawn(async move { p.lease_connection().await.unwrap().id() })
        .await
        .unwrap();
    same_conn("L1145", "assert_equal", connection_1 == connection_2);
}

/// `QuerySerializedParamTest::YAMLObj` with `serialize :payload` over any YAML document.
#[model(table_name = "yaml_objs")]
pub struct YamlDocObj {
    pub id: Id<YamlDocObj>,
    pub payload: Option<Coded<Yaml<serde_json::Value>>>,
}

/// A topic as Rails records it: the columns, `content` decoded (`serialize :content`).
fn shown_topic(
    topic: &loco_orm_conformance::ar::assoc::xg::round_trip::Topic,
) -> serde_json::Value {
    let mut value = loco_orm_conformance::ser::record(topic);
    value["attributes"]["content"] = serde_json::json!(topic.content.0);
    value
}

#[tokio::test]
async fn query_cache__test_query_serialized_active_record() {
    use loco_orm_conformance::ar::assoc::xg::round_trip::Topic as RtTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ddl = match OracleDialect::current() {
        OracleDialect::Sqlite => {
            "CREATE TABLE yaml_objs (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, payload text)"
        }
        OracleDialect::Postgres => "CREATE TABLE yaml_objs (id serial PRIMARY KEY, payload text)",
    };
    raw::execute(ddl).run().on(&tx).await.unwrap();
    let mut topic = RtTopic::query().first().on(&tx).await.unwrap().unwrap();
    check("L949", &shown_topic(&topic));
    // The document holds the whole topic under the key Rails' symbol `:topic` is shown as.
    let payload = |t: &RtTopic| {
        Coded::<Yaml<serde_json::Value>>(serde_json::json!({ ":topic": shown_topic(t) }))
    };
    YamlDocObj::new()
        .set(YamlDocObj::payload, payload(&topic))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let record = |o: &YamlDocObj| {
        serde_json::json!({
            "__record": "QuerySerializedParamTest::YAMLObj",
            "attributes": {"id": o.id.get(), "payload": o.payload.as_ref().map(|p| p.0.clone())},
        })
    };
    let found = YamlDocObj::filter(YamlDocObj::payload.eq(payload(&topic)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L954", &found.as_ref().map(record));
    // The relation holds the document it was built with: changing the topic afterwards does not change it.
    let relation = YamlDocObj::filter(YamlDocObj::payload.eq(payload(&topic)));
    topic.title = Some("New Title".to_owned());
    check(
        "L958",
        &relation.first().on(&tx).await.unwrap().as_ref().map(record),
    );
    let again = YamlDocObj::filter(YamlDocObj::payload.eq(payload(&topic)))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L960", &again.as_ref().map(record));
}
