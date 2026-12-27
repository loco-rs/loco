# XQ handover (2026-12-11)

Branch `claude/orm-unit-xq`; tip = the commit carrying this file (base `claude/zen-cerf-rrf4oa` merged in just before).
Area: the `na(R09)` "Ruby object protocol" audit (continuing XM, `research/orm-eval/state/R09-AUDIT.md`) + deprecated associations.
Decisions D3601–D3616 (D3613 withdrawn: XL built the migrator lock id first). Running log at the end of `state/R09-AUDIT.md`.

## Done (all pushed, merged on base through fb768a7d/15e6cbc7)
- Built: Rails inspect (`attributes_for_inspect`, `pretty_print`, `Model::inspect_class`, `Partial::inspect`, `#[model(inspect)]`+`Inspect`,
  `Query::inspect`/`pretty_print`, `inspect::relation*`, sti_enum inspect), coded-column inspect (`SqlType::INSPECT`, `Codec::inspect`,
  `loco_orm::Yaml<T>`), `#[transient]` in inspect, `Unsaved: Eq+Hash`, `ByKey<M>`, `PartialRow::new_record`,
  `Unsaved::primary_key_values_present`, `Transaction::uuid` / `Executor::transaction_uuid` / `Executor::transaction_isolation`,
  `TableBuilder::table_name`, `crypto::Cipher: Debug`, `ReadAs`/`read_as` (expression read into a Partial row as an attribute).
- ~75 rows ported, ~20 compile-fail probes, ~230 rows ruled na(R09) with a D36xx decision naming the Ruby-only machinery.

## Left / in progress (nothing uncommitted)
1. `dup_test` `dup_validity_is_independent` — I ruled it na(R09) (D3612); the coordinator (05:23) says port it: validate the dup,
   check the original has no errors (and the reverse). Port it into `tests/persistence/xq_dup.rs` with a model that
   `#[validate(presence)]` on `title` over `topics`; flip the row to port with a new decision.
2. `associations_test` `inspect_does_not_reload_a_not_yet_loaded_target`, `pretty_print_does_not_reload_a_not_yet_loaded_target`
   (still na(R09) D255): need an unsaved owner's in-memory collection (`Developer.new(log:)` builds an AuditLog) and
   `CollectionProxy#inspect`; also `AuditLog` sets `attributes_for_inspect = [:id, :message]` (a `#[model(attributes_for_inspect=..)]`
   const would be the Rust form). Coordinator put in-memory collections with XA; confirm before taking.
3. Re-check against RULINGS.md "no check asserted by construction": these ports of mine lean on a type-level fact and may need a
   stronger observable: `xq_dup_readonly` (readonly_p of a Readonly clone), `xq_hstore_coder` L329 (`assert_instance_of` via
   `read.is_some()`), `xq_cipher_inspect` (Debug of a keyless unit struct), `xq_value_equality` (derived PartialEq of a test struct).

## Rulings waited on / handed off
- XE owns primary_keys + postgresql_rake (I had already ported 3 primary_keys rows, D3610; XE told). XE also: persistence,
  nested_attributes, type_map, adapter_specific_registry, yaml_serialization, message_pack, autosave (classified in R09-XE.md).
- XL: command_recorder `inverse_of_raise_exception_on_unknown_commands`, migrations, database_tasks.
- Finding for the owner of `render/ddl.rs` literals: on a session with `standard_conforming_strings = off`, the inline PG bytea
  literal `'\x..'` is read differently (Rails' escape_bytea asks the connection). Not needed by any row (D3610).

## Notes for a successor
- Dialect is `ORM_DIALECT=postgres` (+ `ORM_PG_URL=postgres://orm:orm@localhost/orm_test`); `ORM_PG_URL` alone runs SQLite.
  If PG is down: `pg_ctlcluster 16 main restart`.
- Probes: write `tests/ui/<id>.rs`, record with a throwaway `tests/xq_ui_tmp.rs` that `compile_fail`s just those files under
  `TRYBUILD=overwrite`, then delete it. First error must not be a name error (ui_probe_lint).
- `refute_predicate`/`assert_predicate` rows record a pass flag: use `check_held(key, &[kind], held)`, not `check`.
- Shared process-wide `attributes_for_inspect`: tests that read Topic's inspect hold `tests/misc/xq_inspect.rs::INSPECT`.
- Manifest edits: per-row (split on `[[test]]`), never regex across rows.
