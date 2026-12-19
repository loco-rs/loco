# Handover XB

**Branch** `claude/orm-unit-xb`. Tip is the sha in the reply (everything below is pushed; nothing uncommitted, nothing running).
Merge base with `git fetch origin claude/zen-cerf-rrf4oa && git merge --no-edit FETCH_HEAD` before every push. Decisions used: D2100-D2151 (next free **D2152**); guide sections up to §590 are mine (recheck the highest before adding one; §587 was once double-booked with XC).

## Done this session (all pushed, reported)
R14 audit finished (D2133-D2138: pg_utils, config/URL rows, `DbConfig::from_url`, fixtures_test accessors, `copy_table`, temp-table reflection). Encryption finished (D2119-D2132, frozen_encryption D2139, encryptable_record R17 D2148). R17 share: type-guaranteed rows to compile-fail (D2140, D2142, D2149), inheritance rows on `sti_name/base_class_name/is_base_class/descends_from_base` (D2141), partial-insert/rekey/normalize/acceptance/strong-params ports (D2142-D2145), `Db::unprepared_statement` (D2146), transaction events on a held `Connection` (D2147), held-`Connection` health/verification (D2151).

## Assignment I had just been given and have NOT started
From the coordinator: the remaining na rows in persistence, misc, transactions, validations, callbacks whose reason is **R05 (STI), R10, R11, R15 (check each is really MySQL-only), R16 (deprecated Rails behaviour: build what is still observable), R18** (about 110 rows). Skip R09; skip R17 rows other units hold. List the files you take in the first report. Find them with: grep `status = "na(R05)"` etc. in `loco-orm-conformance/manifest/ar/**` for areas persistence, misc, transactions, validations, callbacks.
Also two follow-ups from the coordinator (not done):
1. **delete_all through a CTE must raise** Rails' error "delete_all doesn't support with" (Rails wins). `delete_matching` in `loco-orm/src/write.rs` (~line 4000) currently puts the CTE ahead of the DELETE and returns Ok; `distinct` already answers `Error::Unsupported`. Change it, then fix every port that deletes through a CTE (grep `with_cte` + `delete_all` in `loco-orm-conformance/tests/querying/relation__with.rs` and rq tests): point it at what its Rails test does, or make it check the raise. Then `relation/delete_all_test#test_delete_all_with_unpermitted_relation_raises_error` (currently na(R17), D2150) becomes a port (both halves: use `check_held`/`check_err`; `ActiveRecordError` has no mapping in the protected mappings.toml, ask the coordinator to map it or use `check_held` on `Error::Unsupported`).
2. **relations_test `test_to_sql_on_eager_join`** (na, D130): XC built Rails' references inference, recheck whether it can be ported now (`Query::to_sql` vs the statement sent for `eager_load(:last_comment).order("comments.id DESC")`).

## Recipes that worked
- Compile-fail row: probe `tests/ui/<manifest id>.rs`; a missing-name error needs `// probe-expects: E0599` as the last line; `.stderr` is recorded by `RUSTUP_TOOLCHAIN=1.98 TRYBUILD=overwrite scripts/orm/cargo.sh test -p loco-orm-conformance --test ui` (about 6-7 min, run it ONCE per batch in the background). Quick feedback first: put probes as `#[path = "ui/X.rs"] mod mN;` in a scratch `tests/zz_scratch.rs` and `cargo check --test zz_scratch` (delete it after).
- Flip a manifest row: edit `status` (drop a stale `decision =` line when it becomes port/compile-fail); a kept `na` needs `decision = "D…"` and a decision file + DECISIONS.md row + SPEC.md line.
- Recorded values that Rails captured by reference can be wrong (seen in normalized_attribute L74); use `check_held(key, &[kinds], bool)` for those and say why.
- PostgreSQL may be down after a restart: `pg_ctlcluster 16 main start`. Env: `ORM_DIALECT=postgres ORM_PG_URL=postgres://orm:orm@localhost/orm_test`.
- ORACLE helpers I added: `check_held`, `check_raised`. New conformance model files live under `loco-orm-conformance/tests/<area>/xb_*.rs` and local `#[model]` structs in the test file (use `loco_orm_conformance::ser_model!`).

## Waiting on
Nothing. Not mine, seen: `type_lookup` rows fail on PostgreSQL ("nothing recorded for key L102#0"; XL/XH trace), `on_failed_rollback_when_unmaterialized` (Rails stubs the transaction manager; kept na D2147), `query_logs` rows belong to XK.
