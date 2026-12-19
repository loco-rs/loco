# Verify 150 (base 00722616c, 2026-12-14): GREEN on the ORM after two fixes; mutants re-run pending

Tiers as run: V0 pass, V1 pass, V2 pass (clippy not --strict), V3 pass, V4 fail, V5 fail. No ORM code failure.

Rails conformance: 9,494 of 9,494 applicable pass (10,200 rows, 706 n/a). 8,905 tests ok on each of sqlite,
sqlite-rev and postgres. Guide 483 ok (136 ignored), macros 9 ok, guide coverage 346/346.

loco-orm's own tests: SQLite 2,747 passed, 0 failed. PostgreSQL 2,746 passed, 1 failed (below), fixed and
rechecked: 2,747.

Failures and their fixes:
1. V4 PG `xc_rename_column_index::postgres_rename_column_index`: `schema_migrations` missing. A race inside the
   grp_xc_xe binary: `xc_pg_dump_types` dropped the shared `schema_migrations` table while the rename test ran.
   It now deletes only its own version row (0dbcb706b). Rerun `cargo test -p loco-orm --test grp_xc_xe` on PG:
   84/84.
2. V0 fmt: `write.rs` boxed `update_flow` line from 00722616c. Reformatted (0dbcb706b). Reported only.
3. V5 mutants: invalid. bootstrap's `~/.cargo/config.toml` sets one shared `build.target-dir`, so cargo-mutants'
   parallel copies overwrote each other's builds (0 caught of 52 viable, about 2.5 h, stopped). mutants.sh now
   gives each copy its own target dir (D3801). KPI 5 still unmeasured; first valid run in verify 151.
4. V5 loco_rs suites: 108 failures per DB, every one `SocketNotFoundError("/var/run/docker.sock")` (Postgres and
   Redis testcontainers: bgworker::pg, session_store, cache, db). Environment only; down from 122 in verify 148.
5. V5 eval: `state/eval` has no tasks, so KPI 9 is unmeasured, as before.

Repeat runs: 2 and 3 identical; 1 differs only in a cargo "Checking" line printed into the trybuild ui output on the
first build. Test outcomes identical.
