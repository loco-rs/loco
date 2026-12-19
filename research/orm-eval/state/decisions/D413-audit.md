# D413 audit — stale gap data (docs only)

Scope: every backticked slug in `research/orm-eval/state/GAPS-PP.md` (413 primary slugs), cross-checked against
manifest `was:deferred(...)` tags and `gap("slug")`/`known_gap` calls in `loco-orm-conformance/tests/**`.
No code, test or manifest edits were made.

## Counts

| verdict | n |
|---|---|
| STALE-CLOSE | 217 |
| PORTABLE-NOW | 6 |
| OPEN | 95 |
| OPEN-PLAN | 25 |
| OPEN? (needs owner confirmation) | 70 |
| **total** | **413** |

Verdicts: STALE-CLOSE = feature built, no gap() calls left. PORTABLE-NOW = feature built, gap() calls remain, so the tests can be flipped.
OPEN = real gap. OPEN-PLAN = needs a shared Plan/stage_select change. OPEN? = auditor could not decide from code alone
(for example a closed or n/a row that still has a stub, or a documented divergence awaiting an owner call).

## Reliability notes

- Three subagents each took a third of the slugs. PORTABLE-NOW rows were spot-checked by hand (stubs confirmed present at the cited lines).
- Most STALE-CLOSE rows for slugs with no carrier tests follow GAPS-PP closure text and D-notes, not a per-slug code read.
- Every manifest `deferred(...)` tag is a historical `was:` tag except `table-name-prefix` (4 live rows) and `protected-environments` (2 live rows).
- The "tests gapped" column can also list `known_gap` and macro-table references.

## PORTABLE-NOW (flip candidates)

morph-to-optional, polymorphic-optional-morph, association-deprecation, morph-optional, table-name-prefix, integer-enum.

## Table

| slug | GAPS-PP line | manifest rows | feature exists? (file:line) | tests gapped (file:line) | verdict |
|---|---|---|---|---|---|
| sqlite-bigint-declared-type | L7 | 0 | D405 deliberately keeps SQLite bigint as bigint; Rails integer | migrations/migration__create_join_table.rs:187 | OPEN |
| lock-version-residual | L15 (+1 rows, last L325) | 0 | resolved D189 | none | STALE-CLOSE |
| upsert-index-name | L18 | 0 | on_conflict_expr upsert.rs built (D278) | none | STALE-CLOSE |
| persistence-composite-key | L21 (+19 rows, last L749) | 0 | composite key built; D251 withdrew reason | none | STALE-CLOSE |
| persistence-hook-nested-write | L25 (+3 rows, last L280) | 0 | ported persistence/fcp.rs:272 (before_write_in D395) | none | STALE-CLOSE |
| counter-cache-morph | L28 (+4 rows, last L401) | 4 (all was:deferred, stale) | resolved D197 | none | STALE-CLOSE |
| persistence-unsaved-return | L30 | 0 | design: Error::Validation (D96), none planned | none | STALE-CLOSE |
| validation-contexts-associated | L32 | 0 | valid contexts + validates_associated model.rs:1298 (D249) | none | STALE-CLOSE |
| validation-contexts | L37 | 3 (all was:deferred, stale) | built (D102/D249) | none | STALE-CLOSE |
| assoc-fixture-models | L40 (+1 rows, last L627) | 0 | CLOSED D242 | none | STALE-CLOSE |
| anonymous-model | L43 | 0 | na | none | STALE-CLOSE |
| association-scope-alias | L46 (+1 rows, last L361) | 0 | resolved D195 | none | STALE-CLOSE |
| singleton-method | L51 | 0 | na (design) | none | STALE-CLOSE |
| morph-to-optional | L55 (+5 rows, last L519) | 0 | OptionalMorph model.rs:1238 + require_optional_morph; D207 resolved (L519) | associations/associations__eager.rs:980 | PORTABLE-NOW |
| preload-too-many-ids | L58 (+1 rows, last L257) | 0 | closed D170, ported | none | STALE-CLOSE |
| inverse-of-composite-key | L64 (+2 rows, last L395) | 0 | composite relations built D206/D243/D251 | none | STALE-CLOSE |
| scope-unscoped-create | L70 | 0 | ported or na; no stub | none | STALE-CLOSE |
| scope-select | L73 (+12 rows, last L835) | 0 | default scope cannot narrow select (row type); likely na candidate | querying/scoping__default_scoping.rs:1533; querying/scoping__default_scoping.rs:1534; querying/scoping__default_scoping.rs:1545 (+1) | OPEN? |
| scope-merge | L76 | 0 | no stub; q3_gaps uses other slug | none | STALE-CLOSE |
| scope-thread | L79 | 0 | na (design) | none | STALE-CLOSE |
| schema-cache-queries | L85 (+4 rows, last L659) | 0 | na(R10) (primary_keys test) | none | STALE-CLOSE |
| result-object | L87 (+3 rows, last L616) | 0 | closed D250 (raw.rs ResultSet) | none | STALE-CLOSE |
| polymorphic-optional-morph | L92 (+1 rows, last L354) | 0 | OptionalMorph model.rs:1238; D207 resolved | associations/has_one_g2.rs:212; associations/has_one_g2.rs:221 | PORTABLE-NOW |
| composite-key-writer | L95 (+2 rows, last L395) | 0 | built D243/D251/D394 | none | STALE-CLOSE |
| association-deprecation | L98 | 0 | #[has_many(deprecated)] macros lib.rs:846, on_deprecated_association exec/instrument.rs; D131 | associations/associations__has_and_belongs_to_many_associations.rs:1532; associations/associations__has_and_belongs_to_many_associations.rs:1540 | PORTABLE-NOW |
| nested-deep | L102 | 0 | ported a5_nested.rs:213 | none | STALE-CLOSE |
| merge-function-expr | L105 | 0 | expr.rs abs:1907 | none | STALE-CLOSE |
| merge-skip-query-cache | L108 | 0 | query.rs skip_query_cache:1148 | none | STALE-CLOSE |
| merge-annotate | L111 | 0 | query/compose.rs annotate:292 | none | STALE-CLOSE |
| merge-first-or-create | L114 | 0 | query.rs first_or_initialize + write/assoc.rs first_or_create | none | STALE-CLOSE |
| merge-join-alias | L117 | 0 | query/alias.rs join_as | none | STALE-CLOSE |
| merge-foreign-preload | L120 (+1 rows, last L609) | 0 | merge_joined does not carry other query loads (query/merge.rs) | querying/relations.rs:104; querying/relations.rs:105 | OPEN |
| query-cache-models | L124 (+1 rows, last L380) | 0 | not a gap (D...) | none | STALE-CLOSE |
| batches-api | L127 | 0 | query/batches.rs in_batches:205 (D1124) | none | STALE-CLOSE |
| association-scope-includes | L131 (+3 rows, last L613) | 0 | HopScope (load.rs) has no preload field | associations/associations_hb_gaps.rs:42; associations/associations_hb_gaps.rs:51 | OPEN-PLAN |
| relation-to-sql-value | L134 (+1 rows, last L419) | 0 | harness: no counterpart for relation as value (none planned) | associations/associations__eager.rs:970 | OPEN? |
| keyless-insert-returning | L138 | 0 | keyless insert sends RETURNING; Rails bare INSERT | associations/associations__join_model.rs:889 | OPEN |
| sti-dynamic-new | L142 | 0 | excluded by design D61 | none | STALE-CLOSE |
| relation-unloaded-sql | L147 (+9 rows, last L656) | 0 | closed per check_relation_sql; comment-only mentions | none | STALE-CLOSE |
| sti-unscoped-block | L150 (+1 rows, last L763) | 0 | join_unscoped query.rs:936 (D262) | none | STALE-CLOSE |
| callback-chain-mutation | L154 | 0 | skip_callback/set_callback not a feature (design); na candidate | callbacks/transaction_callbacks.rs:410; callbacks/transaction_callbacks.rs:411 | OPEN? |
| polymorphic-inverse-callbacks | L157 (+1 rows, last L329) | 0 | D186 Graph::belongs_to_morph | none | STALE-CLOSE |
| after-initialize-association-attrs | L160 | 0 | assoc(..).build does not run after_initialize chain with owner key set | associations/has_one_g2.rs:270 | OPEN |
| deprecated-new-record-relation | L165 | 0 | typed new() is builder; related needs saved owner (design) | associations/associations__deprecation.rs:105; associations/associations__deprecation.rs:106 | OPEN? |
| async-event-names | L168 | 0 | comment-only mentions relation__load_async.rs:83,100 | none | STALE-CLOSE |
| habtm-preload-order | L172 | 0 | ported strict_loading.rs:188 | none | STALE-CLOSE |
| through-polymorphic-source | L177 | 0 | no stub; read-only source_type by design | none | STALE-CLOSE |
| replace-failure | L180 (+1 rows, last L818) | 2 (all was:deferred, stale) | no RecordNotSaved/replace-failure mapping in write/assoc.rs (D392 completed reason only) | associations/associations__has_many_hm.rs:936; associations/associations__has_many_hm.rs:1140 | OPEN |
| create-with-nested-attributes | L183 (+1 rows, last L602) | 0 | create_with over Graph not built (D246) | associations/nested_attributes.rs:1538; querying/q3_gaps.rs:20; querying/q3_gaps.rs:21 | OPEN |
| touch-all-columns | L186 | 0 | write.rs touch_all_columns:2480 | none | STALE-CLOSE |
| upsert-expression-target | L189 | 1 (all was:deferred, stale) | CLOSED D278 | none | STALE-CLOSE |
| attr-readonly | L192 (+1 rows, last L328) | 0 | #[column(readonly)] D163/D186 | none | STALE-CLOSE |
| create-with-bulk | L195 (+1 rows, last L328) | 0 | D186 Query::insert_many query.rs:2569 | none | STALE-CLOSE |
| relation-new | L198 | 0 | RESOLVED D199 (query.rs build:2590) | none | STALE-CLOSE |
| keyless-model | L201 (+2 rows, last L268) | 0 | key = none exists (macros) | none | STALE-CLOSE |
| preload-available-records | L205 (+4 rows, last L612) | 13 (all was:deferred, stale) | RESOLVED D207 Preloader::on.with(rel.available(..)) | none | STALE-CLOSE |
| create-with | L208 (+1 rows, last L739) | 19 (all was:deferred, stale) | remaining row compares scope_after_initialize internals; likely na | associations/associations__has_many_hm.rs:592 | OPEN? |
| inverse-of | L212 | 8 (all was:deferred, stale) | inverse seeding on grouped preload/subset needs load.rs hop machinery | associations/associations_h3_gaps.rs:548 | OPEN-PLAN |
| association-callbacks | L216 (+4 rows, last L756) | 14 (all was:deferred, stale) | before_add/after_add built (write/assoc.rs); remaining row needs association-callbacks-build on stored owner | associations/associations_hb_gaps.rs:33 | OPEN? |
| i18n-messages | L220 (+4 rows, last L817) | 3 (all was:deferred, stale) | messages.rs is one locale; no I18n backend, no i18n_customize_full_message (D249) | associations/associations__has_many_hm.rs:890; associations/a5_gaps.rs:70; associations/a5_gaps.rs:79 | OPEN |
| destroy-returns-false | L223 | 1 (all was:deferred, stale) | design: errors are Err, none planned; na candidate | associations/associations__has_many_hm.rs:1237 | OPEN? |
| autosave-statement-trace | L226 | 0 | ported ab.rs:149 | none | STALE-CLOSE |
| nested-base-errors | L229 (+2 rows, last L727) | 0 | closed D249 | none | STALE-CLOSE |
| polymorphic-inverse-autosave | L234 | 0 | na(R18) in manifest | none | STALE-CLOSE |
| nested-destroy-validation | L237 | 0 | rules see row, not post-_destroy children (A5/D164) | associations/a5_gaps.rs:366 | OPEN |
| relation-extending | L240 (+1 rows, last L602) | 13 (all was:deferred, stale) | no association extension blocks (D246 kept gapped) | associations/nested_attributes.rs:1804 | OPEN |
| sti-blank-discriminator | L243 (+2 rows, last L762) | 0 | CLOSED D262 | none | STALE-CLOSE |
| sti-inherited-scope | L246 | 0 | CLOSED D395 | none | STALE-CLOSE |
| sti-namespaced-record | L249 | 0 | stub body empty; needs namespaced STI stored name; unverified | persistence/inheritance_i2.rs:410 | OPEN? |
| exists-select-alias | L252 (+1 rows, last L253) | 0 | resolved D169 | none | STALE-CLOSE |
| none-to-sql | L270 (+2 rows, last L740) | 0 | CLOSED D246 | none | STALE-CLOSE |
| engine-row-order | L274 | 0 | engine row order nondeterministic across dialects; na candidate | querying/relation__update_all_r4.rs:283 | OPEN? |
| ids-writer-source-column | L277 (+1 rows, last L293) | 0 | write/assoc.rs set_ids_by:1756 | none | STALE-CLOSE |
| eager-load-order-limit | L283 (+10 rows, last L784) | 0 | CLOSED D248 | none | STALE-CLOSE |
| composite-key-finder | L288 (+2 rows, last L380) | 0 | resolved D187/D251 | none | STALE-CLOSE |
| scope-unscope-default | L294 (+1 rows, last L402) | 0 | resolved D201 | none | STALE-CLOSE |
| marked-for-destruction-flag | L298 (+2 rows, last L791) | 0 | D276 narrowed; no stub carries slug | none | STALE-CLOSE |
| from-alias | L301 (+1 rows, last L305) | 0 | na(R17) D181 | none | STALE-CLOSE |
| enum-status-record | L306 (+1 rows, last L411) | 0 | stale (L411) | none | STALE-CLOSE |
| group-by-association | L309 (+4 rows, last L611) | 6 (all was:deferred, stale) | remaining row uses keyless Speedometer; D247 says no typed counterpart | querying/calculations_fc.rs:144 | OPEN? |
| counter-touch-merge | L317 (+3 rows, last L775) | 0 | CLOSED D262 | none | STALE-CLOSE |
| morph-touch | L320 (+1 rows, last L326) | 0 | resolved D189 | none | STALE-CLOSE |
| composite-key-relations | L334 (+15 rows, last L749) | 0 | built D206/D243/D251 | none | STALE-CLOSE |
| composite-key-sti-child | L337 (+1 rows, last L381) | 0 | resolved D198 | none | STALE-CLOSE |
| enum-assign-by-name | L344 (+1 rows, last L366) | 0 | RESOLVED D197 | none | STALE-CLOSE |
| association-write-statement-count | L357 (+1 rows, last L755) | 0 | touch by fetching unloaded owner statement count not matched | associations/has_one_g2.rs:385 | OPEN |
| fixture-date-postgres | L362 | 0 | harness fixture date on Postgres only | associations/associations__eager.rs:1248 | OPEN? |
| record-not-found-message | L378 | 0 | ported finder_fc.rs:391 | none | STALE-CLOSE |
| keyless-callbacks | L383 | 0 | Callbacks need Keyed; key=none+callbacks does not compile | transactions/transactions.rs:695 | OPEN |
| graph-shared-parent | L386 | 0 | ported associations_h3_gaps.rs:116 | none | STALE-CLOSE |
| second-database | L403 (+4 rows, last L824) | 0 | resolved D208 | none | STALE-CLOSE |
| through-unsaved-owner | L426 | 0 | na(R17) in manifest | none | STALE-CLOSE |
| composite-key-nullable-component | L436 (+2 rows, last L749) | 0 | narrowed D243; reviewed D251 | none | STALE-CLOSE |
| inverse-of-identity | L440 | 0 | asserts Ruby object identity; likely na | associations/associations_h3_gaps.rs:157; associations/associations_h3_gaps.rs:166 | OPEN? |
| ids-writer-string-keys | L443 | 0 | write/nested.rs nested_key coerces scalar string ids only, not composite (D400) | associations/nested_attributes.rs:1549 | OPEN |
| tx-options | L449 (+1 rows, last L509) | 0 | closed D216 exec/tx_options.rs | none | STALE-CLOSE |
| keyless-first-last-unordered | L452 (+1 rows, last L532) | 0 | CLOSED D220 | none | STALE-CLOSE |
| relation-foreign-key-unchecked | L455 (+1 rows, last L535) | 0 | CLOSED D220 | none | STALE-CLOSE |
| string-join-fragment | L459 (+1 rows, last L608) | 0 | raw join text "  "; typed joins only (D247 re-check) | persistence/rr.rs:660; persistence/rr.rs:668 | OPEN? |
| touch-later-belongs-to | L462 (+4 rows, last L778) | 0 | CLOSED D290 | none | STALE-CLOSE |
| virtual-attributes | L466 (+3 rows, last L678) | 14 (all was:deferred, stale) | #[transient] built; rows ported or na | none | STALE-CLOSE |
| default-scope-includes | L471 (+2 rows, last L599) | 0 | default_load model.rs:469 built (D246); nested_through/eager_load variant needs load.rs planner | associations/associations_ds.rs:152 | OPEN-PLAN |
| default-scope-lambda-sql | L475 (+1 rows, last L500) | 0 | statement text embeds counter; no honest equivalence; na candidate | associations/associations_ds.rs:26 | OPEN? |
| create-with-nested | L478 (+1 rows, last L503) | 0 | create_with holds column values only; Graph::nested separate (D217) | querying/relation_ds.rs:65 | OPEN |
| default-scope-join-on | L481 (+2 rows, last L600) | 0 | closed D246 | none | STALE-CLOSE |
| eager-habtm-post-types | L485 (+4 rows, last L575) | 0 | SUPERSEDED D223 | none | STALE-CLOSE |
| harness-schema-crises | L488 (+3 rows, last L541) | 0 | ported (test makes tables) | none | STALE-CLOSE |
| foreign-type-option | L491 (+3 rows, last L541) | 0 | built round 2 (foreign_type on morph_to/as) | none | STALE-CLOSE |
| statement-client-deadline | L508 | 0 | D216 server-side only; no stub | none | STALE-CLOSE |
| belongs-to-required-fk | L512 (+3 rows, last L721) | 0 | CLOSED D260 | none | STALE-CLOSE |
| preload-grouped-levels | L514 (+5 rows, last L806) | 0 | only first Preloader::also level grouped; load.rs planner | associations/associations_h3_gaps.rs:518; associations/associations_h3_gaps.rs:531; associations/associations_h3_gaps.rs:540 | OPEN-PLAN |
| hook-writes | L525 (+1 rows, last L526) | 0 | before_write_in D395 built; remaining row needs after_initialize building assoc/commit mutating caller record (records are values) | persistence/persistence__reload_association_cache.rs:15 | OPEN? |
| extension-override | L530 (+1 rows, last L602) | 0 | no extension that replaces Query<M> inherent method (D246) | associations/associations_ds.rs:397; querying/relation_ds.rs:118 | OPEN |
| i18n-locale | L543 | 0 | comment-only (i18n_generate_message_validation.rs:4) | none | STALE-CLOSE |
| associated-declarative | L546 | 0 | D249 validates_associated | none | STALE-CLOSE |
| association-scope-link | L555 (+1 rows, last L787) | 0 | instance-dependent / intermediate-link scopes need HopScope work in load.rs | associations/associations__nested_through_associations.rs:1020; associations/associations__nested_through_associations.rs:1029; associations/associations__nested_through_associations.rs:1038 | OPEN-PLAN |
| dirty-tracking | L562 (+1 rows, last L646) | 23 (all was:deferred, stale) | CLOSED D240 | none | STALE-CLOSE |
| from-alias-literal | L565 (+5 rows, last L794) | 0 | closed D247 | none | STALE-CLOSE |
| migration-files-runtime | L569 (+3 rows, last L615) | 0 | copy_migrations files.rs:231 built (D250) but 3 rows assert absolute temp paths (D250.md:27) | migrations/migration.rs:1694; migrations/migration.rs:1697; migrations/migration.rs:1726 (+3) | OPEN |
| sqlite-rebuild-statement-count | L572 (+3 rows, last L659) | 0 | loco rebuild statements differ by design from Rails 14-stmt copy | migrations/migration__columns.rs:812; migrations/migration__columns.rs:841 | OPEN |
| statement-cache | L583 | 17 (all was:deferred, stale) | closed D230 statement_cache.rs | none | STALE-CLOSE |
| in-list-bind-limit | L631 (+3 rows, last L776) | 0 | narrowed D262; remaining row 2**63 is na-style, no stub | none | STALE-CLOSE |
| reflection-runtime-options | L635 (+1 rows, last L720) | 0 | CLOSED D260 | none | STALE-CLOSE |
| touch-statement-count | L638 (+3 rows, last L778) | 0 | D262 s7: relation touch sent at once, not queued; buildable but not built | associations/associations_au_gaps.rs:274 | OPEN |
| ledger-text-versions | L662 | 0 | ledger version column is bigint; Rails string versions | migrations/migration.rs:2092; migrations/migration.rs:2095 | OPEN |
| time-zone-aware | L679 | 7 (all was:deferred, stale) | na(R17) in manifest | none | STALE-CLOSE |
| serialized-where-text | L686 (+1 rows, last L687) | 0 | CLOSED D395 | none | STALE-CLOSE |
| table-name-config | L690 | 8 (all was:deferred, stale) | narrowed D395; remaining rows ported/na | none | STALE-CLOSE |
| ignored-columns-reflection | L693 | 0 | only a mapping entry in base_test.rs:1425; ignored_columns list not reflected, unverified | misc/base_test.rs:1425 | OPEN? |
| json-time-format | L696 | 0 | Serialize dump has no ms/Z time format; decision needed | serialization/serialization.rs:139; serialization/serialization.rs:140; serialization/serialization.rs:336 (+1) | OPEN |
| cached-statement-event | L699 | 0 | ported instrumentation.rs:405 | none | STALE-CLOSE |
| error-statement-context | L702 | 0 | ported quoting.rs:541; error.rs:74 sql | none | STALE-CLOSE |
| big-numeric-literal | L705 | 0 | bound numbers limited to Decimal 96 bits; no bignum literal | misc/quoting.rs:82; misc/quoting.rs:89 | OPEN |
| relation-table-alias | L708 | 0 | Query always reads own table; join_alias (query/alias.rs) is for joins only | misc/cache_key.rs:356; misc/cache_key.rs:357 | OPEN |
| dump-precision-nil | L735 (+1 rows, last L789) | 0 | CLOSED D266 | none | STALE-CLOSE |
| counter-cache-predicates | L757 | 0 | comment-only counter_cache.rs:1166; design none planned | none | STALE-CLOSE |
| alias-length-sqlite | L799 | 0 | not hit by any row | none | STALE-CLOSE |
| collection-for-new-record-owner-cpk | L815 | 0 | draft without key sends no statement; recorded unloaded relation text; likely design na | associations/associations__has_many_hm.rs:927 | OPEN? |
| sqlite-array-operators | 12 | 0 | render/expr.rs:588 Unsupported on SQLite by design; no carrier tests | - | OPEN? |
| touch-relation | 16 (+3 rows) | 0 | touch_later model.rs:1459 + no_touching exec/guard.rs exist; row says queue is key-UPDATE only so hooked parent touches at once; unverified | associations/b2.rs:572, tests/associations/b2.rs:572 | OPEN? |
| persistence-key-update | 19 | 0 | closed as not expressible; no carrier tests | - | STALE-CLOSE |
| serialized-attribute | 22 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| association-state | 26 (+2 rows) | 0 | preload rows read composite key; partly built; no carrier tests | - | OPEN? |
| through-alias | 29 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| validations-composite-key | 31 | 0 | composite #[key] built (D187) but uniqueness validator on cpk model not found | tests/validations/validations__uniqueness_validation.rs:566, tests/validations/validations__uniqueness_validation.rs:567 | OPEN? |
| timestamp-second-pair | 33 (+5 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| collection-proxy | 38 (+6 rows) | 0 live (53 was:deferred tags) | no typed form for extension w/ dirty target; row partly closed (ported 7 rows) | associations/associations_ds.rs:168, tests/associations/associations_ds.rs:168 | OPEN |
| association-scope | 41 (+2 rows) | 0 live (87 was:deferred tags) | instance-dependent scope needs HopScope/Plan change in load.rs | associations/associations__nested_through_associations.rs:784, associations/associations_h3_gaps.rs:493, associations/associations_h3_gaps.rs:501, associations/associations_h3_gaps.rs:509 ... | OPEN-PLAN |
| nested-through | 44 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| relation-habtm | 48 (+2 rows) | 0 | row says with reads every post; no carrier tests | - | OPEN? |
| morph-optional | 52 (+2 rows) | 0 | Option<Morph> loco-orm-macros/src/lib.rs:2379; stubs at hb_gaps remain | associations/associations_hb_gaps.rs:104, associations/associations_hb_gaps.rs:113, tests/associations/associations_hb_gaps.rs:104, tests/associations/associations_hb_gaps.rs:113 | PORTABLE-NOW |
| morph-nested-preload | 56 (+7 rows) | 0 | macro morph loader one level; load.rs hop/Plan | associations/associations__eager.rs:2588, associations/associations__eager.rs:2598, associations/associations__eager_load_nested_include.rs:15, associations/up.rs:12 ... | OPEN-PLAN |
| assoc-account-wide-column | 59 | 0 | row marked n/a (whole-record compare) but gap stubs remain | tests/querying/finder_q3.rs:446, tests/querying/finder_q3.rs:447 | OPEN? |
| inverse-of-reflection-namespace | 65 | 0 | RelationInfo.model is bare struct name; none | associations/associations__inverse_associations.rs:54, tests/associations/associations__inverse_associations.rs:54 | OPEN |
| scope-group-unscope | 71 | 0 | Clause::Group not typed; no carrier tests | - | OPEN |
| scope-join-models | 74 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| scope-includes-filter | 77 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| change-table-exists-queries | 80 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| schema-cache | 90 (+4 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| insert-all-unique-by-index | 88 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| polymorphic-writer | 93 | 0 | no writer on morph_to; no carrier tests | - | OPEN |
| attribute-writer-override | 96 (+1 rows) | 0 | no overridable writer (SPEC 12 row 8) | persistence/rr.rs:120, tests/persistence/rr.rs:120 | OPEN |
| sequence-order | 99 | 0 | test-order-dependent ids; harness issue, possible n/a | associations/associations__belongs_to_associations.rs:952, tests/associations/associations__belongs_to_associations.rs:952 | OPEN? |
| nested-index-errors | 103 | 0 | Graph::validate sync D147; no carrier tests | - | OPEN |
| merge-assoc-scope-eager | 106 | 0 | scope lambda undeclared; no carrier tests | - | OPEN-PLAN |
| merge-from-clause | 109 (+1 rows) | 0 | manifest na(R03) yet gap stub remains: cleanup candidate | tests/querying/relation__or.rs:67, tests/querying/relation__or.rs:68 | OPEN? |
| merge-cte-raw | 112 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| merge-readonly | 115 | 0 | query/readonly.rs:65 readonly exists, no merge of flag found | querying/relation.rs:34, tests/querying/relation.rs:34 | OPEN? |
| merge-through-proxy | 118 (+2 rows) | 0 | Query<M,S,L> loads typed by receiver; Select has no merge | associations/associations_ht.rs:577, tests/associations/associations_ht.rs:577 | OPEN-PLAN |
| query-cache-event-payload | 122 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| query-cache-async | 125 (+1 rows) | 0 | row n/a but known_gap stubs remain: cleanup | tests/querying/calculations.rs:1254, tests/querying/calculations.rs:1255 | OPEN? |
| sqlite-row-lock | 128 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| association-scope-through-column | 132 (+1 rows) | 0 live (1 was:deferred tags) | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| association-scope-reorder | 135 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| exists-probe-alias | 139 | 0 | row closed/n/a(R18) but gap stub remains | associations/associations__join_model.rs:89, tests/associations/associations__join_model.rs:89 | OPEN? |
| sti-unported | 143 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| sti-integer-discriminator | 148 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| polymorphic-where-to-sql | 151 | 0 | to_sql text compare; no carrier tests | - | OPEN? |
| callback-writes | 155 (+4 rows) | 0 | per-instance flag part remains; before_commit_in exec.rs:480 / before_delete_in model.rs:626 built | associations/a3_gaps.rs:31, tests/associations/a3_gaps.rs:31, tests/callbacks/transaction_callbacks.rs:973 | OPEN? |
| belongs-to-touch-counter | 158 | 0 | touch does not move counter; no carrier tests | - | OPEN |
| destroyed-by-association | 161 | 0 | not carried; no carrier tests | - | OPEN |
| annotate-comment | 166 | 0 | Query annotate query/compose.rs:292; row text stale; no carrier tests | - | STALE-CLOSE |
| async-multi-db | 170 (+3 rows) | 0 | none; no carrier tests | - | OPEN |
| created-record-sequence-id | 173 | 0 | harness schema clone; no carrier tests | - | OPEN? |
| create-many | 178 | 0 live (2 was:deferred tags) | create takes one shape; no carrier tests | - | OPEN? |
| preload-default-scope-merge | 181 | 0 | default scope carrying preload; load.rs Plan | tests/querying/q3_gaps.rs:11, tests/querying/q3_gaps.rs:12 | OPEN-PLAN |
| update-all-grouped | 184 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| relation-update-callbacks | 187 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| statement-event-names | 190 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| bulk-record-timestamps | 193 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| readonly-records | 196 (+1 rows) | 0 live (1 was:deferred tags) | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| commit-callback-writes | 199 (+2 rows) | 0 | per-instance after_commit_block no equivalent; no carrier tests | - | OPEN? |
| failed-save-state | 202 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| default-scope | 206 | 0 live (51 was:deferred tags) | writer paths not carried by HopScope; no carrier tests | - | OPEN? |
| association-writers | 209 (+1 rows) | 0 live (31 was:deferred tags) | relation has one key column; cpk partly built D187; no carrier tests | - | OPEN? |
| upper-case-key-column | 213 | 0 live (3 was:deferred tags) | not representable; no carrier tests | - | OPEN |
| in-memory-counter | 217 | 0 live (1 was:deferred tags) | none; no carrier tests | - | OPEN |
| company-self-association | 221 | 0 live (1 was:deferred tags) | not modelled; no carrier tests | - | OPEN |
| dependent-destroy-async | 224 | 0 live (1 was:deferred tags) | destroy_async not found | associations/associations__has_many_hm.rs:1247, tests/associations/associations__has_many_hm.rs:1247 | OPEN |
| shared-new-target | 227 (+2 rows) | 0 | Graph::belongs_to_both write/graph.rs:615 exists; row narrowed; verify then port | associations/associations_h3_gaps.rs:119, tests/associations/associations_h3_gaps.rs:119 | OPEN? |
| through-ids-new-owner | 231 | 0 | Graph::through write/graph.rs:507 exists; verify | associations/a5_gaps.rs:177, tests/associations/a5_gaps.rs:177 | OPEN? |
| sti-association-redefinition | 235 | 0 | STI closed enum D61; no carrier tests | - | OPEN |
| nested-inverse-presence | 238 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| delegated-type | 241 | 0 live (13 was:deferred tags) | no delegated_type; no carrier tests | - | OPEN |
| becomes-dirty | 244 | 0 | becomes_as returns new row w/o changes | persistence/inheritance_i2.rs:143, tests/persistence/inheritance_i2.rs:143 | OPEN |
| sti-custom-attribute-type | 247 | 0 | no attribute type object; #[stored] only renames | persistence/inheritance_i2.rs:320, persistence/inheritance_i2.rs:329, tests/persistence/inheritance_i2.rs:320, tests/persistence/inheritance_i2.rs:329 | OPEN |
| sti-default-kind | 250 | 0 | draft kind is the model; none | persistence/inheritance_i2.rs:419, persistence/inheritance_i2.rs:428, tests/persistence/inheritance_i2.rs:419, tests/persistence/inheritance_i2.rs:428 | OPEN |
| raw-string-join | 259 | 0 | no full_join / raw join text; not found | querying/relation__update_all_r4.rs:491, tests/querying/relation__update_all_r4.rs:491 | OPEN |
| scope-raw-sql-text | 271 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| no-queries-type-guaranteed | 275 (+9 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| draft-no-readers | 279 (+2 rows) | 0 | row says earlier text no longer holds; stub b2.rs:581 remains | associations/b2.rs:581, tests/associations/b2.rs:581 | OPEN? |
| eager-load-nested | 284 (+8 rows) | 0 | residual nested aliasing; no carrier tests | - | OPEN-PLAN |
| integer-out-of-range | 289 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| default-scope-closure-state | 295 (+3 rows) | 0 | row superseded; unqualified-column equivalence; stub remains | associations/associations__has_many_hm.rs:570, tests/associations/associations__has_many_hm.rs:570 | OPEN? |
| preload-grouped-statements | 299 (+5 rows) | 0 | planner over nested levels load.rs | associations/associations_as.rs:108, associations/associations_as.rs:98, tests/associations/associations_as.rs:108, tests/associations/associations_as.rs:98 | OPEN-PLAN |
| from-derived-columns | 302 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| long-column-name | 307 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| empty-list-false | 315 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| touch-later | 318 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| lock-in-hook | 322 | 0 | hook Executor not Lockable | tests/persistence/locking.rs:726, tests/persistence/locking.rs:727 | OPEN |
| composite-key-destroy-bang | 335 | 0 | attr_accessor hook; no carrier tests | - | OPEN |
| composite-key-large-to-sql | 338 | 0 | harness text-compare limit | tests/querying/relation__where.rs:691, tests/querying/relation__where.rs:692 | OPEN |
| inverse-of-through | 347 | 0 | macro rejects inverse_of with through/as (D110) | associations/associations__inverse_associations.rs:228, tests/associations/associations__inverse_associations.rs:228 | OPEN |
| composite-key-batch-order | 359 | 0 | BatchOrder single direction (query/batches.rs:297); no carrier tests | - | OPEN |
| through-record-unsaved | 372 | 0 | no unsaved record | associations/associations__has_one_through_associations.rs:509, tests/associations/associations__has_one_through_associations.rs:509 | OPEN |
| select-with-loads | 379 (+3 rows) | 0 | select mixed with loads/aliases | querying/finder_fc.rs:417, querying/relation__select.rs:190, tests/querying/finder_fc.rs:417, tests/querying/relation__select.rs:190 | OPEN-PLAN |
| merge-through-scope | 384 (+3 rows) | 0 | through scope merge in load.rs | associations/associations_ht.rs:461, associations/associations_ht.rs:470, tests/associations/associations_ht.rs:461, tests/associations/associations_ht.rs:470 | OPEN-PLAN |
| has-many-counter-cache | 397 | 0 | row open; verify; no carrier tests | - | OPEN? |
| harness-schema-colleges | 410 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| association-callbacks-build | 427 (+5 rows) | 0 | write-capable before hook; row partly closed | associations/associations_h3_gaps.rs:109, associations/associations_t4.rs:379, tests/associations/associations_h3_gaps.rs:109, tests/associations/associations_t4.rs:379 | OPEN? |
| composite-key-polymorphic | 437 (+2 rows) | 0 | MorphTo stores one id column | associations/associations__belongs_to_associations.rs:323, associations/associations__eager.rs:2528, associations/associations_a6_gaps.rs:180, tests/associations/associations__belongs_to_associations.rs:323 ... | OPEN |
| composite-key-key-change-cascade | 441 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| relation-primary-key-through | 444 (+3 rows) | 0 | row partly closed; stub remains | associations/associations__nested_through_associations.rs:912, tests/associations/associations__nested_through_associations.rs:912 | OPEN? |
| upsert-target-unchecked | 450 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| through-has-many-writer | 453 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| built-record-value | 456 | 0 | Built<M> not a record (write/assoc.rs) | associations/associations_ht.rs:329, tests/associations/associations_ht.rs:329 | OPEN |
| association-extension-methods | 460 (+1 rows) | 0 | row "examined, kept" | persistence/rr.rs:676, tests/persistence/rr.rs:676 | OPEN |
| before-committed-all-records | 463 (+1 rows) | 0 | Rails quirk; possible n/a; stub rr.rs:715 | persistence/rr.rs:715, tests/persistence/rr.rs:715 | OPEN? |
| alias-loaded-relation | 467 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| default-scope-joins | 472 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| owner-scope-preload | 476 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| touch-default-scope | 479 (+1 rows) | 0 | becomes/saved_changes dirty state | querying/relation_ds.rs:73, tests/querying/relation_ds.rs:73 | OPEN? |
| scoping-circular-preload | 482 (+1 rows) | 0 | Scoped needs L: Clone; no carrier tests | - | OPEN-PLAN |
| hook-reads-association | 486 (+1 rows) | 0 | closed row; no carrier tests | - | STALE-CLOSE |
| aggregation-reflection | 489 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| counter-cache-default-column | 492 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| unique-validation-index | 510 (+1 rows) | 0 live (13 was:deferred tags) | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| preload-through-hops | 513 (+6 rows) | 0 | Preloader::on plain rows; no carrier tests | - | OPEN-PLAN |
| morph-primary-key | 516 (+1 rows) | 0 | row blank; stub remains | associations/associations__belongs_to_associations.rs:940, tests/associations/associations__belongs_to_associations.rs:940 | OPEN? |
| callback-instance-state | 528 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| reserved-relation-name | 538 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| i18n-generate-message-hook | 544 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| associated-duck-typed | 552 | 0 | holding() typed; no carrier tests | - | OPEN |
| habtm-join-alias-name | 556 | 0 | alias is a type; join_alias query/alias.rs exists | associations/associations__has_and_belongs_to_many_associations.rs:1614, associations/associations__has_and_belongs_to_many_associations.rs:1623, tests/associations/associations__has_and_belongs_to_many_associations.rs:1614, tests/associations/associations__has_and_belongs_to_many_associations.rs:1623 | OPEN? |
| batches-cursor-columns | 563 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| join-subquery-alias | 566 (+6 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| model-table-name-affixes | 570 | 0 | macros lib.rs:314 table_prefix exists; Rails proper_table_name rows; no carrier tests | - | OPEN? |
| query-log-control-statements | 581 (+7 rows) | 0 | row: only part not built; no carrier tests | - | OPEN? |
| unconstrained-numeric-column | 584 (+3 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| enumerate-select-columns | 632 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| autosave-loaded-target | 636 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| signed-id | 642 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| after-all-transactions-commit | 663 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| custom-coder | 684 | 0 | no coder object; no carrier tests | - | OPEN |
| unsaved-record-equality | 688 | 0 | draft is not a record | tests/misc/base_test.rs:553, tests/misc/base_test.rs:554, tests/misc/base_test.rs:582, tests/misc/base_test.rs:583 ... | OPEN |
| protected-environments | 691 | 2 live | migrate/tasks.rs:197 protected_environments exists; Rails class-setting rows stubbed (2 live deferred) | tests/misc/base_test.rs:1422, tests/misc/base_test.rs:1423 | OPEN? |
| draft-from-record | 694 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| plural-table-name | 697 | 0 | derives smartses | tests/misc/base_test.rs:383, tests/misc/base_test.rs:384 | OPEN |
| statement-transaction | 700 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| table-name-prefix | 703 (+1 rows) | 4 live | table_prefix loco-orm-macros/src/lib.rs:314; 4 live deferred rows in modules_test.toml; no carrier tests | - | PORTABLE-NOW |
| null-literal-render | 706 | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| one-statement-write-count | 722 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| attribute-type-objects | 736 (+2 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| eager-load-nested-alias | 798 (+1 rows) | 0 | row closed/built/n-a per GAPS-PP text; no carrier tests | - | STALE-CLOSE |
| sqlite-real-decimal-readback | 801 | 0 | in-memory vs reload value | tests/migrations/migration.rs:2392 | OPEN |
| update-all-join-stamps-updated-at | 821 | 0 | behavioural difference; no carrier tests | - | OPEN? |
| sqlite-remove-column-keeps-index | 14 | 0 | none; documented divergence (owner to confirm), no carrier tests | none | OPEN? |
| timestamp-volatile | 17 | 0 | D177/D189 resolved via check_instants; #[timestamp] D82; no carrier tests | none | STALE-CLOSE |
| persistence-in-memory-state | 20 | 0 | not a gap: na(R..) under D66; no carrier tests | none | STALE-CLOSE |
| raw-sql-fragment | 23 | 0 | by design (typed exprs only), na candidate; 3 gap() calls | associations__join_model.rs:249, associations__has_many_hm.rs:561, finder_fc.rs:427 | OPEN |
| partial-select | 27 | 1 (live) | select_partial query/partial.rs:146 built; has_one test_with_select (partial record) remains; 1 live manifest tag | none | OPEN? |
| self-join-alias | 255 | 0 | join_alias/left_join_alias query/alias.rs:97 + D195/D248 closed rows; no carrier tests | none | STALE-CLOSE |
| validate-unique | 36 | 0 | built D102 (macros lib.rs:1624 unique); GAPS-PP L36 text stale | none | STALE-CLOSE |
| no-touch | 34 | 0 | NoTouch exec/guard.rs:113, returning_keys write.rs:1747, schema.t render/sql.rs:242; closed in D-log | none | STALE-CLOSE |
| eager-load-join | 39 | 34 (all was:) | eager_load query.rs:1305; CLOSED D240; 34 manifest tags all was: | none | STALE-CLOSE |
| relation-primary-key | 42 | 4 (all was:) | built for belongs_to/has_one/has_many, still gap with as=/through (D394 partly); 1 call is polymorphic+select | associations__eager.rs:2497 | OPEN? |
| association-scope-limit | 45 | 0 | per-owner limit needs window fn in preload (load.rs); D-log says not built; 1 call | associations__has_and_belongs_to_many_associations.rs:866 | OPEN-PLAN |
| through-dependent | 49 | 0 | refused by design D95 (write.rs:1165); no carrier tests | none | STALE-CLOSE |
| integer-enum | 53 | 0 | DbIntEnum types.rs:561, RESOLVED D191; has_one test_association_enum_works_properly still gap()ed | has_one_g2.rs:278 | PORTABLE-NOW |
| morph-custom-type | 57 | 0 | CLOSED D393; foreign_type macros lib.rs:1148 | none | STALE-CLOSE |
| oracle-mixed-timestamp-mask | 62 | 0 | harness (mask not recorded for all records); 1 call | associations__has_and_belongs_to_many_associations.rs:376 | OPEN |
| association-writers-memory | 68 | 0 | by design (no oracle key; in-memory state), na candidate; 2 calls | b2.rs:591, associations__has_and_belongs_to_many_associations.rs:1524 | OPEN |
| scope-to-sql | 72 | 0 | oracle text-only value; no carrier tests | none | OPEN? |
| scope-block | 75 | 0 | Rails-only spelling, na candidate; no carrier tests | none | OPEN |
| scope-abstract-class | 78 | 0 | no abstract class; na candidate; no carrier tests | none | OPEN? |
| reflect-schema-qualified | 81 | 0 | CLOSED D395 (ported on PG) | none | STALE-CLOSE |
| pluck-all-columns | 86 | 0 | RESOLVED D191 (ported) | none | STALE-CLOSE |
| lazy-schema-load | 89 | 0 | CLOSED na(R10) D278 | none | STALE-CLOSE |
| polymorphic-foreign-type | 94 | 0 | CLOSED HC D223; foreign_type macros lib.rs:1148 | none | STALE-CLOSE |
| sti-join-row | 97 | 0 | needs T2/K1 (STI join row); no carrier tests, unverified whether STI since built | none | OPEN? |
| unloaded-relation-value | 101 | 0 | harness check_sql unloaded_sql value (D251 still gapped); no carrier tests | none | OPEN |
| nested-habtm | 104 | 0 | macro refuses nested(..) on habtm; no carrier tests | none | OPEN |
| merge-locked-wrapper | 107 | 0 | Locked::merge query/compose.rs:401; no carrier tests | none | STALE-CLOSE |
| merge-raw-order | 110 | 0 | Rails-only raw order text, na candidate; no carrier tests | none | OPEN |
| merge-through-proc-scope | 113 | 0 | through-chain related()/merge_joined hop scope (load.rs/Within; D247); 1 call | relation__merging.rs:640 | OPEN-PLAN |
| merge-special-comment | 116 | 0 | from-clause half RESOLVED D197; remaining call is raw string joins (by design); 1 call | relation.rs:216 | OPEN? |
| merge-select | 119 | 0 | projection not mergeable; no carrier tests | none | OPEN |
| query-cache-exec-query | 123 | 0 | CLOSED D405 raw::select_all.dirties_cache | none | STALE-CLOSE |
| query-cache-merge | 126 | 0 | Query::merge query/merge.rs + skip_query_cache query.rs:1148 exist; unverified flag carried; no carrier tests | none | OPEN? |
| association-scope-joins | 130 | 1 (all was:) | scope joins in preload SELECT (load.rs); D214 r3 partly (join/left_join); 1 was: tag | none | OPEN-PLAN |
| association-scope-group | 133 | 0 | by design (grouped read at call site); no carrier tests | none | OPEN |
| preloader-spy | 136 | 0 | not a gap (no preloader object) | none | STALE-CLOSE |
| sti-class-reflection | 141 | 0 | na(R17), not a feature | none | STALE-CLOSE |
| schema-dump-pg-types | 144 | 0 | RESOLVED D150 (interval/oid dumped) | none | STALE-CLOSE |
| preloader-available-records | 149 | 0 | available_records load.rs:2514; no carrier tests | none | STALE-CLOSE |
| sti-unique-defining-class | 152 | 0 | CLOSED D262 | none | STALE-CLOSE |
| autosave-callback-interleave | 156 | 0 | Chain::autosave D209 (3 of 4 ported); no carrier tests | none | STALE-CLOSE |
| belongs-to-dependent | 159 | 0 | belongs_to dependent accepted macros lib.rs:1149; no carrier tests (savepoint half unverified) | none | STALE-CLOSE |
| deprecated-build | 163 | 0 | build is a pure value with no handle to report; 2 calls | deprecated_z1.rs:149, deprecated_z1.rs:448 | OPEN |
| circular-join-alias | 167 | 0 | join_alias alias.rs:97 covers explicit form; automatic circular alias unverified; no carrier tests | none | OPEN? |
| batches-composite-key | 171 | 0 | batches.rs uses KEY_COLUMNS (D187/CK); no carrier tests (unverified multi-col cursor) | none | STALE-CLOSE |
| oracle-fixture-physical-order | 174 | 0 | harness (physical row order not in oracle); no carrier tests | none | OPEN |
| string-key-models | 179 | 1 (all was:) | needs string-keyed Book/Subscriber models in ar/assoc; 1 was: tag | none | OPEN |
| create-with-polymorphic-where | 182 | 0 | RESOLVED D199 | none | STALE-CLOSE |
| update-all-joined-expr | 185 | 1 (all was:) | update_all over joins SET reading joined table ast.rs:937 / expr.rs:1889; 1 was: tag | none | STALE-CLOSE |
| insert-returning-expr | 188 | 0 | CLOSED D278 (write.rs:1724 returning_with) | none | STALE-CLOSE |
| insert-returning-columns | 191 | 1 (all was:) | returning_with write.rs:1724; 1 was: tag | none | STALE-CLOSE |
| association-insert-all | 194 | 0 | proxy insert_many/upsert_many write/assoc.rs:608,617 | none | STALE-CLOSE |
| find-or-initialize | 197 | 0 | first_or_initialize query.rs:2716; RESOLVED D199 | none | STALE-CLOSE |
| query-constraints | 200 | 15 (all was:) | CLOSED KQ D251 (macros lib.rs:725,1078); 15 was: tags | none | STALE-CLOSE |
| through-annotation-sql | 203 | 0 | hop-by-hop through preload in load.rs; no carrier tests | none | OPEN-PLAN |
| composite-keys | 207 | 5 (all was:) | KEY_COLUMNS model.rs:910, D187/D206/D243/D251; 5 was: tags | none | STALE-CLOSE |
| callback-chain | 211 | 5 (all was:) | owner commit-chain callback ordering not built; 1 call; 5 was: tags | associations__has_many_hm.rs:945 | OPEN |
| association-extensions | 215 | 9 (all was:) | extend traits built D218; remaining row test_extension_with_scopes gapped (same stub also hits owner-scope); 9 was: tags | associations_hb_gaps.rs:70 | OPEN? |
| restrict-with-error | 219 | 2 (all was:) | CLOSED D392 (macros lib.rs:439); 2 was: tags | none | STALE-CLOSE |
| morph-has-many-build | 222 | 1 (all was:) | HasManyOf::build on as= relations not found; no gap() call; 1 was: tag | none | OPEN? |
| async-load | 225 | 9 (all was:) | by design (no ambient pool), na candidate; 1 call; 9 was: tags | associations__has_many_hm.rs:1316 | OPEN |
| numericality-rule | 228 | 0 | validate.rs:84 numericality; RESOLVED D200 | none | STALE-CLOSE |
| unique-index-ddl | 232 | 0 | harness DDL helper + Destroy-before-insert order; no carrier tests | none | OPEN |
| polymorphic-record-attachment | 236 | 0 | Graph::belongs_to over morph_to unattachable; 1 call | a5_gaps.rs:357 | OPEN |
| circular-graph-save | 239 | 0 | graph is a tree by design; 1 call | nested_attributes.rs:1721 | OPEN |
| counter-cache-reflection | 242 | 0 | no Model::counter_cache_columns(); 1 call | counter_cache.rs:1121 | OPEN |
| sti-family-record-compare | 245 | 0 | CLOSED D395 | none | STALE-CLOSE |
| counter-cache-in-memory | 248 | 0 | RESOLVED D197 | none | STALE-CLOSE |
| touch-all-volatile-clock | 251 | 0 | resolved D175; touch_all write.rs:2471 | none | STALE-CLOSE |
| update-all-order-no-limit | 260 | 0 | resolved D251/D394 rekey_with write.rs:2428 | none | STALE-CLOSE |
| loaded-read-silent | 273 | 0 | CLOSED D252 | none | STALE-CLOSE |
| autosave-through | 276 | 0 | Graph::through write/graph.rs:507 (D209) | none | STALE-CLOSE |
| eager-load-self-join | 282 | 0 | limit over windowed has_many + condition on self-joined table (load.rs/eager plan), D-log "no cheap path"; 1 call | associations__eager.rs:1783 | OPEN-PLAN |
| eager-load-keyless-parent | 286 | 0 | grouping by __key_bind in eager_load join dedupe; no carrier tests | none | OPEN-PLAN |
| through-build | 292 | 0 | ThroughManyOf build write/assoc.rs:1124 may exist; GAPS-PP row older; no carrier tests | none | OPEN? |
| has-many-counter-live | 296 | 0 | narrowed D252 (4 rows ported); push unwired (assoc.rs:524 move_owner_counter); no carrier tests | none | OPEN? |
| callback-built-children | 300 | 0 | before_create cannot add children to Graph; 1 call | associations_h3_gaps.rs:455 | OPEN |
| blank-args | 303 | 0 | CLOSED (GAPS-PP L602) | none | STALE-CLOSE |
| calc-from-clause | 308 | 0 | Query::from_query query.rs:1103; no carrier tests | none | STALE-CLOSE |
| morph-second-relation | 316 | 0 | second scoped relation over morph columns; 1 call | associations__belongs_to_associations.rs:395 | OPEN |
| morph-string-key | 319 | 0 | morph setter binds integer ID_COLUMN (model.rs:1229); 3 calls | b2.rs:620, b2.rs:662, associations__belongs_to_associations.rs:931 | OPEN |
| single-connection-memory | 327 | 0 | harness (in-memory SQLite one connection); PG ported; no carrier tests | none | OPEN |
| composite-key-autoincrement | 336 | 0 | CLOSED CR D206 | none | STALE-CLOSE |
| virtual-json-attribute | 343 | 0 | #[transient] exists (write.rs:1504) but json virtual attr row unverified; no carrier tests | none | OPEN? |
| before-hook-write | 348 | 0 | before_write_in/__before_delete_in model.rs:276, exec/guard.rs:206 (D395) | none | STALE-CLOSE |
| has-one-through-many | 360 | 0 | CLOSED KQ D251 | none | STALE-CLOSE |
| eager-load-limit-joins | 377 | 0 | 2 rows ported (GAPS-PP L603/L612) | none | STALE-CLOSE |
| reflection-scope-proc | 382 | 0 | CLOSED na(R09) D246 | none | STALE-CLOSE |
| through-table-condition | 385 | 0 | through-link scope reading next table (load.rs scope_last), D-log gapped; 1 call | associations_ht.rs:479 | OPEN-PLAN |
| touch-named-column | 399 | 0 | touch = column built (macros lib.rs:287); narrowed D262; no carrier tests | none | STALE-CLOSE |
| association-target-memory | 425 | 0 | by design (record has no unsaved target), na candidate; 14 calls in 9 files | 14 calls: associations__inverse_associations.rs, associations_au_gaps.rs, associations_h3_gaps.rs, associations_t4.rs, nested_attributes_with_callbacks.rs | OPEN |
| composite-key-through | 434 | 0 | through writers over composite hops built CK D243 | none | STALE-CLOSE |
| unsaved-owner-relation | 438 | 0 | narrowed D251 (PartialRow::related); Draft::related remains; no carrier tests | none | OPEN? |
| has-many-delete-many | 442 | 0 | no delete_many in loco-orm/src; 1 call | associations__has_many_hm.rs:774 | OPEN |
| composite-key-field-order | 445 | 0 | CLOSED CK D243 | none | STALE-CLOSE |
| upsert-update-and-set | 451 | 0 | CLOSED SA D220 | none | STALE-CLOSE |
| nested-through-writer-mapping | 454 | 0 | CLOSED SA D220/D222 | none | STALE-CLOSE |
| readonly-association | 458 | 0 | scope readonly() not declarable on relation; no carrier tests | none | OPEN |
| no-touching | 461 | 0 | NoTouch exec/guard.rs:113 (D219); GAPS-PP L461 stale | none | STALE-CLOSE |
| touch-later-has-one | 464 | 0 | CLOSED BE D395 | none | STALE-CLOSE |
| string-select-alias | 468 | 0 | typed select returns values not extra attributes; na candidate; no carrier tests | none | OPEN |
| belongs-to-default | 474 | 0 | #[belongs_to(default=..)] not in macros; 2 calls (ds.rs:10,18) | associations_ds.rs:10, associations_ds.rs:18 | OPEN |
| relation-values | 477 | 0 | resolved D251/D394 (unscope With) | none | STALE-CLOSE |
| scope-after-initialize | 480 | 0 | no such hook scope, na candidate; 1 call (stub keyed default-scope-includes) | associations_ds.rs:160 | OPEN |
| association-scope-owner-preload | 484 | 0 | preloader applying owner scope owner-by-owner (query.rs:1996 owner_scope / load.rs); 1 call | associations_hb_gaps.rs:61 | OPEN-PLAN |
| harness-book-enums | 487 | 0 | harness model (enum Book); no carrier tests | none | OPEN |
| polymorphic-type-column-name | 490 | 0 | foreign_type built (macros lib.rs:1148, D393/D223) | none | STALE-CLOSE |
| update-collection-ids | 493 | 0 | set_ids is separate (assoc.rs:823); no Changes::set_ids; no carrier tests | none | OPEN |
| nested-error-objects | 511 | 0 | ValidationErrors is flat, no NestedError; 1 call | associations_va_gaps.rs:86 | OPEN |
| preload-loaded-rows | 520 | 0 | Preloader over rows carrying loaded relations is type-level API change (load.rs, ruling r7); 2 calls | associations_h3_gaps.rs:485, associations_h3_gaps.rs:565 | OPEN-PLAN |
| normalize-query | 523 | 0 | marker-level normalizer on eq/in_ not built; no carrier tests | none | OPEN |
| on-term-order | 540 | 0 | handled as sql-equivalence (D-log); no carrier tests | none | STALE-CLOSE |
| sqlite-read-only | 542 | 0 | SQLite answers Error::Unsupported by design; no carrier tests | none | OPEN? |
| i18n-restrict-attribute-name | 545 | 0 | Error::Restricted bypasses Messages; 1 call | associations_va_gaps.rs:96 | OPEN |
| associated-validation-options | 553 | 0 | relation validate has no on=/message=; no carrier tests | none | OPEN |
| disable-joins-lazy-count | 561 | 0 | not a gap (value semantics); no carrier tests | none | STALE-CLOSE |
| batches-error-on-ignored-order | 564 | 0 | CLOSED BX D236 (exec/instrument.rs:114) | none | STALE-CLOSE |
| polymorphic-alias | 567 | 0 | no #[morph_alias]; 1 call | associations_dt.rs:43 | OPEN |
| bulk-schema-introspection-count | 571 | 0 | not a gap (Rails count); no carrier tests | none | STALE-CLOSE |
| prepared-statement-registry | 582 | 0 | Db::prepared_statements exec.rs:1397; D262 left _with_in_clause/_with_sql_string rows, no gap() carriers found | none | OPEN? |
| recorder-placeholder-options | 626 | 0 | not a gap (Rails placeholder; na); no carrier tests | none | STALE-CLOSE |
| oracle-opaque-value | 633 | 0 | harness (opaque recorded values); no carrier tests | none | OPEN |
| destroy-associations | 637 | 0 | not a gap (typed clear per relation, na); no carrier tests | none | STALE-CLOSE |
| disable-joins-tie-order | 661 | 0 | not a gap (PG sort instability; partial compare); no carrier tests | none | STALE-CLOSE |
| custom-attribute-type | 672 | 2 (live) | D396: Codec/Coded covers text codecs; 2 remaining stubs inexpressible (na candidate); 2 live tags, 2 calls | gaps.rs:10, types.rs:15 | OPEN? |
| serialized-default-null | 685 | 0 | Serialized<T> read side built (serialized.rs:25); write-side NULL for {} unverified; no carrier tests | none | OPEN? |
| unsaved-record-state | 689 | 0 | Draft has no persisted(); na(R09) candidate; no carrier tests | none | OPEN |
| virtual-attribute-names | 692 | 0 | attribute_names macros lib.rs:6452 exists; transient reflection unverified; no carrier tests | none | OPEN? |
| timing-oracle | 695 | 1 (live) | not a gap (wall-clock property; unit test pins); 1 live tag, no gap() calls | none | STALE-CLOSE |
| statement-name | 698 | 0 | StatementEvent::name exec/instrument.rs:641 (IN wave 2) | none | STALE-CLOSE |
| log-subscriber | 701 | 0 | Db::log_statements exec.rs:1074 (IN wave 2) | none | STALE-CLOSE |
| instantiation-empty-set | 704 | 0 | Db::instantiated (instrument.rs:265) does not skip record_count==0; 1-line src fix then port; 1 call | instrumentation.rs:505 | OPEN |
| cache-key-raw-select | 707 | 0 | raw select fragment by design; no carrier tests | none | OPEN |
| column-precision-cast | 734 | 0 | CLOSED VI D266 | none | STALE-CLOSE |
| star-vs-columns | 741 | 0 | equivalences generated, blank-args closed (GAPS-PP L602/L741) | none | STALE-CLOSE |
| owner-save-destroyed-child | 788 | 0 | Graph holds no loaded children; non-skipping let _ = gap(); 1 call | a5.rs:844 | OPEN |
| query-constraints-belongs-to-derivation | 810 | 0 | proc macro cannot see target query_constraints, na candidate; no carrier tests | none | OPEN |
