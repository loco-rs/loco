# Handover XI

Branch `claude/orm-unit-xi`. Tip before this note: 96ce5a1b3 (base merged, nothing in progress).

## Done
D2806 (PG groups 1-3), D2807 (na audit R12/R01/R18/R05), D2808 (association R17). R17 counts: inverse 32/43, has_one_through 6/13, has_many_through 6/23. Guide §585 (`associations-loading.md`). SPEC lines D2807/D2808.
Library: `eager_load` strict marking, `strict_loading = false`, `CollectionMark`, `Graph::through_one`, `JoinHooks` + `#[model(key = none, join_hooks)]`, recursive-inverse compile error, PG `default_timezone :local` reads.

## Rows left (all `na(R17)`)
- inverse_associations: 519, 527, 559, 566, 578, 706 (identity/assert_same, accepted na); 629 (`association(:order).loaded?`); 848, 915 (in-memory has_many parent built through child). Also 81, 303, 441, 678, 688, 800, 971, 983, 993 are still na in the shard - re-check reasons.
- has_one_through_associations: 96, 105, 243, 248, 322, 383, 398, 432, 470.
- has_many_through_associations: 68, 144 (anonymous class), 221, 901, 924, 932 (spies), 956 (accepted na, ON operand order is not a Loco defect), 1088, 1095, 1220, 1462, 1517, 1532, 1541, 1551 (na: declaration order irrelevant), 1578, 1593, 1615, 1711, 1722.

## Rulings to apply (coordinator 04:57)
- Port 1532/1541 on `loco-orm/src/query/scoping.rs` (`scoping`/`unscoped`).
- Port stale_target rows (383, 398, 1220, 470, 1711) where the observation is "after the FK changes, the next read gives the new target": change the FK via a changeset, re-read the relation.
- Accepted as na: identity, internal-spy, anonymous-class.
- Statement-head Arel rows (`UPDATE "users"`, `INSERT INTO "users"`) stay na.

## Notes
- My model file: `src/ar/assoc/xi.rs` (registered in `crates/ar4/src/assoc_mods.rs`). XA owns the other association files.
- Build with `scripts/orm/cargo.sh`, `CARGO_BUILD_JOBS=2`, `ORM_DIALECT=sqlite|postgres ORM_PG_URL=postgres://orm:orm@localhost/orm_test`. Probes need `RUSTUP_TOOLCHAIN=1.98`. If all PG tests fail: `pg_ctlcluster 16 main restart`; stale `test_schema` in PG breaks migration tests.
- After the last base merge I only re-ran `cargo build -p loco-orm` and the lint gates, not the test binaries.
- Flip a manifest row by editing `status`, `tags`, `decision` in the shard TOML (my scratch helper is gone).
- Every port must fail under `ORACLE_PERTURB=1`; `cargo fmt --all` last.
