# OPEN-RANKED (D446): what is still open in GAPS-PP, ranked by rows flipped per size

Written by unit IN. Docs-only. Regenerable from the tests: `known_gap(..)` / `gap(..)` carriers under `loco-orm-conformance/tests/`.

## What "open" means here

The manifest is the truth, not the ratchet. Counts from `manifest/ar/**/*.toml` at this commit:

| scope | status | rows |
|---|---|---|
| in | port | 4892 |
| in | na | 2096 |
| in | compile-fail | 301 |
| in | deferred | 7 |
| out | untriaged | 2195 (adapters, encryption, connection pool, fixtures, rake: all `scope = "out"` files) |

So the in-scope manifest has 7 `deferred` rows. The ratchet baseline still lists 2995 `deferred(..)` ids, but 2909 of them are already `port` or `na` in the manifest (stale, the coordinator refreshes after verify 104).

The rows that are really still open are the **gap carriers**: a ported test that calls `known_gap(dialect, "slug")` / `gap("slug")` and skips the checks Rails makes. There are 152 such tests under 106 slugs. One test = one manifest row. `rows` below is the count of those tests per slug; dialect is `both` unless noted (`sq` = sqlite only, `po` = postgres only).

Of the ~790 GAPS-PP rows, only the rows whose slug is a carrier below are open. The rest are history (ported, n/a, CLOSED) and are safe to delete in a later sweep; I did not mass-delete them here.

## Reading the columns

- **buildable**: buildable without an oracle re-record and without an owner-excluded feature (raw SQL, STI, async, ambient pools).
- **size**: S = under about 100 lines, M = a few hundred lines in one or two modules, L = a planner or a rebuild of loading.
- **score** = rows / weight, with S=1, M=3, L=8.
- **lane**: AG writes, AH reads, QR query, SR serialization/migrations, BE base/callbacks.
- The lane is my reading of the module touched. `preload-*` rows are D422 (QR) and I did not size them for anyone else.


## 1. Buildable, ranked by rows flipped per size

| # | slug | rows | dialects | where | size | score | lane | what |
|---|---|---|---|---|---|---|---|---|
| 1 | `habtm-join-alias-name` | 2 | both | loco-orm/src/query.rs (join alias naming) | S | 2.00 | AH | Rails alias name for a habtm join table |
| 2 | `morph-nested-preload` | 5 | both | loco-orm/src/load.rs (+macros morph) | M | 1.67 | QR | nested include under an enum morph target; preload-owner QR |
| 3 | `association-scope` | 4 | both | loco-orm-macros (relation `filter =`), loco-orm/src/load.rs | M | 1.33 | AH | typed condition on a relation; also unlocks merge-through-proc-scope |
| 4 | `morph-string-key` | 3 | both | loco-orm-macros morph, loco-orm/src/write/assoc.rs | M | 1.00 | AG | string-keyed id column on `#[morph_to]`; shares code with morph-primary-key, morph-target-primary-key |
| 5 | `collection-for-new-record-owner-cpk` | 1 | both | loco-orm/src/load.rs | S | 1.00 | AH | render a false predicate for a draft owner, needs `(1=0)` equivalence check |
| 6 | `counter-cache-reflection` | 1 | both | loco-orm-macros Model | S | 1.00 | BE | `Model::counter_cache_columns()` |
| 7 | `draft-no-readers` | 1 | both | loco-orm-macros create shape | S | 1.00 | AG | `NewX::attribute(col)` |
| 8 | `has-many-delete-many` | 1 | both | loco-orm/src/write/assoc.rs | S | 1.00 | AG | `delete_many(&[child])` |
| 9 | `ids-writer-string-keys` | 1 | both | loco-orm/src/write/nested.rs, macros params | S | 1.00 | SR | composite key list coercion (D400 tried) |
| 10 | `instantiation-empty-set` | 1 | both | loco-orm/src/db.rs (Hooks::instantiated) | S | 1.00 | BE | skip the call when record_count == 0 |
| 11 | `inverse-of-reflection-namespace` | 1 | both | loco-orm-macros RelationInfo | S | 1.00 | AH | RelationInfo.model as the module path |
| 12 | `merge-readonly` | 1 | both | loco-orm/src/query.rs | S | 1.00 | QR | `Query::readonly(bool)` |
| 13 | `relation-primary-key-through` | 1 | both | loco-orm/src/load.rs | S | 1.00 | AH | `ids_by(column)` |
| 14 | `association-callbacks-build` | 2 | both | loco-orm/src/write/graph (callbacks) | M | 0.67 | BE | before_add/after_add at attach time on a Graph |
| 15 | `association-scope-includes` | 2 | both | loco-orm/src/model.rs + macros | M | 0.67 | AH | model-level default load list; same API as default-scope-includes, preload-default-scope-merge |
| 16 | `create-with-nested-attributes` | 2 | both/po/sq | loco-orm/src/write/nested.rs, query.rs | M | 0.67 | AG | `Query::create_with_graph`; also covers create-with-nested |
| 17 | `merge-through-scope` | 2 | both | loco-orm/src/load.rs (`related` scope) | M | 0.67 | QR | related of a through chain should carry the chain tables |
| 18 | `select-with-loads` | 2 | both | loco-orm/src/query.rs | M | 0.67 | QR | `Select` keeps the loads |
| 19 | `sqlite-rebuild-statement-count` | 2 | sq | loco-orm/src/migrate (SQLite rebuild) | M | 0.67 | SR | one rebuild for a bulk block on SQLite; 2 rows both sqlite-only |
| 20 | `preload-grouped-levels` | 3 | both | loco-orm/src/load.rs (Plan) | L | 0.38 | QR | D422 owned by QR; do not touch |
| 21 | `after-initialize-association-attrs` | 1 | both | loco-orm/src/write/assoc.rs | M | 0.33 | BE | assoc build runs after_initialize with the owner key set |
| 22 | `association-callbacks` | 1 | both | loco-orm-macros | M | 0.33 | BE | `#[has_many(.., before_add = f)]` |
| 23 | `association-scope-owner-preload` | 1 | both | loco-orm/src/load.rs | M | 0.33 | QR | owner-taking scope in the preloader |
| 24 | `becomes-dirty` | 1 | both | loco-orm/src/write | M | 0.33 | BE | changeset carrying the discriminator change |
| 25 | `built-record-value` | 1 | both | loco-orm/src/write/assoc.rs (`Built`) | M | 0.33 | AG | a Built reading as a record with column defaults |
| 26 | `create-with` | 1 | both | loco-orm/src/query.rs | M | 0.33 | AG | `first_or_build` answering a Built |
| 27 | `create-with-nested` | 1 | both | loco-orm/src/query.rs | M | 0.33 | AG | same API as create-with-nested-attributes |
| 28 | `default-scope-includes` | 1 | both | loco-orm/src/model.rs + macros | M | 0.33 | AH | model default load list |
| 29 | `eager-load-alias-column` | 1 | both | loco-orm/src/query.rs | M | 0.33 | QR | alias-addressable nested columns (§136) |
| 30 | `eager-load-join` | 1 | po/sq | loco-orm/src/load.rs | M | 0.33 | QR | `.eager_load(R)` JOIN + dedupe; unlocks eager-load-self-join, relation-load-async |
| 31 | `eager-load-self-join` | 1 | both | loco-orm/src/load.rs | M | 0.33 | QR | aliased self-join for eager_load; depends on eager-load-join |
| 32 | `group-by-association` | 1 | both | loco-orm/src/query.rs | M | 0.33 | QR | `group_by(Rel)` returning (Target, agg) |
| 33 | `integer-enum` | 1 | both | loco-orm-macros enum | M | 0.33 | BE | integer-backed `#[enum]` |
| 34 | `inverse-of` | 1 | both | loco-orm/src/load.rs | M | 0.33 | QR | inverse seeding on grouped preloads (D422) |
| 35 | `inverse-of-through` | 1 | both | loco-orm-macros inverse_of | M | 0.33 | AH | declarative inverse_of on a through relation |
| 36 | `merge-foreign-preload` | 1 | po/sq | loco-orm/src/query.rs merge | M | 0.33 | QR | merge keeps the other query's loads |
| 37 | `merge-select` | 1 | po/sq | loco-orm/src/query.rs | M | 0.33 | QR | mergeable projection |
| 38 | `merge-through-proc-scope` | 1 | both | loco-orm-macros `scope = f` | M | 0.33 | QR | depends on association-scope |
| 39 | `morph-primary-key` | 1 | both | loco-orm-macros morph | M | 0.33 | AG | `#[morph_to(Author, primary_key = name)]` |
| 40 | `morph-second-relation` | 1 | both | loco-orm-macros morph | M | 0.33 | AG | scoped second relation over a morph |
| 41 | `morph-shared-constraint` | 1 | both | loco-orm-macros morph | M | 0.33 | AG | scoped relation over a morph |
| 42 | `morph-target-primary-key` | 1 | both | loco-orm-macros morph | M | 0.33 | AH | same API as morph-primary-key |
| 43 | `polymorphic` | 1 | both | loco-orm/src/write (morph change) | M | 0.33 | BE | association_changed over a morph field |
| 44 | `polymorphic-alias` | 1 | both | loco-orm-macros | M | 0.33 | AG | `#[morph_alias]` |
| 45 | `polymorphic-record-attachment` | 1 | both | loco-orm/src/write (Graph over morph_to) | M | 0.33 | AG | `Graph::belongs_to` over `morph_to`; fixtures not built |
| 46 | `preload-default-scope-merge` | 1 | po/sq | loco-orm/src/query.rs merge | M | 0.33 | QR | default scope adding `.with` and surviving merge |
| 47 | `relation-primary-key` | 1 | both | loco-orm-macros + load.rs | M | 0.33 | AH | `primary_key = col` on a relation |
| 48 | `relation-table-alias` | 1 | po/sq | loco-orm/src/query.rs | M | 0.33 | QR | `Query::from_alias` |
| 49 | `scope-select` | 1 | po/sq | loco-orm/src/model.rs default scope | M | 0.33 | QR | typed select in a default scope |
| 50 | `sqlite-real-decimal-readback` | 1 | sq | loco-orm/src/write (sqlite create) | M | 0.33 | SR | created record keeps assigned decimal |
| 51 | `through-table-condition` | 1 | both | loco-orm/src/load.rs | M | 0.33 | AH | scope on the through link may read the next table |
| 52 | `touch-relation` | 1 | both | loco-orm/src/write | M | 0.33 | AG | deferred touch / no_touching |
| 53 | `custom-attribute-type` | 2 | both | loco-orm (column type hook) | L | 0.25 | BE | needs a Rails user type; SR ported the codec form (D394) |
| 54 | `preload-grouped-statements` | 2 | both | loco-orm/src/load.rs | L | 0.25 | QR | D422 owned by QR |
| 55 | `preload-loaded-rows` | 2 | both | loco-orm/src/load.rs | L | 0.25 | QR | D422 owned by QR |
| 56 | `association-scope-limit` | 1 | both | loco-orm/src/load.rs | L | 0.12 | AH | per-owner limit needs a window function |
| 57 | `instrumentation` | 1 | both | loco-orm/src/load.rs | L | 0.12 | QR | D422 owned by QR (grouping preloader) |
| 58 | `through-annotation-sql` | 1 | po/sq | loco-orm/src/load.rs | L | 0.12 | QR | hop-by-hop through preload (rebuilds through loading) |

Total buildable: 58 slugs, 79 rows.

### Groups that share one API (build together, flips more than the slug rows alone)

- **Morph keys and scopes** (M): `morph-string-key` (3), `morph-primary-key`, `morph-target-primary-key`, `morph-second-relation`, `morph-shared-constraint`, `polymorphic-alias`, `polymorphic-record-attachment`: 9 rows in `loco-orm-macros` morph plus `write/assoc.rs`.
- **Model default load list** (M): built in D451. `association-scope-includes` (2) and `preload-default-scope-merge` (1) are ported; `default-scope-includes` stays a gap (the `Club.eager_load(:category)` default widens the scope type).
- **Relation filter** (M): `association-scope` (4) plus `merge-through-proc-scope`: 5 rows.
- **`eager_load`** (M): `eager-load-join`, `eager-load-self-join`, `eager-load-alias-column`: 3 rows.
- **`create_with` over a Graph** (M): `create-with-nested-attributes` (2), `create-with-nested`, `create-with`: 4 rows.
- **D422 preload planner** (L, QR owns): `preload-grouped-levels` (3), `preload-grouped-statements` (2), `preload-loaded-rows` (2), `instrumentation`, `inverse-of`: 9 rows.


## 2. Needs a decision before anyone builds it

| slug | rows | where | size | lane | why |
|---|---|---|---|---|---|
| `extension-override` | 2 | - | - | AH | extension cannot override inherent method; SPEC lists extensions as a closed gap |
| `deprecated-build` | 2 | loco-orm/src/write/assoc.rs | M | AG | `build` has no handle to report to |
| `association-extension-methods` | 1 | - | - | AH | extension blocks; SPEC closed gap |
| `sqlite-bigint-declared-type` | 1 | loco-orm/src/migrate | S | SR | SPEC choice: declare SQLite integer keys as `integer`; changes every sqlite DDL trace |
| `keyless-insert-returning` | 1 | loco-orm/src/write | S | AG | needs a closed SQL equivalence (protected sql-equivalences) or skip RETURNING |
| `nested-error-objects` | 1 | loco-orm/src/error.rs | L | AG | needs dyn Any (D249 gapped with reason) |
| `relation-extending` | 1 | - | - | AH | SPEC closed gap |
| `deprecated-new-record-relation` | 1 | - | - | AG | unsaved owner relation |
| `nested-destroy-validation` | 1 | loco-orm/src/validate.rs | M | AG | rule that sees the graph's resulting children |
| `association-extensions` | 1 | - | - | AH | extension traits per association |

## 3. Typed-only divergence: propose `na(R17)` (a record is a row, an association is a query)

| slug | rows | lane | why |
|---|---|---|---|
| `association-target-memory` | 15 | AG | record is a row, association a query; no in-memory target. Propose na(R17) for the 15 rows |
| `association-writers-memory` | 2 | AG | no loaded target; propose na(R17) |
| `habtm` | 2 | AG | re-declaring a relation is a compile error; unsaved owner has no key; propose na(R17) |
| `autosave` | 2 | AG | no in-memory target on an unsaved owner; propose na(R17) |
| `attribute-writer-override` | 1 | BE | no attribute writers to override; propose na(R17) |
| `hook-writes` | 1 | BE | records are values; no callback can mutate the caller's record |
| `callback-chain-mutation` | 1 | BE | callback chain fixed at build; propose na(R17) |
| `default-scope-lambda-sql` | 1 | AH | typed conditions bind; no honest equivalence; propose na(R17) |
| `scope-after-initialize` | 1 | BE | no hook scope; propose na(R17) |
| `collection-proxy` | 1 | AH | no stateful proxy; propose na(R17) |
| `merge-through-proxy` | 1 | QR | relation off a through proxy is not a query; propose na(R17) |
| `relation-to-sql-value` | 1 | AH | no relation rendered as a value; propose na(R17) |
| `circular-graph-save` | 1 | AG | a graph is a tree; propose na(R17) |
| `default-scope-closure-state` | 1 | AH | closure with per-test state has no typed form; propose na(R17) |
| `callback-chain` | 1 | BE | owner commit chain not reordered; propose na(R17) |
| `destroy-returns-false` | 1 | BE | errors are Err; propose na(R17) |
| `association-write-statement-count` | 1 | AG | no loaded-target cache; propose na(R17) |
| `through-record-unsaved` | 1 | AG | Rails-only unsaved through record; propose na(R17) |
| `shared-new-target` | 1 | AG | a graph holds one shape per attachment; propose na(R17) |
| `touch-statement-count` | 1 | AG | statement-count over an in-memory create; propose na(R17) |
| `owner-save-destroyed-child` | 1 | AG | Graph holds no loaded children; propose na(R17) |

38 rows.

### 3.1 The 38 rows by manifest id

| slug | manifest id
|---|---|
| `association-target-memory` | `associations__has_many_through_associations__test_build_then_save_with_has_many_inverse` |
| `association-target-memory` | `associations__has_many_through_associations__test_build_then_save_with_has_one_inverse` |
| `association-target-memory` | `associations__has_many_through_associations__test_create_should_not_raise_exception_when_join_record_has_errors` |
| `association-target-memory` | `associations__inverse_associations__test_inverse_should_be_set_on_composite_primary_key_child` |
| `association-target-memory` | `associations__join_model__test_set_polymorphic_has_one` |
| `association-target-memory` | `associations__join_model__test_set_polymorphic_has_one_on_new_record` |
| `association-target-memory` | `associations__nested_through_associations__test_nested_has_many_through_should_not_be_autosaved` |
| `association-target-memory` | `associations__test_assign_composite_foreign_key_belongs_to_association` |
| `association-target-memory` | `associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded_and_callback_loads_target` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded_and_callback_loads_target` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_not_loaded` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_before_add_not_called_for_destroy_assignment_when_not_loaded` |
| `association-target-memory` | `nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_not_loaded` |
| `association-writers-memory` | `associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_with_unpersisted_owner` |
| `association-writers-memory` | `associations__has_and_belongs_to_many_associations__test_updating_attributes_on_non_rich_associations` |
| `habtm` | `associations__has_and_belongs_to_many_associations__test_redefine_habtm` |
| `habtm` | `associations__has_and_belongs_to_many_associations__test_symbols_as_keys` |
| `autosave` | `associations__belongs_to_associations__test_tracking_change_from_nil_to_new_record` |
| `autosave` | `associations__belongs_to_associations__test_tracking_change_from_persisted_record_to_new_record` |
| `attribute-writer-override` | `secure_token__test_token_calls_the_setter_method` |
| `hook-writes` | `persistence__reload_association_cache__test_reload_sets_correct_owner_for_association_cache` |
| `callback-chain-mutation` | `transaction_callbacks__test_set_callback_with_on` |
| `default-scope-lambda-sql` | `associations__belongs_to_associations__test_default_scope_on_relations_is_not_cached` |
| `scope-after-initialize` | `associations__has_one_associations__test_build_and_create_should_not_happen_within_scope` |
| `collection-proxy` | `associations__extension__test_extension_with_dirty_target` |
| `merge-through-proxy` | `associations__has_many_through_associations__test_merge_join_association_with_has_many_through_association_proxy` |
| `relation-to-sql-value` | `associations__eager__test_loading_from_an_association_that_has_a_hash_of_conditions` |
| `circular-graph-save` | `nested_attributes__test_circular_references_do_not_perform_unnecessary_queries` |
| `default-scope-closure-state` | `associations__has_many_associations__test_default_scope_on_relations_is_not_cached` |
| `callback-chain` | `associations__has_many_associations__test_transactions_when_replacing_on_persisted` |
| `destroy-returns-false` | `associations__has_many_associations__test_destroy_does_not_raise_when_association_errors_on_destroy` |
| `association-write-statement-count` | `associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed` |
| `through-record-unsaved` | `associations__has_one_through_associations__test_association_create_constructor_creates_through_record` |
| `shared-new-target` | `associations__has_many_through_associations__test_circular_autosave_association_correctly_saves_multiple_records` |
| `touch-statement-count` | `associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_create_wont_cache_association_so_fetching_after_transaction_commit_works` |
| `owner-save-destroyed-child` | `autosave_association__test_should_not_resave_destroyed_association` |

## 4. Owner-excluded (coordinator marks n/a; I do not mark rows)

| slug | rows | lane | why |
|---|---|---|---|
| `raw-sql-fragment` | 3 | - | raw-sql owner exclusion; coordinator n/a(raw-sql) |
| `sti-custom-attribute-type` | 2 | - | sti owner exclusion |
| `sti-default-kind` | 2 | - | sti owner exclusion |
| `string-join-fragment` | 2 | - | raw join text, raw-sql owner exclusion |
| `sti` | 1 | - | sti owner exclusion |
| `cache-key-raw-select` | 1 | - | raw select fragment; coordinator is n/a(raw-sql) |
| `timing-oracle` | 1 | - | wall-clock property, no oracle value; coordinator n/a |
| `dependent-destroy-async` | 1 | - | async/queue owner exclusion |
| `async-load` | 1 | - | async-load owner exclusion (D406) |
| `merge-special-comment` | 1 | - | needs STI |
| `touch-default-scope` | 1 | - | needs `becomes` between unrelated models (STI family) |
| `raw-string-join` | 1 | - | raw join text; a typed `full_join` would flip it (see full-join, S) but Rails asserts the text |

17 rows.

## 5. Needs an oracle re-record or a harness change

| slug | rows | lane | why |
|---|---|---|---|
| `oracle-fixture-physical-order` | 2 | SR | needs oracle re-record (D435(2) / D427), coordinator-owned |
| `single-connection-memory` | 1 | SR | harness only; the PostgreSQL run already ports it |
| `oracle-mixed-timestamp-mask` | 1 | AH | recorded unmasked instant; re-record or mask in the harness |
| `fixture-date-postgres` | 1 | AH | postgres trace recorded another day; re-record |
| `composite-key-large-to-sql` | 1 | QR | harness limit |

6 rows.

## Stale rows found

None beyond the three already closed (D442 `async-multi-db`, D444 `validation-contexts-associated` and `validations-composite-key`, D444b the three `associated-*` rows). Two carrier slugs have no GAPS-PP row at all: `morph-target-primary-key` and `morph-shared-constraint` (they sit in the morph group above). GAPS-PP `custom-attribute-type` says the row is ported by SR; the two carriers remain because the Rails user type is not built, so I left it open.
