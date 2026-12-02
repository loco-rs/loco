# Caching

`ctx.cache`. Never a `HashMap` in a `OnceLock`, never `moka` or `lru` directly —
Loco already wraps them.

---

## The trap: a `Null` cache stores nothing

`CacheConfig` defaults to **`Null`**, which applies to any app without a
`cache:` block. A `Null` cache returns `None` from every read, and every write
(`insert`, `insert_with_expiry`, `remove`, `clear`, `contains_key`) **returns an
error** saying `cache.kind is Null`. So read-through helpers such as
`get_or_insert_with_expiry` fail on every miss, and code that discards the
write (`let _ = ctx.cache.insert(..)`) silently caches nothing. The first failing
write per process also logs a `warn`.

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

`max_capacity` counts **entries**; the least recently used are evicted first.
If a cache "isn't working," check that this block exists before debugging your
keys. (Rails' test env uses a null store that computes through; Loco's `Null`
driver errors on writes, so keep a real cache in `test.yaml`.)

`cache_inmem` is already in loco-rs's **default features** — `InMem` needs no
change to `Cargo.toml`. Redis does:

```toml
loco-rs = { version = "1.1", features = ["cache_redis"] }
```

```yaml
cache:
  kind: Redis
  uri: <%= get_env(name="REDIS_URL", default="redis://127.0.0.1") %>
```

Or keep the cache in the app's own database, with no Redis and no feature to
enable (`with-db` is a default feature). This is the Solid Cache equivalent:

```yaml
cache:
  kind: Database          # Postgres or SQLite
  sweep_every: 100        # optional: delete expired rows every N writes (0 = never)
  sweep_batch: 1000       # optional: at most N rows per sweep
```

Entries live in a `loco_cache` table that Loco creates itself on first use — do
not write a migration for it. An expired entry reads as missing at once; the
rows are deleted later, in batches. A read is a query, so keep `InMem` for
values read on every request.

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

Values are serialized, so `T` needs `Serialize` + `DeserializeOwned`. An entity
`Model` satisfies both.

## The normal shape

Read-through on a hot lookup, with a TTL:

```rust
impl Model {
    /// # Errors
    /// Returns `ModelError::EntityNotFound` when no such slug exists.
    pub async fn find_by_slug(ctx: &AppContext, slug: &str) -> ModelResult<Self> {
        let key = format!("link:{slug}");
        let found = ctx
            .cache
            .get_or_insert_with_expiry(&key, Duration::from_secs(300), async {
                links::Entity::find()
                    .filter(links::Column::Slug.eq(slug))
                    .one(&ctx.db)
                    .await?
                    .ok_or(ModelError::EntityNotFound)
            })
            .await?;
        Ok(found)
    }
}
```

The closure passed to `get_or_insert*` is a **future**, and its `Output` must be
the same `Result` type the call returns. A mismatch here produces a long,
unhelpful trait-bound error — see `errors.md`.

## Rules

- **Cache in the model, not the handler.** The handler asks for a link; whether
  that came from cache is the model's business. A handler that builds cache keys
  is a fat controller.
- **Namespace your keys** — `link:{slug}`, not `{slug}`. One flat keyspace is
  shared by everything in the app.
- **Invalidate on write.** The state transition that changes a row removes the
  key. A read-through cache with no invalidation serves stale data for a TTL,
  which is a bug you will find in production and not in tests.
- **Never cache a whole entity that carries secrets.** `users::Model` holds the
  password hash and API key; cache the id or a view struct instead.
- **A cache is not a database.** Anything you cannot recompute from the database
  does not belong in it — every entry can vanish at any time.
