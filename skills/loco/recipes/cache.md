# Caching

`ctx.cache`. Never a `HashMap` in a `OnceLock`, never `moka` or `lru` directly —
Loco already wraps them.

---

## The trap: a `Null` cache stores nothing

`CacheConfig` defaults to **`Null`**, which applies to any app without a
`cache:` block. A `Null` cache returns `None` from every read, and every other operation
(`insert`, `insert_with_expiry`, `remove`, `clear`, `contains_key`, `ping`)
**returns an error** saying `cache.kind is Null`. So read-through helpers such as
`get_or_insert_with_expiry` fail on every miss, and code that discards the
write (`let _ = ctx.cache.insert(..)`) silently caches nothing. The first read or
write (`get`, `insert`, `insert_with_expiry`, `remove`, `clear`) per process also logs a `warn`.

**`loco new` writes the block for you**: `kind: InMem` in
`config/development.yaml` and `config/test.yaml`, and in `config/production.yaml`
`kind: Database` when the app has a database (`kind: InMem` otherwise). An older
app, or one whose features were trimmed, may lack it; add it to **every**
environment you care about, including `config/test.yaml`:

```yaml
cache:
  kind: InMem
  max_capacity: 33554432      # entries (not bytes); optional, defaults to 33554432
```

`max_capacity` counts **entries**; the least recently used are evicted first
(from 16,384 entries up, within one of 16 parts that keys are divided over).
If a cache "isn't working," check that this block exists before debugging your
keys. (Rails' test env uses a null store that computes through; Loco's `Null`
driver errors on writes, so keep a real cache in `test.yaml`.)

`InMem` is always compiled in and needs no change to `Cargo.toml`. Redis does:

```toml
loco-rs = { version = "2.0", features = ["redis"] }
```

```yaml
cache:
  kind: Redis
  uri: <%= get_env(name="REDIS_URL", default="redis://127.0.0.1") %>
  max_size: 10 # connections in the pool
```

Or keep the cache in the app's own database, with no Redis and no feature to
enable beyond a database driver (`sqlite` is a default feature). This is the Solid Cache equivalent:

```yaml
cache:
  kind: Database          # Postgres or SQLite
  sweep_every: 100        # optional: delete expired rows every N writes (0 = never)
  sweep_batch: 1000       # optional: at most N rows per sweep
```

Entries live in a `loco_cache` table that Loco creates itself at boot — do
not write a migration for it. An expired entry reads as missing at once; the
rows are deleted later, in batches. A read is a query, so keep `InMem` for
values read on every request.

Cache calls run on the app's database like a model's, as Rails runs Solid
Cache. Inside a `transaction(..)` block they join it:
a cache write, a counter or a lock taken in a block that rolls back is rolled
back too, and needs no second connection. A cache write that must outlive a
failed block (a rate-limit counter) goes after the block. `InMem` and `Redis`
have no transactions, so in development and test (`InMem`) such a write is
never rolled back; production with `Database` rolls it back.

Use `InMem` in development and test. In production, as soon as there is more
than one process — an in-memory cache is per-process, so two web workers have
two different caches and neither sees the other's entries — use `Database` (one
less service) or `Redis`.

---

## The API

All of it is on `ctx.cache`, all `async`.

| Method | Use |
|---|---|
| `get::<T>(key)` | `Ok(None)` on a miss — not an error |
| `insert(key, &value)` | store, no expiry |
| `insert_with_expiry(key, &value, duration)` | store with a TTL |
| `get_or_insert(key, fut)` | read, or compute-and-store on a miss |
| `get_or_insert_with_expiry(key, duration, fut)` | the same, with a TTL |
| `contains_key(key)` | presence without deserializing |
| `remove(key)` | invalidate one entry |
| `clear()` | invalidate everything |
| `ping()` | driver health |
| `increment(key, delta)` / `decrement(key, delta)` | atomic counter; returns the new value, a missing key counts as 0 |
| `increment_with_expiry(key, delta, ttl)` | the same; the TTL starts when the counter is created and does not move |
| `lock(key, ttl)` | try to take a lock without waiting; `Ok(None)` when it is held |
| `with_lock(key, ttl, \|\| async { .. })` | run a closure under the lock; `Ok(None)` when it is held |
| `get_or_refresh(key, Refresh, \|\| async { .. })` | stale-while-revalidate read-through |

Values are serialized, so `T` needs `Serialize` + `DeserializeOwned`. A
`#[model]` struct derives neither on its own; add
`#[derive(serde::Serialize, serde::Deserialize)]` to one you cache.

## The normal shape

Read-through on a hot lookup, with a TTL:

```rust
use std::time::Duration;

#[model(crate = loco_rs::orm)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Link {
    pub id: Id<Link>,
    pub slug: String,
    pub url: String,
}

impl Link {
    /// # Errors
    /// A not-found error (404) when no such slug exists.
    pub async fn find_by_slug(slug: &str, ctx: &AppContext) -> Result<Self> {
        let key = format!("link:{slug}");
        ctx.cache
            .get_or_insert_with_expiry(&key, Duration::from_secs(300), async {
                Ok(Self::find_by(Self::slug.eq(slug)).await.required()?)
            })
            .await
    }
}
```

The closure passed to `get_or_insert*` is a **future**, and its `Output` must be
the same `Result` type the call returns. A mismatch here produces a long,
unhelpful trait-bound error — see `errors.md`.

## Counters and rate limits

`increment` adds to an integer and returns the new value in one atomic step.
Never write it as `get` then `insert`: two requests that run at once both read
the same number and one update is lost.

```rust
use std::time::Duration;

// "5 login attempts per 10 minutes": the window opens at the first attempt
// and later attempts do not extend it.
let key = format!("login-attempts:{email}");
let attempts = ctx
    .cache
    .increment_with_expiry(&key, 1, Duration::from_secs(600))
    .await?;
if attempts > 5 {
    return Err(Error::Message("too many attempts, try again later".to_string()));
}
```

- A missing or expired key counts as `0`, so there is nothing to initialize.
- `decrement(key, n)` is `increment(key, -n)`; the result can go below zero.
- A counter is a plain integer: read it with `get::<i64>(key)`, reset it with
  `remove(key)`.
- `increment` on a key that holds something else, or past the `i64` range, is
  `CacheError::NotAnInteger`.

## Locks

`lock` is a non-blocking try: it returns a guard, or `None` when someone else
holds the lock. Every lock has a TTL, so a process that dies frees it.

```rust
use std::time::Duration;

// Closure form: released on `Ok` and on `Err`. `None` means it was held.
let total = ctx
    .cache
    .with_lock("count:posts", Duration::from_secs(30), || async {
        Ok::<_, Error>(Post::count().await?)
    })
    .await?;
if total.is_none() {
    tracing::info!("another worker is already counting");
}
```

```rust
use std::time::Duration;

// Guard form, for work that needs to renew the lock as it goes.
if let Some(lock) = ctx.cache.lock("warm:posts", Duration::from_secs(30)).await? {
    for post in Post::query().limit(100).all().await? {
        ctx.cache.insert(&format!("post-title:{}", post.id), &post.title).await?;
        if !lock.extend(Duration::from_secs(30)).await? {
            break; // the TTL ran out and someone else may hold it now
        }
    }
    lock.release().await?;
}
```

- Give the lock a TTL longer than the work normally takes, and `extend` it in
  long loops. When the TTL runs out mid-work, a second holder can start.
- `release` and `extend` return `false` when the guard no longer owns the lock.
  They never touch a lock that someone else has taken over.
- A guard dropped without `release` (an early `?`, for example) keeps the lock
  until its TTL; prefer `with_lock`, which releases on both paths.
- Not reentrant: the holder calling `lock` again gets `None`.
- A lock named `x` and a cached value named `x` do not collide (the lock is
  stored under `loco:lock:x`).
- It is an **efficiency lock**: it stops two workers doing the same job. What
  must never happen twice (a charge, a unique row) still needs a database
  constraint or a transaction.

## Stale-while-revalidate

A plain `get_or_insert_with_expiry` on a hot key stampedes: the moment the
entry expires, every request recomputes it at once. `get_or_refresh` keeps the
old value around for a stale window and lets exactly one caller recompute.

```rust
use std::time::Duration;
use loco_rs::cache::Refresh;

// Fresh for 60 s. For 10 minutes after that, one caller reads the titles
// while everyone else is served the previous one immediately.
let policy = Refresh::fresh(Duration::from_secs(60)).stale(Duration::from_secs(600));
let titles: Vec<String> = ctx
    .cache
    .get_or_refresh("titles:home", policy, || async {
        Ok::<_, Error>(Post::query().order(Post::id.desc()).limit(10).pluck(Post::title).await?)
    })
    .await?;
```

- The refresh runs inline in the request that won; nothing is spawned.
- If the rebuild fails, that caller gets the error and the others keep getting
  the old value until the stale window ends.
- A cold key (nothing cached at all) has nothing stale to serve, so concurrent
  first readers all compute. Warm it at boot or in a task if that matters.
- The key stores an envelope, not a bare `T`. Read it only through
  `get_or_refresh`; `get::<T>` on it is a deserialization error.
- The argument is a closure returning a future (`|| async { .. }`), unlike
  `get_or_insert`, which takes the future itself.

## What each driver guarantees

| | `InMem` | `Redis` | `Database` |
|---|---|---|---|
| `increment` | atomic under the store mutex | atomic: one Lua script (`INCRBY`, `PEXPIRE` on create) | atomic: one `INSERT .. ON CONFLICT DO UPDATE .. RETURNING` |
| `lock` | atomic, **this process only** | `SET key token NX PX ttl`: atomic on one node; not Redlock, a failover can lose it | one `INSERT .. ON CONFLICT DO UPDATE .. WHERE expired`; exclusive across all processes on that database |
| `release` / `extend` | compare under the mutex | Lua compare-and-`DEL` / compare-and-`PEXPIRE` | one `DELETE` / `UPDATE` matching the token |
| TTL clock | `ctx.clock` | the Redis server | `ctx.clock` |
| `Null` | every one of these returns `CacheError::Unsupported` | | |

- With more than one web or worker process, an `InMem` lock or counter is per
  process and excludes nobody else. Use `Database` or `Redis`.
- In tests, `ctx.clock.travel(..)` expires `InMem` and `Database` counters,
  locks and fresh windows. Redis keeps its own time and does not follow it.
- On `Redis`, `insert_with_expiry` (and so the lifetime of a `get_or_refresh`
  entry) is in whole seconds; lock and counter TTLs are in milliseconds.

## Rules

- **Count with `increment`, never `get` + `insert`.** The second form loses
  updates under load and passes every single-request test.
- **Cache in the model, not the handler.** The handler asks for a link; whether
  that came from cache is the model's business. A handler that builds cache keys
  is a fat controller.
- **Namespace your keys** — `link:{slug}`, not `{slug}`. One flat keyspace is
  shared by everything in the app.
- **Invalidate on write.** The state transition that changes a row removes the
  key. A read-through cache with no invalidation serves stale data for a TTL,
  which is a bug you will find in production and not in tests.
- **Never cache a whole model that carries secrets.** `User` holds the
  password digest; cache the id or a view struct instead.
- **A cache is not a database.** Anything you cannot recompute from the database
  does not belong in it — every entry can vanish at any time.
