# Corpus differential sweep XF (D1837)

Base eb4004d06. Command per app: `cargo build -q -p loco-orm-corpus --bin <app>`, then
`corpus_diff.py <app>` (SQLite) and `corpus_diff.py <app> --pg postgres://orm:orm@localhost/orm_test`.
ActiveRecord 8.1.4.1 side via `BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| museum | 0/0 | 0/0 | none | none |
| newsdesk | 0/0 | 0/0 | none | none |
| newsroom | 0/0 | 0/0 | none | none |
| observatory | 0/0 | 0/0 (see note) | none | none |
| payments | 0/0 | 0/0 | none | none |
| payroll | 0/0 | 0/0 | none | none |
| recruiting | 0/0 | 0/0 | none | none |
| rentals | 0/0 | 0/0 | none | none |
| saas | 0/0 | 0/0 | none | none |
| school | 0/0 | 0/0 | none | none |
| shapes | 0/0 | 0/0 | none | none |
| social | 0/0 | 0/0 | none | none |
| stockroom | 0/0 | 0/0 | none | none |
| telemetry | 0/0 | 0/0 | none | none |
| ticketing | 0/0 | 0/0 | none | none |
| vault | 0/0 | 0/0 | none | none |
| warehouse | 0/0 | 0/0 | none | none |

Note (observatory, pg): the first run aborted in `schema` with `CREATE EXTENSION hstore` failing
(`hstore.so: undefined symbol: DatumGetHeapTupleHeader`). This was a container fault (stale loaded
server vs. package files), not a Loco divergence: `apt-get install --reinstall postgresql-16` plus
`pg_ctlcluster 16 main restart` fixed it, and the rerun gave 13 steps, 0 differences.

Setup notes: bootstrap does not install `psycopg` (needed for `--pg`); `pip install "psycopg[binary]"`.
No masking, RACY or unordered entries were added; no Loco or Ruby code changed. Every diff was 0 on first run, so no
xf_*.rs regression tests were needed.
