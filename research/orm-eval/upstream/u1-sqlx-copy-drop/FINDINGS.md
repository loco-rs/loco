# U1: sqlx-postgres 0.9.1, dropped PgCopyIn  (CONFIRMED real defect, narrower than suspected)

Repro: tests/copy.rs (`cargo +1.98 test --test copy -- --nocapture --test-threads=1`). One PgConnection, Postgres 16.
Each probe is `SELECT 1` via query_scalar().fetch_one(), 5 s timeout.

## Results, unpatched 0.9.1
A (drop after one complete chunk):
  q1 Err(COPY from stdin failed: PgCopyIn dropped without calling finish() or fail())   <- documented
  q2 Err(no rows returned by a query that expected to return at least one row)          <- DEFECT (desync)
  q3 Ok(1)
B (50 MB send cancelled by timeout(300us), then drop): identical to A (q1 Err, q2 Err no rows, q3 Ok).
  Note: the cancel-safe write buffer keeps the frame whole, so no partial-frame corruption was observed;
  the defect is the same as A, not a separate mid-frame one.
C (A inside conn.begin()):
  in tx q1 Err(COPY failed), q2/q3 Err(current transaction is aborted)  <- legitimate PG semantics
  after tx drop: q1 Err(transaction is aborted), q2 Err(Postgres protocol error: expected ParseComplete, got CommandComplete), q3 Err(no rows)  <- DEFECT (desync leaks into rollback path)
C2 (B inside tx): same as C.
D (pool, max 1, send cancelled, conn returned): q1..q3 all Ok(1). Also with test_before_acquire(false): Ok(1) x3.
  Pool release/ping path drains it. NOT a defect via the pool.

## Classification
A: documented one error, but then a SECOND wrong result (q2) -> real defect (protocol desync, 2 errors not 1).
B: same as A. C: real defect (rollback executes out of step). D: fine.
Not a permanent break: it self-heals after the stale responses are consumed, but a query returns a wrong error
(and a ROLLBACK can fail), so callers cannot trust results. No hang observed.

## Root cause
Drop for PgCopyIn (copy.rs:308) queues CopyFail but does not bump `pending_ready_for_query_count`
for the COPY's outstanding `Query`. wait_until_ready() (connection/mod.rs:94) thus drains nothing; the next
query is written behind CopyFail, the first recv() hits the ErrorResponse and returns, and the server's
ReadyForQuery for the COPY plus the new query's Parse/Bind/Sync replies are left misaligned.

## Patch (patched/sqlx-postgres, wired via [patch.crates-io] in Cargo.toml; fix.diff)
```diff
--- a/src/copy.rs
+++ b/src/copy.rs
@@ -314,6 +314,10 @@
                     "PgCopyIn dropped without calling finish() or fail()",
                 ))
                 .expect("BUG: PgCopyIn abort message should not be too large");
+            // The `Query` that started the COPY will still produce a `ReadyForQuery` after the
+            // server answers `CopyFail` with an `ErrorResponse`. Account for it so that
+            // `wait_until_ready()` drains the reply before the connection is used again.
+            conn.inner.pending_ready_for_query_count += 1;
         }
     }
 }
```
Patched results: A/B q1 Err(documented), q2 Ok(1), q3 Ok(1). C/C2: in tx as before (PG semantics), after tx drop
Ok(1) x3. D unchanged. (Caveat: the first use still returns the CopyFail error from wait_until_ready; that matches the docs.)

## Newer versions
crates.io latest sqlx / sqlx-postgres = 0.9.1 (the version tested). GitHub main copy.rs Drop impl (fetched raw) is
identical to 0.9.1, so not fixed upstream.

## Draft issue
Title: PgCopyIn dropped without finish()/abort() desyncs the connection (second query returns wrong error; ROLLBACK out of step)

Body:
sqlx-postgres 0.9.1 (also main), Postgres 16, runtime-tokio.

The docs for `copy_in_raw` say that not calling `finish`/`abort` makes the connection "return an error the next time
it is used". In practice more than one query is affected. `Drop for PgCopyIn` writes `CopyFail` into the write buffer but
does not increment `pending_ready_for_query_count` for the `Query` that began the COPY, so `wait_until_ready()` does not
drain the server's `ErrorResponse` + `ReadyForQuery`.

Repro (single PgConnection):
    { let mut ci = conn.copy_in_raw("COPY t (id,t) FROM STDIN").await?; ci.send(&b"1\tx\n"[..]).await?; } // dropped
    for _ in 0..3 { sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&mut conn).await }
Actual: Err(COPY from stdin failed...), Err(no rows returned by a query that expected to return at least one row), Ok(1).
Inside a transaction, dropping the transaction afterwards then yields "Postgres protocol error: expected ParseComplete,
got CommandComplete" on a later query. The same happens when a `send()` future is cancelled (e.g. tokio::time::timeout)
and the PgCopyIn is dropped. Pooled connections are not affected, since the pool's release path drains.

Expected: exactly one error (as documented), then normal operation.

Fix: in `Drop`, after writing `CopyFail`, do `conn.inner.pending_ready_for_query_count += 1;`. With that, the next use
flushes CopyFail and drains to ReadyForQuery; the repro then yields Err, Ok(1), Ok(1). Happy to open a PR.
