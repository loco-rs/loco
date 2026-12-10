# Corpus differential sweep XF (D1837)

Base eb4004d06. Command per app: `cargo build -q -p loco-orm-corpus --bin <app>`, then
`corpus_diff.py <app>` (SQLite) and `corpus_diff.py <app> --pg postgres://orm:orm@localhost/orm_test`.
ActiveRecord 8.1.4.1 side via `BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| museum | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsdesk | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsroom | 0/0 (17 steps) | 0/0 (17 steps) | none | none |
| observatory | 0/0 (13 steps) | 0/0 (13 steps) (see note) | none | none |
| payments | 0/0 (12 steps) | 0/0 (12 steps) | none | none |
| payroll | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| recruiting | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| rentals | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| saas | 0/0 (46 steps) | 0/0 (46 steps) | none | none |
| school | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| shapes | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| social | 0/0 (44 steps) | 0/0 (44 steps) | none | none |
| stockroom | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| telemetry | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| ticketing | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| vault | 0/0 (11 steps) | 0/0 (11 steps) | none | none |
| warehouse | 0/0 (20 steps) | 0/0 (20 steps) | none | none |

Note (observatory, pg): the first run aborted in `schema` with `CREATE EXTENSION hstore` failing
(`hstore.so: undefined symbol: DatumGetHeapTupleHeader`). This was a container fault (stale loaded
server vs. package files), not a Loco divergence: `apt-get install --reinstall postgresql-16` plus
`pg_ctlcluster 16 main restart` fixed it, and the rerun gave 13 steps, 0 differences.

Setup notes: bootstrap does not install `psycopg` (needed for `--pg`); `pip install "psycopg[binary]"`.
No masking, RACY or unordered entries were added; no Loco or Ruby code changed. Every diff was 0 on first run, so no
xf_*.rs regression tests were needed.
