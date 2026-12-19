# social concurrency gaps (steps 32, 33, 34, 35, 45)

- social.32/33/34/45: typed (`Like::upsert .. on_conflict(..).ignore()`, `Post::counters`, `Follow::new().create`,
  `db.begin()` on a pool of N connections, one tokio task per connection, `tokio::sync::Barrier`). No raw SQL.
  Each step opens its own pool (`max_connections` = task count; 1 for step 45) with the fixed clock.
  Tasks retry the whole transaction at most 3 times on deadlock / serialization_failure / lock_timeout.
- Ruby side: one thread per pool connection, a mutex/condvar barrier, and a Ruby-level `busy_handler` (SQLite's own
  busy wait holds the GVL and stalls the writing thread).
- `scripts/corpus_diff.py --unordered likes,notifications`: the surrogate ids of rows inserted by racing tasks follow
  scheduling, so the table dump of those tables is compared without its pk (rows sorted by content). Step outputs
  are compared exactly.
- social.35 **deferred(sqlite-deadlock)**: SPEC marks it not applicable on SQLite (one database-wide write lock, no
  deadlock detector); it needs PostgreSQL. No `ALL` entry; the typed shape would be step 34's with the follower/followee
  updates in naive order and a barrier between them, counting `Error::Deadlock` retries.
