# Handover XA (R17 association rows + fixtures leftovers)

Branch `claude/orm-unit-xa`. Tip: see the reply (`HANDOVER XA <sha>`). Base merged at hand-over. Decisions: D2007 (Target design, updated), D2008 (STI kind on association build).

## Done (R17 rows 248 -> 176 left; 72 flipped incl. XI's)
- `Collection<R>` (loco-orm/src/write/assoc.rs) is the caller-owned target: `build`, `built`, `size`/`empty` (stored + built), `ids_with_built`, `contains_built`, `save_built`. 11 has_many rows ported on it. Harness helper `tests/associations/common.rs::new_record` (unsaved record with schema defaults).
- D2008: STI kind on build: 6 compile-fail probes (`tests/ui/associations__*__test_building_*_with_{an_invalid,an_unrelated}_type.rs`) + 9 ports (`tests/associations/associations__sti_build.rs`).
- `MethodKind::{Reload,Reset,Changed,PreviouslyChanged}`; `reload`/`reset` on HasOneOf/BelongsToOf, `association_changed_on` (macro-generated Changes), `association_previously_changed_on` (Saved) report the deprecated use.
- `replace` runs in a savepoint under a non-joinable transaction (`in_tx_nested!`, `TxRef::is_joinable`). `in_tx!` unchanged on purpose: a failed has_one create keeps the old target removed (Rails does the same).
- belongs_to build-then-save via `Graph::update(owner.change()).belongs_to(rel, new)`; habtm target update; has_many transactions_when_replacing_on_persisted.
- Verified: associations 520, associations_eager 583, associations_belongs 678 pass on SQLite; batches 3-5 ports and the transactions port also on PostgreSQL; all fail under ORACLE_PERTURB=1.

## Rows left (176 na(R17)), by file (manifest/ar/associations/*.toml, ar/associations_test.toml)
has_many 39, belongs_to 19, associations_test 17, has_one 16, habtm 15, eager_load_includes_full_sti_class 8, eager_test 8, inner_join 3, extension 2, required 2, join_model 1, nested_through 1. XI owns inverse_associations, has_one_through, has_many_through (do not touch).
Ideas that worked: build-then-save = `Graph`; in-memory target = `Collection`; STI kind = typed (compile-fail for invalid/unrelated); deprecated-association methods = `*_on` reporting variants.
Next candidates: has_many D115 (taking_with_a_number, find_first_after_reload/reset, in_memory_replacement*, ids_reader_memoization, build_followed_by_save, deleting_before_save needs an unsaved owner: use `Graph::create`), belongs_to D115 (reloading/resetting the belonging object, build_with_conditions/with_block, polymorphic_association_class), habtm D128 (build/new before save via `Collection::build` on a HabtmOf collection; needs `HabtmOf::collection()` + built target), eager_load_includes_full_sti_class (D126 class_names), D205 singles.

## Fixtures leftovers (parked, XO took them): table_name_prefix/suffix, serialized TrafficLight, fixture-set table rows, logger_level, clean_fixtures/subdir/db-env rows, 3 pool rows. Rows ported earlier: hash_config 16, fixtures 8 + 4 (resets sequences x3 on PG, create_fixtures).

## Waiting on
Nothing. PostgreSQL not yet run for the D2008 probes (compile-only) and ports of batches 1-2 (has_many build, dirty target): run them before the next push.

## Must know
- Cargo builds take 5-10 min; one cargo at a time; wait with one background command, not repeated monitors.
- A monitor that greps a file for a marker sees stale markers from earlier runs: delete the file first or use a unique marker.
- The oracle lint bans `assert_eq!` and literal expected values in conformance tests; the layers lint bans `Result` in `write/dirty.rs` (use `std::result::Result<_, crate::error::Error>`).
- `check` keys are `L<line>` of the Rails assertion; a refute_* records the negation (value true when the predicate is false).
