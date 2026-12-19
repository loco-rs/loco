# G1 — Typing and Ruby-idiom review of loco-orm

Scope: loco-orm/src/**, loco-orm-macros/src/lib.rs, loco-orm/tests/**, loco-orm/docs/guide/*.md. Intent was checked against SPEC.md where it is cited.

## Summary

- 6 must-fix, 15 notes.
- Clean on every hard exclusion:
  - no `dyn Any` or downcasts. The only trait object is the `Arc<dyn Clock>` used for time.
  - no ambient connection, globals or task-locals.
  - no implicit lazy loading and no dynamic finders.
  - no string column names in the query API; columns are typed marker types.
  - no `save`/`save!` pairs.
  - no sea_query or sqlx types in the public API. sea_query appears only in `render/`, sqlx only in `driver/`, and `Row` is opaque.
  - no `unwrap`, `expect` or `panic!` in src that user input can reach. Only `unwrap_or` and `unwrap_or_default` are used.

## Must-fix

### G1-M1 — must-fix — loco-orm/src/query.rs:323-333
**Problem:** `last()` reverses `desc` on every ordering term but leaves an explicit `nulls` setting unchanged (the `nulls` field is at ast.rs:147).

**Failure:** A user writes `Post::query().order_by(Post::published_at.asc().nulls_last()).last(&db)`. This renders `ORDER BY published_at DESC NULLS LAST LIMIT 1`, which returns the latest non-null row. The true last row of the asc/nulls-last order is a NULL row. The result is silently wrong.

**Fix:** When reversing a term, also flip `nulls` (First becomes Last, and Last becomes First).

### G1-M2 — must-fix — loco-orm/src/query.rs:331
**Problem:** `last()` replaces any user `limit` with `Some(1)` and keeps the `offset`.

**Failure:**
- `Post::query().order_by(Post::id.asc()).limit(10).last(&db)` is expected to return the 10th row of the window. It returns the last row of the whole table.
- `.offset(5).last(&db)` returns the 6th row from the end, not the last row of the window.

Both results are silently wrong. `first()` has the same issue: `.limit(0).first()` returns a row even though `limit(0)` matches nothing.

**Fix:** If `limit` or `offset` is set, either return `Error::Unsupported`, or evaluate `last()` over a derived table built from the windowed query. `first()` should keep `min(limit, 1)`.

### G1-M3 — must-fix — loco-orm/src/query.rs:349-352 (count_rows at :53-70)
**Problem:** `count()` is documented as "The number of matching rows", but `count_rows` clears `limit` and `offset`.

**Failure:** `Post::query().limit(5).count(&db)` returns the total number of matching rows, for example 1200, rather than 5. Code such as `if q.clone().limit(n).count(&db)? == n { … }` is silently wrong.

**Fix:** Count over a derived table when `limit` or `offset` is set: `SELECT COUNT(*) FROM (… LIMIT/OFFSET) t`. Grouped and distinct queries already need this (TODO at :57). Otherwise return `Unsupported` in that case, as distinct and grouped queries already do.

### G1-M4 — must-fix — loco-orm/src/raw.rs:43,53 + loco-orm/src/exec.rs:377-390
**Problem:** `raw::sql(..).execute` and `raw::execute` accept any `E: Executor`, with no `Primary` bound. `Replica::__execute` sends the statement to the primary pool (TODO at exec.rs:254).

**Failure:** `raw::execute("DELETE FROM sessions", &db.replica()).await` compiles and deletes rows on the primary. SPEC §7.6 (line 1346) says this must fail with `Error::ReadOnly`. The read/write split that the type system is meant to enforce is silently bypassed.

**Fix:** Bound raw `execute` on `E: Primary`. Also, or instead, make `Replica::__execute` return `Err(Error::ReadOnly)` until a real replica pool exists.

### G1-M5 — must-fix — loco-orm/src/exec.rs:624-628
**Problem:** `Savepoint::after_commit` pushes callbacks onto the outer transaction's list. A savepoint rollback, whether explicit, `set_rollback_only`, or drop, does not remove them (TODO at :625).

**Failure:**

```rust
let sp = tx.begin_savepoint().await?;
order.insert(&sp).await?;
sp.after_commit(|| send_receipt());
sp.rollback().await?;
tx.commit().await?;
```

The receipt email is still sent for an order that was rolled back, which is a silent wrong side effect.

**Fix:** Give each savepoint its own callback list. Append it to the parent's list on `RELEASE` and discard it on `ROLLBACK TO`.

### G1-M6 — must-fix — loco-orm-macros/src/lib.rs:450
**Problem:** A field is treated as a managed timestamp only by its name (`created_at` or `updated_at`, not `Option`), whatever its type. SPEC line 160 requires the type to be `Timestamp`. `insert` and `update` in write.rs then bind `Bind::Timestamp(db.now())` into that column.

**Failure:**
- `#[model] struct Post { created_at: NaiveDateTime, .. }`: on Postgres a `timestamptz` value is written into a `timestamp` column and shifted by the session TimeZone. On SQLite the text happens to match.
- `created_at: i64` (epoch seconds) compiles, and then writes a timestamp string or timestamptz into an integer column. Depending on the dialect, this is a runtime DB error or silently corrupt data.

**Fix:** In `parse_field`, set `managed` only when the type path ends in `Timestamp`. Otherwise emit a compile error, or leave the column unmanaged with a hint to use `#[column(unmanaged)]`.

## Notes

### G1-N1 — note — loco-orm/src/expr.rs:193-199
**Problem:** `Option<Cond>` with `None` becomes `Const(true)`.

**Failure:** `Post::query().filter(maybe_author_cond).delete_all(&db)` with `None` deletes every row. SPEC line 488 intends this ("adds nothing").

**Fix:** Document the delete/update hazard in the guide, or require a non-empty filter for `delete_all` and `update_all` unless the user calls `.all_rows()`.

### G1-N2 — note — expr.rs:333,344, expr.rs:815-838, macros column arithmetic
**Problem:** The nullability of an arithmetic result comes from the left operand only.

**Failure:** `Post::views + Post::bonus` with a nullable `bonus` is typed `NotNull`. Selecting it into `i64` returns a runtime `Error::Decode` when the result is NULL. Division by zero on SQLite has the same effect. The error is loud, but the type is wrong.

**Fix:** Make the output nullability `L::Null Or R::Null`.

### G1-N3 — note — loco-orm-macros NOT NULL changeset setter
**Problem:** The setter accepts any `Present + Operand`, including nullable columns, nullable expressions, and columns of other tables.

**Failure:** `post.changes().title(Post::subtitle)` compiles. It fails at runtime with a NOT NULL violation or an unknown-column error.

**Fix:** Bound the setter on `Null = NotNull` and on the same table.

### G1-N4 — note — loco-orm/src/write.rs (OneRow `Changes::update`)
**Problem:** Sets equal to the in-memory record are dropped. If no sets remain, no SQL is sent and `Ok(record)` is returned.

**Failure:** A user resets a stale record to a value it held earlier. Nothing is written. If the row has been deleted, the call still returns `Ok`.

**Fix:** Document this, or provide `force()`.

### G1-N5 — note — loco-orm/src/exec.rs:536
**Problem:** `Transaction::commit()` ignores `set_rollback_only`; only `finish` checks it (:570).

**Failure:** `tx.set_rollback_only(); tx.commit().await?` commits.

**Fix:** Check the flag in `commit` and either roll back or return an error.

### G1-N6 — note — loco-orm-macros has_many/has_one
**Problem:** `TARGET_COLUMN` is the Rust field name, not the `#[column(name=..)]` rename (there is a TODO).

**Failure:** A renamed foreign key produces SQL against a column that does not exist, which is a runtime error.

**Fix:** Resolve the target's `ColumnInfo` name.

### G1-N7 — note — loco-orm/src/load.rs:356-357
**Problem:** The `exists`/`any`/`none` subquery has no alias. For a self-referential relation the EXISTS is uncorrelated and gives a silently wrong answer. Whether such a relation can be declared today has not been verified, so this is a note.

**Fix:** Add an alias.

### G1-N8 — note — load.rs (`One` cardinality)
**Problem:** A missing belongs_to target fails the whole query with `NotFound`. This includes a target excluded by a `Loaded::filter`, and a dangling morph target.

**Failure:** `Comment::query().with(comment::post.filter(Post::published.eq(true))).all(&db)` errors as soon as one comment's post is unpublished.

**Fix:** Reject filters on `One` loads at compile time, or make the result an `Option`.

### G1-N9 — note — query.rs (`select`, `group_by`)
**Problem:** `with()` loads are silently dropped when the query is projected or grouped.

**Failure:** `Post::query().with(post::author).select(..)` loads no authors and gives no error.

**Fix:** Make `select` and `group_by` unavailable when `L != ()`.

### G1-N10 — note — types.rs
**Problem:** `serde_json::Value` implements `SqlType` and `Bind::Json(Value)` exists. This leaves an untyped escape next to `Json<T>`.

**Fix:** Prefer `Json<T>` only, or document `Value` as an explicit opt-out.

### G1-N11 — note — error.rs, `Error::decode`
**Problem:** Errors are stringly. They use `Configuration(String)`, `ValidationErrors` as `(String,String)`, and `Decode { model: "", column: "#i" }` for projections and db_enum. A `Json<T>` serialize failure becomes `Bind::Unencodable`, which surfaces as `Configuration`.

**Fix:** Use typed variants, for example `Encode { column }`, and carry the column name in projection decode errors.

### G1-N12 — note — query.rs (`paginate`)
**Problem:** A huge page number overflows the offset and returns `ValueOutOfRange` instead of an empty page.

**Fix:** Use a checked multiply and return an empty `Page`.

### G1-N13 — note — write.rs (`update_all`, `delete_all`)
**Problem:** Joined, grouped, limited, or offset queries return `Unsupported` at runtime.

**Fix:** Restrict these methods to the plain `Query` typestate.

### G1-N14 — note — macros db_enum
**Problem:** `snake_case` turns `HTTPError` into `"h_t_t_p_error"`.

**Fix:** Treat a run of capitals as an acronym, or require `#[db(rename)]`.

### G1-N15 — note — driver/sqlite.rs
**Problem:** Timestamps are stored as TEXT `%Y-%m-%d %H:%M:%S%.6f`. A DB default such as `CURRENT_TIMESTAMP` has no fraction, so lexical comparisons against bound values are off by sub-second. `get_f32` narrows f64 with `as`.

**Fix:** Document this, or normalise in the DDL guidance.
