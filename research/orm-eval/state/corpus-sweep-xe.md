# Corpus differential sweep XE (D1836)

Base eb4004d06, toolchain bootstrap, AR gems via the research/orm-eval/activerecord Gemfile, `psycopg[binary]` installed for the PG tier.
Each app: `cargo build -q -p loco-orm-corpus --bin <app>`, then `corpus_diff.py <app>` (SQLite) and `--pg postgres://orm:orm@localhost/orm_test`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| analytics | 0/0 (49 steps) | 0/0 | none | none |
| auction | 0/0 (13) | 0/0 | none | none |
| auditlog | 0/0 (14) | harness error, then 0/0 (14) | the running PG server was stale: loading plpgsql.so failed ("undefined symbol heap_datum_update_type") in CREATE FUNCTION. Environment fault, not a Loco/AR divergence. | `pg_ctlcluster 16 main restart` |
| billing | 0/0 (31) | 0/0 | none | none |
| booking | 0/0 (45) | 0/0 | none | none |
| clinic | 0/0 (16) | 0/0 | none | none |
| cms | 0/0 (45) | 0/0 | none | none |
| commerce | 0/0 (43) | 0/0 (45) | the 2 extra PG steps are pg_only steps | none |
| conference | 0/0 (10) | 0/0 | none | none |
| fleet | 0/0 (12) | 0/0 | none | none |
| inventory | 0/0 (24) | 0/0 | none | none |
| jobs | 0/0 (44) | 0/0 | none | none |
| ledger | 0/0 (43) | 0/0 (51) | the 8 extra PG steps are pg_only steps | none |
| legacy | 0/0 (43) | 0/0 | none | none |
| library | 0/0 (21) | 0/0 | none | none |
| listings | 0/0 (14) | 0/0 | none | none |
| lms | 0/0 (14) | 0/0 | none | none |
| logistics | 0/0 (10) | 0/0 | none | none |
| medrecords | 0/0 (10) | 0/0 | none | none |
| messaging | 0/0 (43) | 0/0 | none | none |

Result: 20 apps, 0 differences on both dialects. No Loco divergence found, so no loco-orm change and no xe_*.rs regression test was needed. No RACY/mask entries added.
