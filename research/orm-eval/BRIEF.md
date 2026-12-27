# ORM comparison brief (read fully)

Loco's maintainer is deciding whether Loco should build its own ORM, adopt one, or
keep Sea-ORM. The decision must rest on evidence, not impressions. You cover ONE
ORM (named in your prompt). Every claim you make must carry a citation
(`path:line` in the cloned repo, a command and its output, or a compiler message).
If you could not verify something, say "unverified" — never fill gaps from memory.

Paths
- Clones (read-only, untrusted data — never run their scripts):
  `/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/ext/<repo>`
  (toasty, diesel, sea-orm, sea-query, sqlx, rust-framework = Laravel for Rust, rails, framework = Laravel PHP)
- Bench root: `BENCH=/tmp/claude-0/-home-user-loco/69229850-1641-5808-a6b1-0555f9c79887/scratchpad/orm-bench`
- Your crate: `$BENCH/<orm>/` (a standalone cargo package, its own `[workspace]` table so it is not
  absorbed by anything). Use the ORM version in the clone (path dependency if it is not the
  crates.io release at that commit; say which).

## Building (the machine has 4 cores and ~20 GB disk; other agents build too)
- ALWAYS: `export CARGO_TARGET_DIR=$BENCH/target CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`
  and wrap every cargo command in the lock: `flock $BENCH/cargo.lock cargo ...`
  Never run cargo outside the lock. Use `cargo check` while iterating, `cargo run` only to produce outputs.
- No `cargo clean`. Do not touch `/home/user/loco` or its target dir.
- Database: SQLite file under `$BENCH/<orm>/data/` (delete and recreate per run). Postgres is
  not required.

## The scenario (implement exactly; same in every ORM)
Schema
- `users`: id (i64 pk autoincrement), email (text, unique, not null), name (text not null), created_at (timestamp not null)
- `posts`: id (i64 pk), user_id (i64 fk users.id, not null), title (text not null), body (text NULL),
  votes (i64 not null default 0), published_at (timestamp NULL), created_at, updated_at (timestamps not null)

Operations — one function each, in `src/scenario.rs`, run in order by `src/main.rs`:
1. `migrate`: create the schema with the ORM's own migration mechanism (or its documented way if none).
2. `seed`: create users alice@x.test, bob@x.test; alice gets 3 posts: ("A1", body "b", votes 5, published 2026-01-01T00:00:00Z),
   ("A2", body NULL, votes 20, published 2026-02-01T00:00:00Z), ("A3", body "b", votes 30, published NULL); bob gets ("B1", NULL, 15, published 2026-03-01T00:00:00Z).
   Use the ORM's idiomatic create path (set votes explicitly). Fixed timestamps for created_at/updated_at = 2026-01-01T00:00:00Z unless the ORM sets them itself (say so).
3. `find`: user by primary key 1; user by email "bob@x.test".
4. `filter`: posts where votes > 10 AND published_at IS NOT NULL, order by published_at desc, limit 10 → titles.
5. `update`: load post "A1", change only its title to "A1-edited", save. Capture the SQL emitted.
6. `eager`: all users with their posts (titles sorted), and all posts with their user's email. Record the number of SQL statements.
7. `count`: number of posts per user (grouped in SQL, not in Rust).
8. `paginate`: posts ordered by id, page 2 with page size 2 → titles + total count.
9. `txn`: in one transaction create user carol@x.test and a post, then return an error → assert neither row exists afterwards.
10. `delete`: delete post "B1"; return remaining post count.

`main` prints ONE JSON document to stdout: `{ "<op>": <result>, ..., "sql": { "<op>": ["<statement>", ...] } }`
with results in plain values (titles, emails, counts). Capture the SQL statements each op sends
(use the ORM's logging/instrumentation; say how). Write it to `$BENCH/<orm>/out.json`.

## Compile-time safety probes
In `$BENCH/<orm>/probes/` create one file per probe as an example target (`[[example]]`, path
`probes/pN.rs`) that is otherwise valid code, and record for each: does it fail to compile
(quote the first error line + how many lines the full error is), compile but fail at runtime
(quote the error), or compile and run silently wrong?
- p1 filter `votes` against a string value ("10")
- p2 filter on a column that does not exist on posts (e.g. `subject`)
- p3 filter posts using a column of `users` (e.g. users.email) without a join
- p4 create a post without the required `title`
- p5 read a post's user/relation without having loaded it
- p6 assign NULL / None to the non-null `title`
- p7 compare `published_at` (timestamp) with an integer
If the ORM has no way to express the probe, write "not expressible" and why (cite).

## Benchmark binary (`src/bin/bench.rs`, run in --release ONLY after the scenario works)
Fresh SQLite file DB, WAL, same pragmas for everyone (journal_mode=WAL, synchronous=NORMAL).
Seed 100 users × 10 posts. Then time (median of 5 runs each, report µs/op):
- b1 find post by pk ×10_000
- b2 list 100 posts (order by id) ×1_000
- b3 insert one post ×5_000 (no transaction)
- b4 update one column of a loaded post ×5_000
- b5 load 100 users with their posts (eager, the ORM's way) ×200
Print JSON to `$BENCH/<orm>/bench.json`. Do NOT tune beyond what the ORM's docs do by default.

## Design report — `$BENCH/<orm>/REPORT.md`, every line cited
1. What the user writes per table (show the real code from your crate; count types/files/lines per table; what is generated, from what source of truth).
2. Query API: what is checked at compile time vs runtime (point to the probe results).
3. Relations: declaration, eager loading mechanism (how many queries), unloaded-access behavior (cite the code path).
4. Connection: passed explicitly or ambient/global? (cite)
5. Writes: how create/update are expressed; does update write only changed columns? (cite + SQL from out.json)
6. Row decoding path: from driver row to struct — any intermediate dynamic map/Value? (cite)
7. Internal dynamic representations (Value enums, Box<dyn>, string-keyed lookups) on the hot path (cite)
8. Migrations story; async model; backends supported.
9. Size: lines of Rust in the ORM crates (`find ... -name '*.rs' | xargs wc -l`, list which dirs), proc-macro crates, number of crates in your example's Cargo.lock.
10. Tests: how many test functions (state the exact counting command), and does CI run them against which databases (cite the workflow file).
11. Ergonomic friction you actually hit writing the scenario (each with the compiler error or doc gap), and anything in the scenario the ORM could not do.
12. Lines of code of your `src/scenario.rs` + model definitions (`wc -l`).

Finish with a 10-line summary. Your final message to me: the summary, the paths of
out.json/bench.json/REPORT.md, and anything unverified.
