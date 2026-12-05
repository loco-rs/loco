//! `query_cache_test.rb`.
//!
//! Rails' `Task.cache { .. }` is a `Cached` over the test's transaction (D119): the cache
//! is the handle, not the thread. `assert_queries_count(n) { .. }` is the number of
//! statements `capture` saw: a cache hit sends none.

use loco_orm_conformance::models::{Post, Task, Topic};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use loco_orm::raw;

/// `fixtures :tasks, :topics, :categories, :posts, :categories_posts` (`query_cache_test.rb:10`).
const FIXTURES: &[&str] = &["tasks", "topics", "categories", "posts", "categories_posts"];

fn size<E: Executor>(cache: &Cached<'_, E>) -> i64 {
    i64::try_from(cache.len()).unwrap_or(-1)
}

macro_rules! new_post {
    ($c:expr) => {
        Post::new().title("a new post").body("and a body").create($c)
    };
}

fn queries(sql: &Sql) -> usize {
    sql.statements.len()
}

#[tokio::test]
async fn query_cache__test_execute_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `Post.first`, then `execute("SELECT 1")` empties the cache.
    let _ = Post::query().first(&cache).await;
    check("L48", &size(&cache));
    let _ = raw::execute("SELECT 1").run(&cache).await;
    check("L51", &size(&cache));
}

#[tokio::test]
async fn query_cache__test_writes_should_always_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first(&cache).await;
    check("L80", &size(&cache));
    // `Post.lease_connection.uncached { Post.create!(..) }`: a write inside `uncached` still
    // empties the cache.
    let made = cache
        .uncached(async |c| Post::new().title("a new post").body("and a body").create(c).await)
        .await;
    assert!(made.is_ok());
    check("L86", &size(&cache));
}

#[tokio::test]
async fn query_cache__test_reads_dont_clear_disabled_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first(&cache).await;
    check("L99", &size(&cache));
    let _ = cache.uncached(async |c| Post::query().count(c).await).await;
    check("L104", &size(&cache));
}

#[tokio::test]
async fn query_cache__test_find_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // No cache: two finds, two statements.
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &tx).await;
        Task::query().find(1, &tx).await
    })
    .await;
    check("L385", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &cache).await;
        Task::query().find(1, &cache).await
    })
    .await;
    check("L390", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_cache_multi_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &cache).await;
        let _ = Task::query().find(1, &cache).await;
        Task::query().find(2, &cache).await
    })
    .await;
    check("L396", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_find_queries_with_multi_cache_blocks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // The inner `Task.cache` is the same cache: nothing is dropped when it ends.
    let (_, sql) = capture(cache.cached(async |c| {
        let _ = Task::query().find(1, c).await;
        Task::query().find(2, c).await
    }))
    .await;
    check("L403", &queries(&sql));
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &cache).await;
        let _ = Task::query().find(1, &cache).await;
        Task::query().find(2, &cache).await
    })
    .await;
    check("L405", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_count_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Task::query().count(&cache).await;
        Task::query().count(&cache).await
    })
    .await;
    check("L411", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_exists_queries_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Post::query().exists(&cache).await;
        Post::query().exists(&cache).await
    })
    .await;
    check("L417", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_select_all_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `select_all(Post.all)`: the typed read of the whole relation.
    let (_, sql) = capture(async {
        let _ = Post::query().all(&cache).await;
        Post::query().all(&cache).await
    })
    .await;
    check("L423", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_select_one_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `select_one`: the first row of the relation, twice.
    let (_, sql) = capture(async {
        let _ = Post::query().limit(1).all(&cache).await;
        Post::query().limit(1).all(&cache).await
    })
    .await;
    check("L431", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_select_value_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `select_value`: one column of the first row.
    let (_, sql) = capture(async {
        let _ = Post::query().select(Post::title).limit(1).all(&cache).await;
        Post::query().select(Post::title).limit(1).all(&cache).await
    })
    .await;
    check("L439", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_select_values_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Post::query().select(Post::title).all(&cache).await;
        Post::query().select(Post::title).all(&cache).await
    })
    .await;
    check("L447", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_select_rows_with_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Post::query().select((Post::id, Post::title)).all(&cache).await;
        Post::query().select((Post::id, Post::title)).all(&cache).await
    })
    .await;
    check("L455", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_dups_results_correctly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // A row read from the cache is the caller's own: Rust has no shared mutable result, so
    // the second read (`task.reload`) is the stored value again, not what was set locally.
    let task = Task::query().find(1, &cache).await.unwrap();
    check("L465", &task.starting);
    let again = Task::query().find(1, &cache).await.map(|t| t.starting);
    check("L468", &again);
}

#[tokio::test]
async fn query_cache__test_cache_does_not_raise_exceptions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (found, sql) = capture(async {
        let first = Task::query().find(1, &cache).await;
        let second = Task::query().find(1, &cache).await;
        first.and(second)
    })
    .await;
    check("L497", &queries(&sql));
    // `assert_not_predicate logger, :exception?`: no read raised.
    check("L500", &found.is_ok());
}

#[tokio::test]
async fn query_cache__test_cache_is_flat() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Topic::query().find(1, &cache).await;
        Topic::query().find(1, &cache).await
    })
    .await;
    check("L523", &queries(&sql));
    // `ActiveRecord::Base.cache` and `Task.cache` are one cache: another model, the same block.
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &cache).await;
        Task::query().find(1, &cache).await
    })
    .await;
    check("L527", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_cache_does_not_wrap_results_in_arrays() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `select_value("SELECT count(*) AS count_all FROM tasks")`.
    let n = Task::query().count(&cache).await;
    check("L533", &n);
}

#[tokio::test]
async fn query_cache__test_cache_is_ignored_for_locked_relations() {
    // SQLite has no row locks; Rails ignores the clause there, loco-orm refuses it.
    if known_gap(OracleDialect::Sqlite, "sqlite-row-lock") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let lock = || Task::query().filter(Task::id.eq(Id::new(1))).for_update().all(&cache);
        let _ = lock().await;
        lock().await
    })
    .await;
    check("L541", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_cache_is_available_when_connection_is_connected() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Task::query().find(1, &cache).await;
        Task::query().find(1, &cache).await
    })
    .await;
    check("L550", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_executes_new_queries_within_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let titled = || Post::query().filter(Post::title.eq("test"));
    let (n, sql) = capture(titled().all(&cache)).await;
    check("L576", &queries(&sql));
    assert_eq!(n.map(|v| v.len()).ok(), Some(0));
    let (_, sql) = capture(titled().all(&cache)).await;
    check("L581", &queries(&sql));
    let (_, sql) = capture(cache.uncached(async |c| titled().all(c).await)).await;
    check("L587", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_doesnt_leak_cached_results_of_rolled_back_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let rollback = || Post::query().filter(Post::title.eq("rollback"));
    let post = Post::query().first(&cache).await.unwrap().unwrap();
    for (inside, outside, plain) in [
        ("L599", "L603", "L606"),
        ("L612", "L618", "L621"),
    ] {
        let seen = cache
            .transaction(async |sp| {
                post.clone().change().title("rollback").update(sp).await?;
                let n = rollback().count(sp).await?;
                check(inside, &n);
                // `raise ActiveRecord::Rollback` (first block) / `raise "broken"` (second).
                Err::<(), _>(Error::Configuration("rollback".to_owned()))
            })
            .await;
        assert!(seen.is_err());
        check(outside, &rollback().count(&cache).await);
        let direct = cache.uncached(async |c| rollback().count(c).await).await;
        check(plain, &direct);
    }
}

#[tokio::test]
async fn query_cache__test_query_cached_even_when_types_are_reset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Warm, then read again: column information is not a runtime cache here, so nothing
    // the test resets exists; the read is still answered from the cache.
    let _ = Task::query().find(1, &cache).await;
    let (_, sql) = capture(Task::query().find(1, &cache)).await;
    check("L638", &queries(&sql));
}

#[tokio::test]
async fn query_cache__test_query_cache_uncached_dirties() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first(&cache).await;
    let before = size(&cache);
    let _ = cache.uncached_clean(async |c| new_post!(c).await).await;
    check("L794", &(size(&cache) - before));
    let held = size(&cache);
    let _ = cache.uncached(async |c| new_post!(c).await).await;
    check("L798", &serde_json::json!({ "from": held, "to": size(&cache) }));
}

#[tokio::test]
async fn query_cache__test_query_cache_connection_uncached_dirties() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first(&cache).await;
    let before = size(&cache);
    let _ = cache.uncached_clean(async |c| new_post!(c).await).await;
    check("L808", &(size(&cache) - before));
    let held = size(&cache);
    let _ = cache.uncached(async |c| new_post!(c).await).await;
    check("L812", &serde_json::json!({ "from": held, "to": size(&cache) }));
}

#[tokio::test]
async fn query_cache__test_query_cache_uncached_dirties_disabled_with_nested_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let _ = Post::query().first(&cache).await;
    // `uncached(dirties: false) { cache { create } }`: the inner `cache` dirties again.
    let held = size(&cache);
    let _ = cache
        .uncached_clean(async |c| c.cached(async |c| new_post!(c).await).await)
        .await;
    check("L822", &serde_json::json!({ "from": held, "to": size(&cache) }));
    let _ = Post::query().first(&cache).await;
    let held = size(&cache);
    let _ = cache
        .uncached_clean(async |c| c.cached(async |c| new_post!(c).await).await)
        .await;
    check("L831", &serde_json::json!({ "from": held, "to": size(&cache) }));
}

#[tokio::test]
async fn query_cache__test_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `Task.cache { find; Task.uncached { find } }` empties the cache once: when the block ends.
    let _ = Task::query().find(1, &cache).await;
    let _ = cache.uncached(async |c| Task::query().find(1, c).await).await;
    check("L991", &i64::try_from(cache.finish().clears).unwrap_or(-1));
}

#[tokio::test]
async fn query_cache__test_enable_disable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1009", &i64::try_from(Cached::new(&tx).finish().clears).unwrap_or(-1));
    let nested = Cached::new(&tx);
    nested.cached(async |_| {}).await;
    check("L1013", &i64::try_from(nested.finish().clears).unwrap_or(-1));
}

/// How many times `cache` was emptied while `write` ran.
async fn clears_during<E: Executor, T>(
    cache: &Cached<'_, E>,
    write: impl std::future::Future<Output = T>,
) -> i64 {
    let before = cache.stats().clears;
    let _ = write.await;
    i64::try_from(cache.stats().clears - before).unwrap_or(-1)
}

#[tokio::test]
async fn query_cache__test_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = clears_during(&cache, async {
        let task = Task::query().find(1, &cache).await?;
        task.change().starting(tx.now().naive_utc()).update(&cache).await
    })
    .await;
    check("L1020", &n);
}

#[tokio::test]
async fn query_cache__test_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = clears_during(&cache, async {
        let task = Task::query().find(1, &cache).await?;
        task.delete(&cache).await
    })
    .await;
    check("L1030", &n);
}

#[tokio::test]
async fn query_cache__test_insert() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let n = clears_during(&cache, Task::new().create(&cache)).await;
    check("L1038", &n);
}

#[tokio::test]
async fn query_cache__test_insert_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    let one = clears_during(&cache, Task::insert_many([Task::new().starting(now)]).on_conflict_ignore().run(&cache)).await;
    check("L1048", &one);
    let many = clears_during(&cache, Task::insert_many([Task::new().starting(now)]).on_conflict_ignore().run(&cache)).await;
    check("L1052", &many);
}

#[tokio::test]
async fn query_cache__test_insert_all_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    let one = clears_during(&cache, Task::insert_many([Task::new().starting(now)]).run(&cache)).await;
    check("L1060", &one);
    let many = clears_during(&cache, Task::insert_many([Task::new().starting(now)]).run(&cache)).await;
    check("L1064", &many);
}

#[tokio::test]
async fn query_cache__test_upsert_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let now = tx.now().naive_utc();
    let one = clears_during(&cache, Task::upsert(Task::new().starting(now)).on_conflict(Task::id).update_all().run(&cache)).await;
    check("L1074", &one);
    let many = clears_during(&cache, Task::upsert_many([Task::new().starting(now)]).on_conflict(Task::id).update_all().run(&cache)).await;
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
            raw::query::<(i64,)>(sql).all(cache).await
        }
    };
    let (_, sql) = capture(async { let _ = select(1).await; let _ = select(2).await; select(1).await }).await;
    check("L1112", &queries(&sql));
    let (_, sql) = capture(async { let _ = select(3).await; select(3).await }).await;
    check("L1118", &queries(&sql));
    let (_, sql) = capture(select(1)).await;
    check("L1123", &queries(&sql));
    let (_, sql) = capture(select(2)).await;
    check("L1127", &queries(&sql));
}
