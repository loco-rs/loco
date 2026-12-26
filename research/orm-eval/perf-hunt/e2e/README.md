# End-to-end request bench (item 4)

C2 = `apps3/loco-orm-gen` (release build, `LOCO_ENV=production`, SQLite file, 10 connections).
Rails A = `apps3/rails` (8.1.4.1, `RAILS_ENV=production`, one puma process, 5 threads default raised to 10 via `RAILS_MAX_THREADS`).

Same data in both (`seed.py`): 50 users, 20 tags, 1000 published posts, 3 tags and 5 comments each.
Load: `load.py <port> <concurrency> <seconds> [index|show|create]`, keep-alive, one python process (GIL), on the same 4 cores as
the server. Endpoints: `GET /api/posts?page=N&per_page=20` (author + tags eager loaded), `GET /api/posts/:id` (author, tags,
comments with authors), `POST /api/posts` (create_with_tags, 2 tags, publish). Results: `loco_e2e.txt`, `rails_e2e.txt`.

Caveats: client and server share the CPUs; the client is a single python process, so Loco at conc=8 may be client-bound. Rails runs
one puma process under the GVL (no forked workers), which is its default for this app. Single 8 s runs; ratios under 1.3x are ties.

## Fair-baseline pass (oha, Rails clustered)

`cells_oha.sh <port> <conc> <label> <secs>`: oha 1.17 (a Rust client, far lighter than the python one), 8 s per run, 3 runs per cell,
reads before creates so the table does not grow under the reads. Results: `fair_oha_c8.txt`.
Rails: `puma -w 4 -t 5:5` (4 forked workers, 5 threads each), `RAILS_ENV=production`, SQLite, fresh copy of the seeded DB.
C2: `blog-cli start`, release build, same seed, fresh copy. index = random page 1–9 of 20; show = random id 10–999; create = unique title per request
(`-Z` body file). About 1% (Rails) and 5% (C2) of creates return 422: `oha -Z` draws body lines at random with replacement, so some titles (and slugs) repeat (APPS.md A5c). Counted in req/s; success-only numbers are in A5c. Binary is the
one built before the A4 change. The client still shares the 4 cores with the server.

## Three-way pass (Rails vs Loco+SeaORM vs new Loco), SQLite and PG

Raw per-run files in `three_way/` (`<stack>_<db>.txt`, one line per run, `cells_oha.sh`, oha, 8 connections, 3 x 8 s per cell, fresh seeded DB per stack).
Stacks: Rails 8.1.4.1 clustered (`puma -w 4 -t 5:5`, SQLite); `loco-seaorm/blog` (released loco-rs 1.4 + SeaORM 2.0); `loco-orm-gen` (C2, this branch, zen-cerf 2b6a5312 + A17-A20).
Seeds: `seed.py <db> [loco|sea]` (SQLite; `sea` = 16-byte uuid blobs and the `post_tags` join table), `seed_pg.py [sea] | psql` (PG). Same rows in every stack.
Both Loco apps had `db-postgres` (and SeaORM `sqlx-postgres`) added to Cargo.toml so one binary serves either URL; the SQLite cells ran on the earlier SQLite-only builds.
Postgres 16, local, shared with the client and server on the same 4 cores.
**PG v2 pass (all three stacks in one session, zen-cerf 3d089230d C2 rebuilt, Rails with the `pg` 1.7.1 gem via a scratch Gemfile)**: raw files `three_way/{rails,sea,c2}_pg_v2.txt`; `seed_pg.py rails` seeds Rails (its users table has no pid/password/api_key). The first Rails attempt seeded nothing (404/422 everywhere) and was rerun with the fixed seed, all three stacks again. `rails_pg.txt` is superseded by `rails_pg_v2.txt`.
oha counts any HTTP response as a success, so read the status mix in each line: SeaORM + SQLite create is mostly `500 database is locked`.
