# End-to-end request bench (item 4)

C2 = `apps3/loco-orm-gen` (release build, `LOCO_ENV=production`, SQLite file, 10 connections).
Rails A = `apps3/rails` (8.1.4.1, `RAILS_ENV=production`, one puma process, 5 threads default raised to 10 via `RAILS_MAX_THREADS`).

Same data in both (`seed.py`): 50 users, 20 tags, 1000 published posts, 3 tags and 5 comments each.
Load: `load.py <port> <concurrency> <seconds> [index|show|create]`, keep-alive, one python process (GIL), on the same 4 cores as
the server. Endpoints: `GET /api/posts?page=N&per_page=20` (author + tags eager loaded), `GET /api/posts/:id` (author, tags,
comments with authors), `POST /api/posts` (create_with_tags, 2 tags, publish). Results: `loco_e2e.txt`, `rails_e2e.txt`.

Caveats: client and server share the CPUs; the client is a single python process, so Loco at conc=8 may be client-bound. Rails runs
one puma process under the GVL (no forked workers), which is its default for this app. Single 8 s runs; ratios under 1.3x are ties.
