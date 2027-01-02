---
title: Use the cache
description: Configure a cache driver (null/in-memory/database/Redis) and use get/insert/get_or_insert with expiry, ping, and clear.
sidebar:
  order: 31
---

Goal: cache a value (a computed result, an external API response, a hot query) behind a key, with an optional TTL, using a driver you can swap per environment.

`ctx.cache` is available in every controller, task, and worker. Values are serialized as JSON strings under the hood, so anything `Serialize + DeserializeOwned` can go in.

## 1. Configure a driver

Cache drivers are configured entirely in YAML — no code changes needed to switch drivers between environments.

```yaml
# config/development.yaml — in this process, no external dependency
cache:
  kind: InMem
  max_capacity: 33554432 # optional, entries; default 32 * 1024 * 1024
```

```yaml
# config/production.yaml — shared across processes
cache:
  kind: Redis
  uri: "<%= get_env(name='REDIS_CACHE_URL', default='redis://127.0.0.1:6379') %>"
  max_size: 10 # required — max pool connections
```

```yaml
# config/production.yaml — shared across processes, no Redis: entries live in
# the app's own database (Postgres or SQLite), in a `loco_cache` table
cache:
  kind: Database
  sweep_every: 100  # optional — delete expired rows after this many writes; 0 never sweeps
  sweep_batch: 1000 # optional — at most this many rows per sweep
```

```yaml
# omit the `cache` key entirely, or set explicitly — this is the default
cache:
  kind: "Null"
```

`InMem` needs no feature; `Database` needs a database feature, `sqlite` (on by default) or `postgres`; `Redis` needs `redis` (off by default — add it to your `Cargo.toml`). See the [feature flags reference](/docs/reference/feature-flags).

### The database cache

`kind: Database` is Loco's version of Rails' Solid Cache. It stores entries in the `loco_cache` table of `ctx.db`, so it works on Postgres and SQLite, is shared by every process that uses the database, and survives restarts. Loco creates the table if it is missing, in `cargo loco db prepare` and `db migrate`, when the app boots, and on first use, so there is no migration to write.

- An entry past its TTL counts as missing as soon as it expires. Expired rows are physically deleted in batches: every `sweep_every` writes, up to `sweep_batch` rows go.
- It is a database table, so a read costs a query. Use `InMem` for values you read on every request and `Database` for the shared, durable ones.
- The cache shares the database's write lock. On SQLite that makes a write-heavy cache compete with your other writes; see [Run SQLite in production](/docs/how-to/run-sqlite-in-production).

If you omit `cache` from the config file altogether, Loco falls back to the **`Null` driver**: `get()` always returns `None`, and every other operation (`insert`, `insert_with_expiry`, `remove`, `clear`, `contains_key`, `ping`, `increment`, `lock`) returns an error. The first read or write of a process also logs a warning. This is a fail-fast default for "you haven't configured a real cache" — don't ship it to production by accident.

## 2. Insert and read values

```rust
use loco_rs::cache;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize)]
struct User {
    name: String,
    age: u32,
}

async fn cache_basics(ctx: &AppContext) -> Result<()> {
    ctx.cache.insert("greeting", &"hello".to_string()).await?;

    let user = User { name: "Alice".to_string(), age: 30 };
    ctx.cache.insert("user:1", &user).await?;

    let greeting: Option<String> = ctx.cache.get("greeting").await?;
    let cached_user: Option<User> = ctx.cache.get("user:1").await?;

    let exists: bool = ctx.cache.contains_key("user:1").await?;

    ctx.cache.remove("greeting").await?;
    Ok(())
}
```

## 3. Set a TTL with `insert_with_expiry`

```rust
use std::time::Duration;

ctx.cache
    .insert_with_expiry("greeting", &"hello".to_string(), Duration::from_secs(300))
    .await?;
```

On Redis the TTL of a value counts in whole seconds: a fraction is dropped, and less than one second becomes one second.

## 4. Cache the result of a computation with `get_or_insert`

`get_or_insert` returns the cached value if present, otherwise runs the given future, stores the result, and returns it. `get_or_insert_with_expiry` does the same but attaches a TTL to the freshly-computed value.

```rust
let posts = ctx
    .cache
    .get_or_insert::<i64, _>("count:posts", async {
        Ok(Post::count().await?)
    })
    .await?;
```

```rust
use std::time::Duration;

let posts = ctx
    .cache
    .get_or_insert_with_expiry::<i64, _>(
        "count:posts",
        Duration::from_secs(3600),
        async { Ok(Post::count().await?) },
    )
    .await?;
```

## 5. Health-check and clear

```rust
// Fails if the backing store (e.g. Redis) is unreachable.
ctx.cache.ping().await?;

// Wipe the cache.
ctx.cache.clear().await?;
```

> **Redis caveat:** `Cache::clear()` on the Redis driver issues **`FLUSHDB`** — it flushes the *entire* Redis logical database, not just the keys your app put there. If other data (session store, queue, another app) shares that same Redis DB/instance, `clear()` will delete it too. Point cache at its own Redis DB (`redis://host:6379/1`, a separate `db` index) if you need to isolate it, and treat `clear()` as a blunt, whole-database operation.

## 6. Count things atomically with `increment`

`increment` adds to an integer and returns the new value as one atomic step. A missing or expired key counts as `0`. Use it instead of `get` followed by `insert`, which loses updates when two requests overlap.

```rust
use std::time::Duration;

// "5 login attempts per 10 minutes": the TTL is set when the counter is
// created, and later calls do not move it.
let attempts = ctx
    .cache
    .increment_with_expiry("login-attempts:42", 1, Duration::from_secs(600))
    .await?;

let left = ctx.cache.decrement("stock:7", 1).await?;

// Counters are plain integers.
let n: Option<i64> = ctx.cache.get("login-attempts:42").await?;
```

`increment` on a key holding anything but an integer, or past the `i64` range, returns `CacheError::NotAnInteger`.

## 7. Let only one caller do the work with `lock`

`lock` tries to take a named lock without waiting. It returns a guard, or `None` when the lock is held. Every lock has a TTL, so a crashed holder frees it.

```rust
use std::time::Duration;

if let Some(lock) = ctx.cache.lock("count:posts", Duration::from_secs(30)).await? {
    let posts = Post::count().await?; // your own slow work
    ctx.cache.insert("count:posts", &posts).await?;
    lock.extend(Duration::from_secs(30)).await?; // false if we no longer own it
    lock.release().await?; // false if it expired or was taken over
}
```

`with_lock` wraps that: it releases the lock whether the closure returns `Ok` or `Err`, and yields `None` when the lock was held.

```rust
use std::time::Duration;

let posts: Option<i64> = ctx
    .cache
    .with_lock("count:posts", Duration::from_secs(30), || async {
        Ok::<_, Error>(Post::count().await?)
    })
    .await?;
```

The guard carries a random owner token; `release` and `extend` only act while the stored token is still theirs, so a late release never removes someone else's lock. A guard that is dropped without `release` keeps the lock until its TTL. The lock is not reentrant, and it is stored under `loco:lock:<key>`, apart from any cached value with the same name.

Treat it as an efficiency lock: it prevents duplicate work. Anything that must never happen twice still needs a database constraint.

## 8. Serve stale while one caller refreshes with `get_or_refresh`

```rust
use std::time::Duration;
use loco_rs::cache::Refresh;

// Fresh for 60 s, then served stale for up to 10 min while one caller refreshes.
let titles: Vec<String> = ctx
    .cache
    .get_or_refresh(
        "titles:home",
        Refresh::fresh(Duration::from_secs(60)).stale(Duration::from_secs(600)),
        || async {
            Ok::<_, Error>(Post::query().order(Post::id.desc()).limit(10).pluck(Post::title).await?)
        },
    )
    .await?;
```

- **Fresh:** the stored value is returned.
- **Stale:** one caller wins a lock, runs the closure inline, stores and returns the new value. The others get the old value immediately. If the closure fails, the winner gets the error and the old value stays until the stale window ends.
- **Missing:** every caller runs the closure; there is nothing stale to serve.

The key holds an envelope around the value, so read it only through `get_or_refresh`. Nothing is refreshed in the background.

### What each driver guarantees

| | `InMem` | `Redis` | `Database` |
|---|---|---|---|
| `increment` | Atomic under the store mutex. | Atomic: one Lua script (`INCRBY`, plus `PEXPIRE` when the call created the key). | Atomic: one `INSERT ... ON CONFLICT DO UPDATE ... RETURNING` statement. |
| `lock` | Atomic in this process only. | `SET key token NX PX ttl`: atomic on a single node. Not Redlock; a failover can lose the lock. | One `INSERT ... ON CONFLICT DO UPDATE ... WHERE expired` statement; exclusive across every process sharing the database. |
| `release` / `extend` | Compare under the mutex. | Lua compare-and-`DEL` / compare-and-`PEXPIRE`. | One `DELETE` / `UPDATE` that matches the token. |
| Time source | The app's clock (`ctx.clock`). | The Redis server; it does not follow `ctx.clock.travel`. | The app's clock (`ctx.clock`). |

The `Null` cache returns `CacheError::Unsupported` for all of these. An `InMem` lock or counter is per process: with more than one instance, use `Database` or `Redis`.

## 9. Verify

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App; // `myapp` is the name of your package

#[tokio::test]
async fn can_get_or_insert() {
    let app = boot_test::<App>().await.unwrap();
    let app_ctx = &app.ctx;
    let key = "loco";

    assert_eq!(app_ctx.cache.get::<String>(key).await.unwrap(), None);

    let result = app_ctx
        .cache
        .get_or_insert::<String, _>(key, async { Ok("loco-cache-value".to_string()) })
        .await
        .unwrap();

    assert_eq!(result, "loco-cache-value");
    assert_eq!(
        app_ctx.cache.get::<String>(key).await.unwrap(),
        Some("loco-cache-value".to_string())
    );
}
```

## Reference

- Every `cache:` YAML key (`kind`, `max_capacity`, `uri`, `max_size`, `sweep_every`, `sweep_batch`): [Configuration reference § cache](/docs/reference/configuration#cache)
- the `redis` feature flag: [Feature flags reference](/docs/reference/feature-flags)
