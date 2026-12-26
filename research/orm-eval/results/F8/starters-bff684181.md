# F8: every starter, `loco new` then build and test (bff684181)

`loco new` from `loco-new` built at bff684181, `LOCO_DEV_MODE_PATH` set to that checkout (local loco-rs path),
`cargo +1.98 build --all-targets` then `cargo +1.98 test` in each generated app, one shared target dir, no edits to the generated apps.

| starter | flags | sqlite / none | postgres |
|---|---|---|---|
| saas (server-side) | `--bg async --assets serverside` | pass / pass | pass / pass |
| saas-client | `--bg async --assets clientside` | pass / pass | pass / pass |
| rest | `--bg async --assets none` | pass / pass | pass / pass |
| advanced | `--bg queue-sqlite` (postgres: `queue-postgres`) `--assets serverside` | pass / pass | pass / pass |
| lightweight | `--db none --bg async --assets none` | pass / pass | n/a (no db) |

Format: build / test. 9 of 9 generated apps built and passed their tests; no failures, so no error text.
Postgres: local server (cluster 16 main), a fresh database per app passed as `DATABASE_URL`.
Not covered: redis queue backend, `--embedded-assets`, `--os windows`, the scaffold/generate/clippy steps of `loco-new/e2e-orm.sh`.

## e2e-orm.sh, saas starter (bff684181)

`WORK=... STARTERS=saas DBS="sqlite postgres" ORM_PG_URL=postgres://.../ loco-new/e2e-orm.sh`, toolchain 1.98.
Per app: `loco new`, scaffold `posts` (with a `user:references` column), models `comments`, `tags`, a join-table migration, a `reports` controller (via loco-gen's `generate` example), `db migrate`, `cargo fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

| app | result |
|---|---|
| e2e_saas_sqlite | PASS |
| e2e_saas_postgres | PASS |

Other starters, redis, embedded-assets and windows were not run through this script.
